//! Stage each directory as a single, uncompressed ZIP so the receiver can keep
//! its normal, bounded file descriptor and leaf-name validation rules.
use super::StagedItem;
use std::{
    fs,
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc, Arc,
    },
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

type Result<T> = std::result::Result<T, String>;
#[derive(Default)]
pub struct Progress {
    pub bytes: std::sync::atomic::AtomicU64,
    pub count: AtomicUsize,
    pub stop: AtomicBool,
}
pub struct Job {
    pub progress: Arc<Progress>,
    pub result: mpsc::Receiver<Result<Vec<StagedItem>>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.progress.stop.store(true, Relaxed)
    }
}
pub fn start(paths: Vec<PathBuf>, source: bool) -> Job {
    let progress = Arc::new(Progress::default());
    let state = progress.clone();
    let (tx, result) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(
            paths
                .iter()
                .map(|p| {
                    stage(p, source, &state)
                        .map_err(|e| format!("Could not prepare {}. {e}", p.display()))
                })
                .collect(),
        );
    });
    Job { progress, result }
}
fn check(state: &Progress) -> io::Result<()> {
    if state.stop.load(Relaxed) {
        return Err(io::Error::other("Cancelled"));
    }
    Ok(())
}
fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.is_symlink()
}
fn entry(p: &Path) -> io::Result<String> {
    let name = p
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("Choose a named folder or file with a Unicode name"))?;
    if name.contains(['\\', ':']) {
        return Err(io::Error::other("Unsupported archive name"));
    }
    Ok(name.to_string())
}
const BLOCK: usize = 1024 * 1024;

struct Input {
    path: PathBuf,
    name: String,
    len: u64,
}

enum Ready {
    Directory(String),
    File(Input, fs::File, Vec<u8>),
}

fn unchanged(file: &fs::File, input: &Input) -> io::Result<()> {
    if file.metadata()?.len() != input.len {
        return Err(io::Error::other(format!(
            "{} changed during preparation",
            input.path.display()
        )));
    }
    Ok(())
}

fn prefetch(input: Input) -> io::Result<Ready> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    if input.len >= 8 * BLOCK as u64 {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_SEQUENTIAL_SCAN: u32 = 0x08000000;
        options.custom_flags(FILE_FLAG_SEQUENTIAL_SCAN);
    }
    let mut file = options
        .open(&input.path)
        .map_err(|e| io::Error::other(format!("{} ({e})", input.path.display())))?;
    let mut data = vec![0; input.len.min(BLOCK as u64) as usize];
    file.read_exact(&mut data)?;
    unchanged(&file, &input)?;
    Ok(Ready::File(input, file, data))
}

fn stopped<T>(_: mpsc::SendError<T>) -> io::Error {
    io::Error::other("Folder preparation stopped")
}

fn walk(
    root: PathBuf,
    name: String,
    source: bool,
    state: &Progress,
    jobs: mpsc::SyncSender<Input>,
    ready: mpsc::SyncSender<io::Result<Ready>>,
) -> io::Result<()> {
    let mut stack = vec![(root, name.clone())];
    while let Some((dir, prefix)) = stack.pop() {
        check(state)?;
        ready
            .send(Ok(Ready::Directory(format!("{prefix}/"))))
            .map_err(stopped)?;
        for item in fs::read_dir(dir)? {
            check(state)?;
            let item = item?;
            let p = item.path();
            let leaf = entry(&p)?;
            if source
                && (matches!(
                    leaf.as_str(),
                    "target"
                        | ".git"
                        | ".zestdeck"
                        | "build"
                        | "dist"
                        | "node_modules"
                        | ".env"
                        | "migration_telemetry.json"
                ) || leaf.starts_with("zd-test-")
                    || leaf.starts_with(".env.")
                    || leaf.ends_with(".keystore")
                    || leaf.ends_with(".jks"))
            {
                continue;
            }
            let m = item.metadata()?;
            if link(&m) {
                return Err(io::Error::other(format!(
                    "Cannot include link {}",
                    p.display()
                )));
            }
            let relative = format!("{prefix}/{leaf}");
            if m.is_dir() {
                stack.push((p, relative));
                continue;
            }
            if !m.is_file() {
                return Err(io::Error::other(format!(
                    "Unsupported entry {}",
                    p.display()
                )));
            }

            jobs.send(Input {
                path: p,
                name: relative,
                len: m.len(),
            })
            .map_err(stopped)?;
        }
    }
    Ok(())
}

