use super::*;
use frame::*;
use fs::File;
use io_positional as pos;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
pub const LANES: usize = 6;
pub const LARGE: u64 = 4 * 1024 * 1024;
const PACK: u32 = u32::MAX;
const END: u32 = PACK - 1;
#[derive(Default)]
struct Block {
    parts: Vec<(usize, u64, usize)>,
    len: usize,
    packed: bool,
}
impl Block {
    fn header(&self, index: u32) -> Zdf2Header {
        let (id, off, _) = self.parts[0];
        Zdf2Header {
            file_id: if self.packed { PACK } else { id as u32 },
            chunk_index: index,
            flags: if self.packed { PACKED_BATCH } else { 0 },
            file_offset: if self.packed { 0 } else { off },
            uncompressed_len: self.len as u32,
            ..Default::default()
        }
    }
    fn visit(&self, files: &[File], b: &mut Vec<u8>, send: bool) -> io::Result<()> {
        if send {
            b.resize(self.len, 0)
        }
        if b.len() != self.len {
            return Err(invalid("Bad block length"));
        }
        let mut i = 0;
        for &(id, off, n) in &self.parts {
            if self.packed {
                for v in [id as u32, off as u32, n as u32] {
                    if send {
                        b[i..i + 4].copy_from_slice(&v.to_le_bytes())
                    } else if b[i..i + 4] != v.to_le_bytes() {
                        return Err(invalid("Bad packed entry"));
                    }
                    i += 4;
                }
            }
            if send {
                pos::read(&files[id], off, &mut b[i..i + n])?
            } else {
                pos::write(&files[id], off, &b[i..i + n])?
            }
            i += n;
        }
        Ok(())
    }
}
pub struct Plan {
    pub chunk: usize,
    blocks: Vec<Block>,
    bits: Vec<AtomicU8>,
}
impl Plan {
    #[cfg(test)]
    pub fn new(o: &Offer) -> io::Result<Self> {
        Self::with_chunk(o, CHUNK)
    }
    pub fn with_chunk(o: &Offer, chunk: usize) -> io::Result<Self> {
        if !tuning::CHUNKS.contains(&chunk) {
            return Err(invalid("Unsupported chunk"));
        }
        if o.total()? > 1 << 40 {
            return Err(invalid("Batch exceeds 1 TiB"));
        }
        let mut blocks: Vec<Block> = vec![];
        for (id, f) in o.files.iter().enumerate() {
            let packed = f.size < LARGE;
            let mut off = 0;
            while off < f.size {
                if !packed
                    || !blocks
                        .last()
                        .is_some_and(|b| b.packed && b.len + 12 < chunk)
                {
                    blocks.push(Block {
                        packed,
                        ..Default::default()
                    });
                }
                let b = blocks.last_mut().unwrap();
                if packed {
                    b.len += 12
                }
                let n = (f.size - off).min((chunk - b.len) as u64) as usize;
                b.parts.push((id, off, n));
                b.len += n;
                off += n as u64;
            }
        }
        let bits = (0..blocks.len().div_ceil(8))
            .map(|_| AtomicU8::new(0))
            .collect();
        Ok(Self {
            chunk,
            blocks,
            bits,
        })
    }
    fn mark(&self, i: usize) -> bool {
        let m = 1 << (i % 8);
        self.bits[i / 8].fetch_or(m, Relaxed) & m == 0
    }
    fn has(&self, i: usize) -> bool {
        self.bits[i / 8].load(Relaxed) & (1 << (i % 8)) != 0
    }
    pub fn mask(&self) -> Vec<u8> {
        self.bits.iter().map(|v| v.load(Relaxed)).collect()
    }
    pub fn load(&self, b: &[u8]) -> io::Result<()> {
        if b.len() != self.bits.len() {
            return Err(invalid("Bad resume mask"));
        }
        for (a, x) in self.bits.iter().zip(b) {
            a.store(*x, Relaxed)
        }
        Ok(())
    }
    // Recheck only interrupted ranges on both endpoints. No digest of local files is sent by the receiver.
    pub fn proof(&self, files: &[File]) -> io::Result<[u8; 32]> {
        let mut h = blake3::Hasher::new();
        let mut b = vec![];
        for (i, block) in self.blocks.iter().enumerate() {
            if self.has(i) {
                block.visit(files, &mut b, true)?;
                h.update(&b);
            }
        }
        Ok(*h.finalize().as_bytes())
    }
    pub fn reset(&self) {
        for b in &self.bits {
            b.store(0, Relaxed)
        }
    }
    pub fn completed_bytes(&self) -> u64 {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(i, _)| self.has(*i))
            .flat_map(|(_, b)| &b.parts)
            .map(|p| p.2 as u64)
            .sum()
    }
    pub fn run(
        &self,
        streams: &[TcpStream],
        files: &[File],
        offer: &Offer,
        cipher: Cipher,
        send: bool,
        progress: impl Fn(u64) + Sync,
    ) -> io::Result<tuning::Stats> {
        let stats = std::sync::Mutex::new(tuning::Stats::default());
        let probes: Vec<_> = offer.files.iter().map(|f| send && probe(&f.name)).collect();
        let next = AtomicU32::new(0);
        let claimed: Vec<_> = self.mask().into_iter().map(AtomicU8::new).collect();
        let bytes = |b: &Block| b.parts.iter().map(|p| p.2 as u64).sum::<u64>();
        let done = AtomicU64::new(self.completed_bytes());
        let work = |lane, stream: &TcpStream, worker: &mut Worker| -> io::Result<()> {
            let mut buf = Vec::with_capacity(self.chunk);
            loop {
                let (i, b) = if send {
                    let i = next.fetch_add(1, Relaxed);
                    let Some(b) = self.blocks.get(i as usize) else {
                        buf.clear();
                        return cipher.send(
                            stream,
                            Zdf2Header {
                                file_id: END,
                                chunk_index: lane,
                                ..Default::default()
                            },
                            &mut buf,
                            false,
                            worker,
                        );
                    };
                    if self.has(i as usize) {
                        continue;
                    }
                    let now = std::time::Instant::now();
                    b.visit(files, &mut buf, true)?;
                    worker.stats.disk += now.elapsed().as_nanos() as u64;
                    cipher.send(
                        stream,
                        b.header(i),
                        &mut buf,
                        b.parts.iter().all(|p| probes[p.0]),
                        worker,
                    )?;
                    (i as usize, b)
                } else {
                    let h = cipher.recv(stream, &mut buf, worker)?;
                    if h.file_id == END && h.chunk_index == lane && buf.is_empty() {
                        return Ok(());
                    }
                    let i = h.chunk_index as usize;
                    let b = self.blocks.get(i).ok_or_else(|| invalid("Invalid block"))?;
                    let expected = b.header(h.chunk_index);
                    let m = 1 << (i % 8);
                    if h.file_id != expected.file_id
                        || h.file_offset != expected.file_offset
                        || h.flags & PACKED_BATCH != expected.flags
                        || claimed[i / 8].fetch_or(m, Relaxed) & m != 0
                    {
                        return Err(invalid("Unexpected block"));
                    }
                    let now = std::time::Instant::now();
                    b.visit(files, &mut buf, false)?;
                    worker.stats.disk += now.elapsed().as_nanos() as u64;
                    (i, b)
                };
                self.mark(i);
                let n = bytes(b);
                progress(done.fetch_add(n, Relaxed) + n);
            }
        };
        std::thread::scope(|scope| {
            let mut jobs = vec![];
            for (i, s) in streams.iter().enumerate() {
                let task = &work;
                let stats = &stats;
                jobs.push(scope.spawn(move || {
                    let mut worker = Worker {
                        limit: self.chunk,
                        ..Default::default()
                    };
                    let r = task(i as u32, s, &mut worker);
                    stats.lock().unwrap().merge(worker.stats);
                    if r.is_err() {
                        for other in streams {
                            let _ = other.shutdown(std::net::Shutdown::Both);
                        }
                    }
                    r
                }));
            }
            // Prefer the root verification failure over a secondary EOF on another lane.
            let mut result = Ok(());
            for j in jobs {
                if let Err(e) = j.join().map_err(|_| invalid("Transfer worker failed"))? {
                    if result.is_ok() || e.kind() == io::ErrorKind::InvalidData {
                        result = Err(e)
                    }
                }
            }
            result
        })?;
        if done.load(Relaxed) != offer.total()? {
            return Err(invalid("Missing chunks"));
        }
        Ok(stats.into_inner().unwrap())
    }
}
#[test]
fn packed_and_resume() -> io::Result<()> {
    let o = Offer {
        sender: "t".into(),
        files: ["a", "b"]
            .map(|name| Item {
                name: name.into(),
                size: 3,
            })
            .to_vec(),
    };
    let plan = Plan::new(&o)?;
    assert_eq!(plan.blocks.len(), 1);
    let p = std::env::temp_dir().join(format!("zdpack{}", std::process::id()));
    fs::create_dir(&p)?;
    let files = ["a", "b"].map(|n| {
        OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(p.join(n))
            .unwrap()
    });
    let mut data = vec![0; 30];
    data[8] = 3;
    data[12..15].copy_from_slice(b"abc");
    data[15] = 1;
    data[23] = 3;
    data[27..].copy_from_slice(b"def");
    plan.blocks[0].visit(&files, &mut data, false)?;
    drop(files);
    assert_eq!(fs::read(p.join("b"))?, b"def");
    fs::remove_dir_all(p)?;
    let mask = Plan {
        chunk: CHUNK,
        blocks: vec![],
        bits: vec![0.into(), 0.into()],
    };
    for i in [0, 7, 9] {
        assert!(mask.mark(i));
    }
    assert_eq!(mask.mask(), [129, 2]);
    assert!(!mask.mark(7));
    Ok(())
}

