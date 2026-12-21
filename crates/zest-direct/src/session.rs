//! One peer, one live TCP connection, both send directions. ZDF2 encrypted session.
use super::*;
use serde_json::{json, Value};
use std::{
    net::TcpListener,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
    time::Instant,
};
// Only an approved peer gets this one-session lane ticket.
use aes_gcm::{aead::Aead, Aes128Gcm, KeyInit, Nonce};
use fs::File;
use socket_tune::configure;
use std::sync::{Arc, Mutex};
use zest_crypto::Spake2Pairing;
#[path = "route.rs"]
mod route;
struct Secure {
    cancel1: bool,
    auto_route: bool,
    root: [u8; 32],
    host: bool,
    tx: u64,
    rx: u64,
    batch: u64,
}
impl Secure {
    fn new(pair: Spake2Pairing, msg: Value, host: bool) -> io::Result<Self> {
        let bytes: Vec<u8> = serde_json::from_value(msg)?;
        let root = pair
            .finish(&bytes)
            .map_err(|_| invalid("Invalid pairing"))?;
        Ok(Self {
            root,
            host,
            tx: 0,
            rx: 0,
            batch: 0,
            auto_route: false,
            cancel1: false,
        })
    }
    fn control(&mut self, send: bool) -> (Aes128Gcm, [u8; 12]) {
        let key = blake3::keyed_hash(&self.root, b"ZDF2-control");
        let mut n = [0; 12];
        n[0] = (self.host == send) as u8;
        let c = if send { &mut self.tx } else { &mut self.rx };
        n[4..].copy_from_slice(&c.to_le_bytes());
        *c += 1;
        (Aes128Gcm::new_from_slice(&key.as_bytes()[..16]).unwrap(), n)
    }
    fn send(&mut self, s: &mut TcpStream, v: Value) -> io::Result<()> {
        let (a, n) = self.control(true);
        let b = a
            .encrypt(Nonce::from_slice(&n), serde_json::to_vec(&v)?.as_slice())
            .map_err(|_| invalid("Control encryption failed"))?;
        if b.len() > 1024 * 1024 {
            return Err(invalid("Message too large"));
        }
        s.write_all(&(b.len() as u32).to_le_bytes())?;
        s.write_all(&b)
    }
    fn recv(&mut self, s: &mut TcpStream) -> io::Result<Value> {
        let (a, n) = self.control(false);
        let mut l = [0; 4];
        s.read_exact(&mut l)?;
        let len = u32::from_le_bytes(l) as usize;
        if len > 1024 * 1024 {
            return Err(invalid("Message too large"));
        }
        let mut b = vec![0; len];
        s.read_exact(&mut b)?;
        let data = a
            .decrypt(Nonce::from_slice(&n), b.as_slice())
            .map_err(|_| invalid("Invalid session message"))?;
        Ok(serde_json::from_slice(&data)?)
    }
    fn data(&mut self, send: bool) -> frame::Cipher {
        self.batch += 1;
        let k = blake3::keyed_hash(&self.root, format!("ZDF2-data-{}", self.batch).as_bytes());
        frame::Cipher::new(k.as_bytes(), (self.host == send) as u8)
    }
}