// ZipWriter seeks back to patch each local header. Keep recent headers in
// memory so small entries don't force several seeks and flushes per file.
// The underlying cursor stays at base until the window is committed.
struct Window<'a> {
    file: &'a fs::File,
    base: u64,
    pending: io::Cursor<Vec<u8>>,
}
impl Window<'_> {
    fn commit(&mut self) -> io::Result<()> {
        let position = self.base + self.pending.position();
        self.file.write_all(self.pending.get_ref())?;
        if self.pending.position() != self.pending.get_ref().len() as u64 {
            self.file.seek(io::SeekFrom::Start(position))?;
        }
        self.pending.get_mut().clear();
        self.pending.set_position(0);
        self.base = position;
        Ok(())
    }
}
impl Write for Window<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.pending.position() as usize + bytes.len() > BLOCK {
            self.commit()?;
        }
        if bytes.len() >= BLOCK {
            let n = self.file.write(bytes)?;
            self.base += n as u64;
            return Ok(n);
        }
        self.pending.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.commit()?;
        self.file.flush()
    }
}
impl Seek for Window<'_> {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        match to {
            io::SeekFrom::Current(0) => return Ok(self.base + self.pending.position()),
            io::SeekFrom::Start(pos)
                if pos >= self.base && pos - self.base <= self.pending.get_ref().len() as u64 =>
            {
                self.pending.set_position(pos - self.base);
                return Ok(pos);
            }
            _ => {}
        }
        self.commit()?;
        self.base = self.file.seek(to)?;
        Ok(self.base)
    }
}

fn pack(
    root: PathBuf,
    name: String,
    source: bool,
    state: &Progress,
    output: &fs::File,
) -> io::Result<()> {
    let mut zip = ZipWriter::new(Window {
        file: output,
        base: 0,
        pending: io::Cursor::new(Vec::with_capacity(BLOCK)),
    });
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let readers = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .clamp(2, 6);
    std::thread::scope(|scope| -> io::Result<()> {
        let (jobs, queue) = mpsc::sync_channel(128);
        let queue = Arc::new(std::sync::Mutex::new(queue));
        // Limit open handles and prefetched data even on trees with millions of files.
        let (ready, items) = mpsc::sync_channel(8);
        for _ in 0..readers {
            let queue = queue.clone();
            let ready = ready.clone();
            scope.spawn(move || loop {
                let job = queue.lock().unwrap().recv();
                let Ok(input) = job else { break };
                if state.stop.load(Relaxed) || ready.send(prefetch(input)).is_err() {
                    break;
                }
            });
        }
        drop(queue);
        let walker = scope.spawn(move || walk(root, name, source, state, jobs, ready));
        let mut buf = vec![0u8; BLOCK];
        for item in items {
            check(state)?;
            match item? {
                Ready::Directory(name) => zip.add_directory(name, opts)?,
                Ready::File(input, mut file, data) => {
                    zip.start_file(
                        &input.name,
                        opts.large_file(input.len >= u64::from(u32::MAX)),
                    )?;
                    zip.write_all(&data)?;
                    state.bytes.fetch_add(data.len() as u64, Relaxed);
                    let mut left = input.len - data.len() as u64;
                    while left > 0 {
                        check(state)?;
                        let n = left.min(BLOCK as u64) as usize;
                        file.read_exact(&mut buf[..n])?;
                        zip.write_all(&buf[..n])?;
                        state.bytes.fetch_add(n as u64, Relaxed);
                        left -= n as u64;
                    }
                    if input.len > data.len() as u64 {
                        unchanged(&file, &input)?;
                    }
                    state.count.fetch_add(1, Relaxed);
                }
            }
        }
        walker
            .join()
            .map_err(|_| io::Error::other("Folder scan stopped"))?
    })?;
    check(state)?;
    zip.finish()?.flush()
}