#[test]
fn interrupted_ranges_and_existing_destination() -> io::Result<()> {
    let dir = std::env::temp_dir().join(format!("zdf-resume-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let o = Offer {
        sender: "fixture".into(),
        files: vec![Item {
            name: "sample.zip".into(),
            size: LARGE,
        }],
    };
    let src = dir.join("sample.zip");
    let mut original = vec![1; LARGE as usize];
    original[(1024 * 1024)..].fill(55);
    fs::write(&src, &original)?;
    let inputs = [File::open(&src)?];
    let plan = Plan::with_chunk(&o, 1024 * 1024)?;
    let mut st = stage::Stage::open(&dir, &o, &plan, vec![])?;
    let mut arena = vec![];
    plan.blocks[1].visit(&inputs, &mut arena, true)?;
    plan.blocks[1].visit(&st.files, &mut arena, false)?;
    plan.mark(1);
    st.save(&plan)?;
    drop(st);
    let resumed = Plan::with_chunk(&o, stage::Stage::previous(&dir, &o)?.unwrap())?;
    let st = stage::Stage::open(&dir, &o, &resumed, vec![])?;
    assert_eq!(resumed.mask(), [2]);
    assert_eq!(resumed.proof(&inputs)?, resumed.proof(&st.files)?);
    pos::write(&st.files[0], (1024 * 1024) as u64, &[7])?;
    assert_ne!(resumed.proof(&inputs)?, resumed.proof(&st.files)?);
    resumed.reset();
    for b in &resumed.blocks {
        b.visit(&inputs, &mut arena, true)?;
        b.visit(&st.files, &mut arena, false)?;
    }
    let paths = st.commit(&dir, &o)?;
    assert_ne!(paths[0], src);
    assert!(fs::read(&src)? == original && fs::read(&paths[0])? == original);
    drop(inputs);
    fs::remove_dir_all(dir)
}

#[test]
#[ignore = "30 encrypted loopback transfers"]
fn matrix() -> io::Result<()> {
    use std::net::TcpListener;
    let dir = std::env::temp_dir().join(format!("zd-matrix-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let mut data = vec![0; (32 << 20) + 15];
    getrandom::getrandom(&mut data).unwrap();
    let offer = Offer {
        sender: "bench".into(),
        files: vec![Item {
            name: "random.zip".into(),
            size: data.len() as u64,
        }],
    };
    fs::write(dir.join("in"), &data)?;
    let inputs = [File::open(dir.join("in"))?];
    let listener = TcpListener::bind("127.0.0.1:0")?;
    for width in tuning::STREAMS {
        for chunk in tuning::CHUNKS {
            let mut tx = vec![];
            let mut rx = vec![];
            for _ in 0..width {
                let s = TcpStream::connect(listener.local_addr()?)?;
                let r = listener.accept()?.0;
                socket_tune::configure(&s)?;
                socket_tune::configure(&r)?;
                tx.push(s);
                rx.push(r);
            }
            let outputs = [File::create(dir.join("out"))?];
            let a = Plan::with_chunk(&offer, chunk)?;
            let b = Plan::with_chunk(&offer, chunk)?;
            let mut key = [0; 32];
            getrandom::getrandom(&mut key).unwrap();
            let now = std::time::Instant::now();
            let (sender, receiver) = std::thread::scope(|scope| {
                let j =
                    scope.spawn(|| a.run(&tx, &inputs, &offer, Cipher::new(&key, 1), true, |_| {}));
                let result = b.run(&rx, &outputs, &offer, Cipher::new(&key, 1), false, |_| {});
                (j.join().unwrap(), result)
            });
            let rate = data.len() as f64 / 1e6 / now.elapsed().as_secs_f64();
            assert!(fs::read(dir.join("out"))? == data);
            println!(
                "{width} x {} KiB {rate:.2} MB/s | {} | {}",
                chunk / 1024,
                sender?.describe(),
                receiver?.describe()
            );
        }
    }
    drop(inputs);
    fs::remove_dir_all(dir)
}