fn accept_lanes(
    listener: &TcpListener,
    control: &mut TcpStream,
    addr: SocketAddr,
    ticket: &str,
    width: usize,
) -> io::Result<Vec<TcpStream>> {
    let mut lanes = Vec::new();
    let until = Instant::now() + Duration::from_secs(3);
    while lanes.len() < width && Instant::now() < until {
        match listener.accept() {
            Ok((mut socket, peer)) if peer.ip() == addr.ip() => {
                socket.set_nonblocking(false)?;
                socket.set_read_timeout(Some(Duration::from_millis(500)))?;
                let mut key = [0; 32];
                if socket.read_exact(&mut key).is_err() || key != ticket.as_bytes() {
                    continue;
                }
                configure(&socket)?;
                socket.write_all(&[lanes.len() as u8])?;
                lanes.push(socket);
            }
            _ => thread::sleep(Duration::from_millis(1)),
        }
    }
    let mut count = [0];
    control.read_exact(&mut count)?;
    if count[0] as usize != width || lanes.len() != width {
        lanes.clear();
    }
    control.write_all(&[lanes.len() as u8])?;
    Ok(lanes)
}
fn join_lanes(
    control: &mut TcpStream,
    addr: SocketAddr,
    ticket: &str,
    width: usize,
    source: Option<std::net::IpAddr>,
) -> io::Result<Vec<TcpStream>> {
    let mut lanes = Vec::new();
    if ticket.len() != 32 || !ticket.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("Invalid session"));
    }
    let timeout = Duration::from_millis(950);
    for i in 0..width {
        let Ok(mut socket) = socket_tune::connect_from(&addr, timeout, source) else {
            break;
        };
        socket.set_read_timeout(Some(timeout))?;
        socket.set_write_timeout(Some(timeout))?;
        let mut ack = [0];
        if socket.write_all(ticket.as_bytes()).is_err()
            || socket.read_exact(&mut ack).is_err()
            || ack[0] as usize != i
        {
            break;
        }
        configure(&socket)?;
        lanes.push(socket);
    }
    control.write_all(&[lanes.len() as u8])?;
    let mut count = [0];
    control.read_exact(&mut count)?;
    if count[0] == 0 {
        lanes.clear();
    } else if count[0] as usize != lanes.len() {
        return Err(invalid("Incomplete session"));
    }
    Ok(lanes)
}
#[derive(Default)]
struct CancelState {
    control: Option<TcpStream>,
    lanes: Vec<TcpStream>,
    requested: bool,
    supported: bool,
    active: bool,
}
#[derive(Clone, Default)]
pub struct Cancel(Arc<Mutex<CancelState>>);
impl Cancel {
    /// Interrupt only the current batch on peers that negotiated cancel1.
    pub fn stop(&self) {
        let mut state = self.0.lock().unwrap();
        if !state.active {
            return;
        }
        state.requested = true;
        if !state.supported {
            if let Some(socket) = &state.control {
                let _ = socket.shutdown(std::net::Shutdown::Both);
            }
        }
        for socket in &state.lanes {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }
    #[cfg(target_os = "android")]
    pub(crate) fn close(&self) {
        let state = self.0.lock().unwrap();
        for socket in state.control.iter().chain(&state.lanes) {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }
    fn finish(&self) -> bool {
        let mut state = self.0.lock().unwrap();
        state.lanes.clear();
        state.active = false;
        std::mem::take(&mut state.requested)
    }
}
// Peek without consuming any part of the next authenticated control record.
fn pending(s: &TcpStream) -> io::Result<bool> {
    s.set_nonblocking(true)?;
    let result = s.peek(&mut [0; 1]);
    s.set_nonblocking(false)?;
    match result {
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(false),
        Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
        other => other.map(|_| true),
    }
}
type Paired = (TcpStream, String, Secure);
pub struct Session {
    pub cancel: Cancel,
    #[cfg(target_os = "android")]
    pub(crate) inputs: Arc<Mutex<Vec<File>>>,
    #[cfg(target_os = "android")]
    pub(crate) outputs: Arc<Mutex<Vec<File>>>,
    pub port: u16,
    pub commands: Sender<Value>,
    pub events: Receiver<Value>,
}
struct Engine {
    tuner: tuning::Tuner,
    cancel: Cancel,
    name: String,
    folder: PathBuf,
    listener: TcpListener,
    commands: Receiver<Value>,
    events: Sender<Value>,
    pin: String,
    token: String,
    expires: Instant,
    attempts: u8,
    seq: u64,
    resumable: bool,
    inputs: Arc<Mutex<Vec<File>>>,
    outputs: Arc<Mutex<Vec<File>>>,
}
fn field<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn packet(s: &mut TcpStream, v: Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(&v)?;
    if bytes.len() > 1024 {
        return Err(invalid("Name too long"));
    }
    let mut msg = b"ZP03".to_vec();
    msg.extend((bytes.len() as u16).to_be_bytes());
    msg.extend(bytes);
    s.write_all(&msg)
}
fn read_packet(s: &mut TcpStream) -> io::Result<Value> {
    let mut head = [0; 6];
    s.read_exact(&mut head)?;
    let n = u16::from_be_bytes([head[4], head[5]]) as usize;
    if &head[..4] != b"ZP03" || n > 1024 {
        return Err(invalid("Incompatible device"));
    }
    let mut bytes = vec![0; n];
    s.read_exact(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}
fn label(v: &Value) -> io::Result<String> {
    let name = field(v, "name");
    if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
        return Err(invalid("Invalid name"));
    }
    Ok(name.into())
}
impl Session {
    pub fn start(name: String, folder: PathBuf, _legacy: bool) -> io::Result<Self> {
        Self::with_profiles(name, folder, None)
    }
    pub fn with_profiles(
        name: String,
        folder: PathBuf,
        profiles: Option<PathBuf>,
    ) -> io::Result<Self> {
        let listener = socket_tune::listener()?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let (tx, commands) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let cancel = Cancel::default();
        let inputs = Arc::new(Mutex::new(vec![]));
        let outputs = Arc::new(Mutex::new(vec![]));
        let mut engine = Engine {
            tuner: tuning::Tuner::open(profiles)?,
            cancel: cancel.clone(),
            name,
            folder,
            listener,
            commands,
            events,
            pin: String::new(),
            token: String::new(),
            expires: Instant::now(),
            attempts: 0,
            seq: 0,
            resumable: false,
            inputs: inputs.clone(),
            outputs: outputs.clone(),
        };
        engine.rotate()?;
        thread::spawn(move || engine.run());
        Ok(Self {
            cancel,
            port,
            commands: tx,
            #[cfg(target_os = "android")]
            inputs,
            #[cfg(target_os = "android")]
            outputs,
            events: rx,
        })
    }
}
impl Engine {
    fn emit(&self, v: Value) {
        let _ = self.events.send(v);
    }
    fn rotate(&mut self) -> io::Result<()> {
        let mut bytes = [0; 20];
        getrandom::getrandom(&mut bytes).map_err(|_| invalid("Random source unavailable"))?;
        self.pin = format!(
            "{:04}",
            u32::from_le_bytes(bytes[..4].try_into().unwrap()) % 10000
        );
        self.token = bytes[4..].iter().map(|x| format!("{x:02x}")).collect();
        self.expires = Instant::now() + Duration::from_secs(300);
        self.attempts = 0;
        self.emit(json!({"event":"ready","port":self.listener.local_addr()?.port(),"pin":self.pin,"token":self.token}));
        Ok(())
    }
    fn approve(&mut self, watch: Option<&TcpStream>, mut question: Value) -> bool {
        self.seq += 1;
        question["id"] = json!(self.seq);
        self.emit(question);
        let end = Instant::now() + Duration::from_secs(50);
        while Instant::now() < end {
            if let Some(socket) = watch {
                if pending(socket).unwrap_or(true) {
                    return false;
                }
            }
            let timeout = end
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(30));
            let v = match self.commands.recv_timeout(timeout) {
                Ok(v) => v,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return false,
            };
            match field(&v, "op") {
                "answer" if v["id"] == self.seq => return v["yes"] == true,
                "send" => self
                    .emit(json!({"event":"failed","message":"Finish the incoming request first"})),
                "leave" => return false,
                _ => {}
            }
        }
        self.emit(json!({"event":"status","message":"Request expired"}));
        false
    }
    fn accept(&mut self, mut s: TcpStream, addr: SocketAddr) -> io::Result<Option<Paired>> {
        s.set_nonblocking(false)?;
        configure(&s)?;
        s.set_read_timeout(Some(Duration::from_secs(3)))?;
        let request = read_packet(&mut s)?;
        let code = request["code"] == true;
        if Instant::now() >= self.expires {
            self.rotate()?;
            return Ok(None);
        }
        let pair = Spake2Pairing::start(if code { &self.pin } else { &self.token });
        packet(&mut s, json!({"msg":pair.outbound_msg}))?;
        self.attempts += 1;
        let secure = Secure::new(pair, request["msg"].clone(), true);
        if self.attempts >= 5 {
            self.rotate()?
        }
        let mut secure = secure?;
        let hello = secure.recv(&mut s)?;
        secure.cancel1 = hello["cancel1"] == true;
        secure.auto_route = hello["routes"] == 1;
        let name = label(&hello)?;
        configure(&s)?;
        if !self.approve(None,json!({"event":"pair","name":name,"address":addr.ip().to_string(),"method":if code{"Code"}else{"QR"}})){
 secure.send(&mut s,json!({"error":"Pairing declined"}))?;
 self.rotate()?;return Ok(None)
 }
        secure.send(&mut s, json!({"name":self.name,"routes":1,"cancel1":true}))?;
        Ok(Some((s, name, secure)))
    }
    fn join(&self, c: &Value) -> io::Result<Paired> {
        let addr: SocketAddr = field(c, "address")
            .parse()
            .map_err(|_| invalid("Check the address"))?;
        let key = field(c, "key");
        if !matches!(addr.ip(),std::net::IpAddr::V4(a) if a.is_private()||a.is_link_local()||a.is_loopback())
            || addr.port() < 1024
            || !(key.len() == 4 && key.bytes().all(|b| b.is_ascii_digit())
                || key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(invalid("Invalid local invitation"));
        }
        self.emit(json!({"event":"status","message":"Waiting for the other device to accept…"}));
        let mut s = socket_tune::connect(&addr, Duration::from_secs(6))?;
        configure(&s)?;
        let pair = Spake2Pairing::start(key);
        packet(&mut s, json!({"msg":pair.outbound_msg,"code":key.len()==4}))?;
        let response = read_packet(&mut s)?;
        let mut secure = Secure::new(pair, response["msg"].clone(), false)?;
        secure.send(&mut s, json!({"name":self.name,"routes":1,"cancel1":true}))?;
        let response = secure
            .recv(&mut s)
            .map_err(|_| invalid("Code expired, incorrect or declined"))?;
        secure.cancel1 = response["cancel1"] == true;
        secure.auto_route = response["routes"] == 1;
        Ok((s, label(&response)?, secure))
    }
    fn run(&mut self) {
        loop {
            let cmd = self.commands.try_recv();
            let result = match cmd {
                Err(TryRecvError::Disconnected) => return,
                Ok(c) => match field(&c, "op") {
                    "join" => self.join(&c).map(Some),
                    "send" => {
                        self.emit(json!({"event":"failed","message":"Pair a device first"}));
                        continue;
                    }
                    "refresh" => {
                        let _ = self.rotate();
                        continue;
                    }
                    _ => continue,
                },
                Err(TryRecvError::Empty) => {
                    if Instant::now() >= self.expires && self.rotate().is_err() {
                        return;
                    }
                    match self.listener.accept() {
                        Ok((s, addr)) => self.accept(s, addr),
                        Err(_) => {
                            thread::sleep(Duration::from_millis(25));
                            continue;
                        }
                    }
                }
            };
            match result {
                Ok(Some((mut s, name, secure))) => {
                    let result=s.try_clone().and_then(|control|{
                        *self.cancel.0.lock().unwrap()=CancelState{control:Some(control),supported:secure.cancel1,..Default::default()};
                        self.emit(json!({"event":"connected","name":name,"adaptive":true,"canCancel":secure.cancel1}));
                        self.connected(&mut s, &name, secure)
                    });
                    let cancelled = std::mem::take(&mut *self.cancel.0.lock().unwrap()).requested;
                    let message = if cancelled {
                        "Transfer cancelled. Pair again to share.".into()
                    } else {
                        result
                            .err()
                            .map(friendly)
                            .unwrap_or_else(|| "Disconnected".into())
                    };
                    self.emit(json!({"event":"disconnected","message":message,"resumable":self.resumable}));
                    self.resumable = false;
                    self.inputs.lock().unwrap().clear();
                    self.outputs.lock().unwrap().clear();
                    if self.rotate().is_err() {
                        return;
                    }
                }
                Ok(None) => {}
                Err(e) => self.emit(json!({"event":"status","message":friendly(e)})),
            }
        }
    }
    fn cancelled(&self) {
        self.cancel.finish();
        self.outputs.lock().unwrap().clear();
        self.emit(json!({"event":"cancelled","message":"Transfer cancelled. Still connected."}));
    }

    // The sender sends exactly one decision, even if approval races withdrawal.
    fn wait_answer(&self, s: &mut TcpStream, secure: &mut Secure) -> io::Result<Option<Value>> {
        if !secure.cancel1 {
            return secure.recv(s).map(Some);
        }
        let start = Instant::now();
        while !pending(s)? && !self.cancel.0.lock().unwrap().requested {
            if start.elapsed() > Duration::from_secs(65) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(20));
        }
        let withdraw = self.cancel.0.lock().unwrap().requested;
        secure.send(s, json!({"withdraw":withdraw}))?;
        let answer = secure.recv(s)?;
        Ok((!withdraw).then_some(answer))
    }
    fn withdrawn(s: &mut TcpStream, secure: &mut Secure) -> io::Result<bool> {
        if !secure.cancel1 {
            return Ok(false);
        }
        secure.recv(s)?["withdraw"]
            .as_bool()
            .ok_or_else(|| invalid("Missing transfer decision"))
    }
    fn connected(&mut self, s: &mut TcpStream, name: &str, mut secure: Secure) -> io::Result<()> {
        loop {
            if let Ok((other, _)) = self.listener.accept() {
                drop(other)
            }
            let cmd = match self.commands.try_recv() {
                Ok(v) if v["op"] == "leave" => return Ok(()),
                Ok(v) if v["op"] == "send" => Some(v),
                Err(TryRecvError::Disconnected) => return Ok(()),
                _ => None,
            };
            let send = cmd.is_some();
            let mut peer = None;
            let mut inputs = vec![];
            let offer: Offer = if let Some(v) = &cmd {
                inputs = std::mem::take(&mut *self.inputs.lock().unwrap());
                let o = Offer {
                    sender: self.name.clone(),
                    files: serde_json::from_value(v["files"].clone())?,
                };
                if let Err(e) = o.total() {
                    self.emit(json!({"event":"failed","message":e.to_string()}));
                    continue;
                }
                // Check the selection before presenting an offer. A moved or
                // changed source should not break an otherwise healthy session.
                if inputs.is_empty() {
                    let opened: io::Result<Vec<_>> = v["files"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .zip(&o.files)
                        .map(|(f, item)| {
                            let file = File::open(field(f, "path"))?;
                            if file.metadata()?.len() != item.size {
                                return Err(invalid("File size changed"));
                            }
                            Ok(file)
                        })
                        .collect();
                    match opened {
                        Ok(files) => inputs = files,
                        Err(_) => {
                            self.emit(json!({"event":"failed","message":"A selected file changed or is unavailable. Clear the selection and choose it again."}));
                            continue;
                        }
                    }
                }
                if inputs.len() != o.files.len() {
                    self.emit(json!({"event":"failed","message":"Choose the files again."}));
                    continue;
                }
                self.cancel.0.lock().unwrap().active = true;
                self.emit(json!({"event":"status","message":"Waiting for approval…"}));
                s.write_all(b"F")?;
                let mut msg = json!(o);
                msg["tune1"] = json!(self.tuner.id);
                secure.send(s, msg)?;
                o
            } else {
                s.set_nonblocking(true)?;
                let mut b = [0];
                let r = s.read(&mut b);
                s.set_nonblocking(false)?;
                match r {
                    Ok(1) if b == *b"F" => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(15));
                        continue;
                    }
                    _ => return Ok(()),
                }
                let msg = secure.recv(s)?;
                peer = serde_json::from_value::<[u8; 16]>(msg["tune1"].clone()).ok();
                serde_json::from_value(msg)?
            };
            let total = offer.total()?;
            let plan;
            let mut config = tuning::Config::BASE;
            let mut adaptive = false;
            let mut key = String::new();
            let mut stage = None;
            if send {
                let Some(answer) = self.wait_answer(s, &mut secure)? else {
                    self.cancelled();
                    continue;
                };
                if answer["yes"] != true {
                    self.cancel.finish();
                    self.emit(json!({"event":"failed","message":"Transfer declined"}));
                    continue;
                }
                if let Some(value) = answer.get("tune1") {
                    config = serde_json::from_value(value.clone())?;
                    if !config.valid() {
                        return Err(invalid("Unsupported transfer settings"));
                    }
                    adaptive = true;
                }
                plan = parallel::Plan::with_chunk(&offer, config.chunk)?;
                plan.load(&serde_json::from_value::<Vec<u8>>(answer["mask"].clone())?)?;
                if plan.mask().iter().any(|&x| x != 0) {
                    secure.send(s, json!(plan.proof(&inputs)?))?;
                    if secure.recv(s)? != true {
                        plan.reset()
                    }
                }
            } else {
                self.cancel.0.lock().unwrap().active = true;
                if offer.sender != name
                    || !self.approve(secure.cancel1.then_some(&*s),
                        json!({"event":"offer","batch":blake3::hash(&serde_json::to_vec(&offer)?).to_hex().to_string(),"name":name,"files":offer.files,"bytes":total}),
                    )
                {
                    secure.send(s, json!({"yes":false}))?;
                    self.cancel.finish();
                    if Self::withdrawn(s,&mut secure)?{self.cancelled();}
                    continue;
                }
                let files = std::mem::take(&mut *self.outputs.lock().unwrap());
                if let Some(id) = peer {
                    adaptive = true;
                    let network = match s.local_addr()?.ip() {
                        std::net::IpAddr::V4(v) => v.octets()[..3].to_vec(),
                        std::net::IpAddr::V6(v) => v.octets()[..8].to_vec(),
                    };
                    key = blake3::hash(&[id.as_slice(), &network].concat())
                        .to_hex()
                        .to_string();
                    config = self.tuner.pick(&key, total);
                    if let Some(chunk) = stage::Stage::previous(&self.folder, &offer)? {
                        config.chunk = chunk;
                    }
                }
                plan = parallel::Plan::with_chunk(&offer, config.chunk)?;
                let out = stage::Stage::open(&self.folder, &offer, &plan, files)?;
                let mut response = json!({"yes":true,"mask":plan.mask()});
                if adaptive {
                    response["tune1"] = json!(config)
                }
                secure.send(s, response)?;
                if Self::withdrawn(s, &mut secure)? {
                    drop(out);
                    self.cancelled();
                    continue;
                }
                if plan.mask().iter().any(|&x| x != 0) {
                    let same = secure.recv(s)? == json!(plan.proof(&out.files)?);
                    if !same {
                        plan.reset()
                    }
                    secure.send(s, json!(same))?;
                }
                stage = Some(out);
            }
            let (lanes, route) = if total < parallel::LARGE {
                (vec![s.try_clone()?], String::new())
            } else {
                route::open(&self.listener, s, &mut secure, send, config.lanes)?
            };
            if lanes.is_empty() {
                return Err(invalid("Could not open data lanes"));
            }
            {
                let mut state = self.cancel.0.lock().unwrap();
                // Small files share the control socket. Drain those bounded frames
                // and veto publication at the decision barrier instead of closing it.
                if total >= parallel::LARGE {
                    for l in &lanes {
                        state.lanes.push(l.try_clone()?);
                        if state.requested {
                            let _ = l.shutdown(std::net::Shutdown::Both);
                        }
                    }
                }
            }
            let files = stage.as_ref().map_or(&inputs, |st| &st.files);
            let resumed = plan.completed_bytes();
            let start = Instant::now();
            let last = Mutex::new((start, 0));
            let label = if send { "Sending" } else { "Receiving" };
            let events = &self.events;
            self.emit(json!({"event":"progress","route":route,"done":resumed,"resumed":resumed,"total":total,"label":label,"ms":0}));
            let result = plan.run(&lanes, files, &offer, secure.data(send), send, |n| {
                let mut l = last.lock().unwrap();
                if l.0.elapsed() >= Duration::from_millis(100) && n > l.1 {
                    *l = (Instant::now(), n);
                    let ms = start.elapsed().as_millis() as u64;
                    let event =
                        json!({"event":"progress","route":route,"done":n,"resumed":resumed,"total":total,"label":label,"ms":ms});
                    let _ = events.send(event);
                }
            });
            let requested = self.cancel.finish();
            let result = if secure.cancel1 {
                // Both peers decide before publishing. An aborted lane alone never
                // counts as user cancellation, so genuine failures remain resumable.
                let decision = (|| -> io::Result<bool> {
                    secure.send(s, json!({"cancel":requested,"ok":result.is_ok()}))?;
                    let remote = secure.recv(s)?;
                    let cancelled = remote["cancel"]
                        .as_bool()
                        .ok_or_else(|| invalid("Missing batch decision"))?;
                    if requested || cancelled {
                        return Ok(true);
                    }
                    if remote["ok"] != true {
                        return Err(io::ErrorKind::ConnectionAborted.into());
                    }
                    Ok(false)
                })();
                match decision {
                    Ok(true) => {
                        drop(stage);
                        drop(inputs);
                        self.cancelled();
                        continue;
                    }
                    Ok(false) => result,
                    Err(e) => result.and(Err(e)),
                }
            } else {
                result
            };
            if let Err(e) = result {
                if !requested
                    && matches!(
                        e.kind(),
                        io::ErrorKind::UnexpectedEof
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::BrokenPipe
                    )
                {
                    if let Some(st) = &mut stage {
                        st.save(&plan)?;
                        self.resumable = plan.mask().iter().any(|x| *x != 0);
                    }
                }
                return Err(e);
            }
            let local = result?;
            self.emit(json!({"event":"status","message":"Finishing transfer…","finishing":true}));
            let summary = |seconds: f64| {
                format!(
                    "{} streams · {} KiB · {:.1} MB/s",
                    lanes.len(),
                    config.chunk / 1024,
                    (total - resumed) as f64 / 1e6 / seconds.max(0.000001)
                )
            };
            let elapsed = start.elapsed().as_secs_f64();
            let rate = (total - resumed) as f64 / 1e6 / elapsed.max(0.000001);
            if let Some(out) = stage {
                let remote = if adaptive {
                    Some(serde_json::from_value::<tuning::Stats>(secure.recv(s)?)?)
                } else {
                    None
                };
                let summary = summary(elapsed);
                let profile = format!(
                    "{summary}\nReceiver · {}{}",
                    local.describe(),
                    remote.map_or(String::new(), |st| format!("\nSender · {}", st.describe()))
                );
                #[cfg(not(target_os = "android"))]
                let paths = out.commit(&self.folder, &offer)?;
                #[cfg(target_os = "android")]
                let paths = {
                    drop(out);
                    self.emit(json!({"event":"commit"}));
                    let v = self
                        .commands
                        .recv_timeout(Duration::from_secs(60))
                        .map_err(|_| invalid("Could not publish downloads"))?;
                    if v["op"] != "published" {
                        return Err(invalid("Download interrupted"));
                    }
                    v["paths"].clone()
                };
                self.emit(json!({"event":"saved","profile":profile,"paths":paths,"bytes":total,"route":route,"resumed":resumed,"ms":start.elapsed().as_millis() as u64}));
                secure.send(s, json!({"saved":true,"stats":local}))?;
                if adaptive
                    && (tuning::MIN..=128 << 30).contains(&total)
                    && resumed == 0
                    && !local.compressed
                {
                    self.tuner.learn(key, config, rate)
                }
            } else {
                if adaptive {
                    secure.send(s, json!(local))?;
                }
                let receipt = secure.recv(s)?;
                let summary = summary(start.elapsed().as_secs_f64());
                let profile = format!(
                    "{summary}\nSender · {}{}",
                    local.describe(),
                    serde_json::from_value::<tuning::Stats>(receipt["stats"].clone()).map_or(
                        String::new(),
                        |st| format!("\nReceiver · {}", st.describe())
                    )
                );
                if receipt["saved"] != true {
                    return Err(invalid("Missing receipt"));
                }
                self.emit(json!({"event":"sent","profile":profile,"files":offer.files,"bytes":total,"route":route,"resumed":resumed,"ms":start.elapsed().as_millis() as u64}));
            }
        }
    }
}
fn friendly(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::InvalidData {
        return e.to_string();
    }
    "Connection lost. Check Wi-Fi and pair again.".into()
}