fn stage(path: &Path, source: bool, state: &Progress) -> io::Result<StagedItem> {
    check(state)?;
    let meta = fs::symlink_metadata(path)?;
    if link(&meta) {
        return Err(io::Error::other("Select the original instead of a link"));
    }
    let name = entry(path)?;
    if meta.is_file() {
        return Ok(StagedItem {
            path: path.to_owned(),
            bytes: meta.len(),
            name,
            _archive: None,
        });
    }
    if !meta.is_dir() {
        return Err(io::Error::other("Unsupported file type"));
    }
    let tmp = tempfile::Builder::new()
        .prefix("zestdeck-")
        .suffix(".zip")
        .tempfile()?;
    let root = path.canonicalize()?;
    if tmp.path().canonicalize()?.starts_with(&root) {
        return Err(io::Error::other(
            "Choose a folder outside the temporary archive location",
        ));
    }
    let source = source && path.join("Cargo.toml").is_file();
    pack(root, name.clone(), source, state, tmp.as_file())?;
    let bytes = tmp.as_file().metadata()?.len();
    Ok(StagedItem {
        path: tmp.path().to_owned(),
        bytes,
        name: format!("{name}.zip"),
        _archive: Some(Arc::new(tmp)),
    })
}

#[test]
fn folder_roundtrip() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("Project");
    fs::create_dir_all(root.join("nested/empty"))?;
    for i in 0..520 {
        fs::write(root.join(format!("{i}.txt")), i.to_string())?;
    }
    fs::write(root.join("nested/0.txt"), "other")?;
    let item = stage(&root, false, &Progress::default())?;
    assert_eq!(item.name, "Project.zip");
    let mut archive = zip::ZipArchive::new(fs::File::open(&item.path)?)?;
    assert_eq!(archive.len(), 524);
    let out = tmp.path().join("out");
    archive.extract(&out)?;
    assert!(out.join("Project/nested/empty").is_dir());
    assert_eq!(
        fs::read_to_string(out.join("Project/nested/0.txt"))?,
        "other"
    );
    assert_eq!(fs::read_to_string(out.join("Project/0.txt"))?, "0");
    let path = item.path.clone();
    drop(archive);
    drop(item);
    assert!(!path.exists());
    Ok(())
}

#[test]
#[ignore = "packages the current workspace and transfers it over loopback"]
fn project_transfer() -> io::Result<()> {
    use serde_json::{json, Value};
    use zest_direct::session::Session;
    fn next(s: &Session, kind: &str) -> Value {
        loop {
            let v = s
                .events
                .recv_timeout(std::time::Duration::from_secs(30))
                .expect("session timed out");
            if v["event"] == kind {
                return v;
            }
            assert!(
                matches!(v["event"].as_str(), Some("progress" | "status")),
                "Expected {kind}: {v}"
            );
        }
    }
    let tmp = tempfile::tempdir()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("workspace");
    // Opt in explicitly. This fixture needs space for the source and two ZIPs.
    let large = std::env::var("ZEST_TEST_ZIP64").as_deref() == Ok("1");
    let folder = tmp.path().join("Zip64");
    let root = if large {
        fs::create_dir(&folder)?;
        let mut file = fs::File::create(folder.join("large.bin"))?;
        file.write_all(b"start")?;
        file.seek(io::SeekFrom::Start(1u64 << 32))?;
        file.write_all(b"end")?;
        folder.as_path()
    } else {
        root
    };
    let item = stage(root, true, &Progress::default())?;
    let a = Session::start("Sender".into(), tmp.path().into(), false)?;
    let b = Session::start("Receiver".into(), tmp.path().into(), false)?;
    let pin = next(&a, "ready")["pin"].clone();
    next(&b, "ready");
    b.commands
        .send(json!({"op":"join","address":format!("127.0.0.1:{}",a.port),"key":pin}))
        .expect("join");
    let pair = next(&a, "pair");
    a.commands
        .send(json!({"op":"answer","id":pair["id"],"yes":true}))
        .expect("pair");
    next(&a, "connected");
    next(&b, "connected");
    a.commands
        .send(json!({"op":"send","files":[{"name":item.name,"path":item.path,"size":item.bytes}]}))
        .expect("send");
    let v = next(&b, "offer");
    b.commands
        .send(json!({"op":"answer","id":v["id"],"yes":true}))
        .expect("approve");
    let saved = next(&b, "saved");
    next(&a, "sent");
    let received = Path::new(saved["paths"][0].as_str().expect("path"));
    let mut original = fs::File::open(&item.path)?;
    let mut copy = fs::File::open(received)?;
    assert_eq!(copy.metadata()?.len(), item.bytes);
    let mut first = vec![0; BLOCK];
    let mut second = vec![0; BLOCK];
    loop {
        let n = original.read(&mut first)?;
        if n == 0 {
            break;
        }
        copy.read_exact(&mut second[..n])?;
        assert!(first[..n] == second[..n]);
    }
    let mut archive = zip::ZipArchive::new(fs::File::open(received)?)?;
    if large {
        let mut entry = archive.by_name("Zip64/large.bin")?;
        assert_eq!(entry.size(), (1u64 << 32) + 3);
        entry.read_exact(&mut first[..5])?;
        assert_eq!(&first[..5], b"start");
        let skipped = io::copy(&mut (&mut entry).take((1u64 << 32) - 5), &mut io::sink())?;
        assert_eq!(skipped, (1u64 << 32) - 5);
        let mut tail = Vec::new();
        entry.read_to_end(&mut tail)?;
        assert_eq!(tail, b"end");
        println!("Verified {} ZIP64 bytes", item.bytes);
        return Ok(());
    }
    let project = entry(root)?;
    assert!(archive.by_name(&format!("{project}/Cargo.toml")).is_ok());
    assert!(!archive
        .file_names()
        .collect::<zip::result::ZipResult<Vec<_>>>()?
        .iter()
        .any(|s| s.contains("/target/")
            || s.contains("/.zestdeck/")
            || s.ends_with(".keystore")
            || s.contains("/zd-test-")));
    println!("Verified {} bytes, {} entries", item.bytes, archive.len());
    Ok(())
}

#[test]
fn mixed_sizes_roundtrip() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("Mixed");
    fs::create_dir(&root)?;
    let sizes = [0, BLOCK - 3, BLOCK, BLOCK + 1, 10 * BLOCK + 111, 47];
    for (i, len) in sizes.iter().enumerate() {
        let mut data = vec![i as u8; *len];
        for (j, chunk) in data.chunks_mut(BLOCK).enumerate() {
            chunk[0] = j as u8;
        }
        fs::write(root.join(format!("{i}.dat")), data)?;
    }
    let state = Progress::default();
    let item = stage(&root, false, &state)?;
    assert_eq!(state.count.load(Relaxed), sizes.len());
    assert_eq!(
        state.bytes.load(Relaxed),
        sizes.iter().sum::<usize>() as u64
    );
    let mut archive = zip::ZipArchive::new(fs::File::open(item.path)?)?;
    for i in 0..sizes.len() {
        let mut data = Vec::new();
        archive
            .by_name(&format!("Mixed/{i}.dat"))?
            .read_to_end(&mut data)?;
        assert_eq!(data, fs::read(root.join(format!("{i}.dat")))?);
    }
    Ok(())
}

#[test]
fn cancel_folder_workers() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    for i in 0..300 {
        fs::write(tmp.path().join(i.to_string()), [1u8; 1024])?;
    }
    let state = Progress::default();
    let out = tempfile::tempfile()?;
    std::thread::scope(|scope| {
        let worker =
            scope.spawn(|| pack(tmp.path().to_owned(), "Folder".into(), false, &state, &out));
        while state.count.load(Relaxed) == 0 && !worker.is_finished() {
            std::thread::yield_now();
        }
        state.stop.store(true, Relaxed);
        let result = worker.join().unwrap();
        assert!(result.is_err() || state.count.load(Relaxed) == 300);
    });
    Ok(())
}
