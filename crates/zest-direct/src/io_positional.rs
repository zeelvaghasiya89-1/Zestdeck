use super::*;
use fs::File;
#[cfg(unix)]
use std::os::unix::fs::FileExt;
#[cfg(windows)]
use std::os::windows::fs::FileExt;
pub fn read(file: &File, mut at: u64, mut data: &mut [u8]) -> io::Result<()> {
    while !data.is_empty() {
        #[cfg(windows)]
        let n = file.seek_read(data, at);
        #[cfg(unix)]
        let n = file.read_at(data, at);
        let n = match n {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            n => n?,
        };
        if n == 0 {
            return Err(invalid("Source file ended early"));
        }
        at += n as u64;
        data = &mut data[n..];
    }
    Ok(())
}
pub fn write(file: &File, mut at: u64, mut data: &[u8]) -> io::Result<()> {
    while !data.is_empty() {
        #[cfg(windows)]
        let n = file.seek_write(data, at);
        #[cfg(unix)]
        let n = file.write_at(data, at);
        let n = match n {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            n => n?,
        };
        if n == 0 {
            return Err(invalid("Short write"));
        }
        at += n as u64;
        data = &data[n..];
    }
    Ok(())
}
pub fn allocate(file: &File, n: u64) -> io::Result<()> {
    if n > i64::MAX as u64 {
        return Err(invalid("File too large"));
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if n > 0 {
        use std::os::fd::AsRawFd;
        // SAFETY: borrowed valid descriptor, bounded length and no borrowed memory.
        if unsafe { libc::fallocate(file.as_raw_fd(), 0, 0, n as libc::off_t) } != 0 {
            let e = io::Error::last_os_error();
            if !matches!(
                e.raw_os_error(),
                Some(libc::EOPNOTSUPP | libc::ENOSYS | libc::EINVAL)
            ) {
                return Err(e);
            }
        }
    }
    file.set_len(n)
}
#[cfg(target_os = "android")]
pub unsafe fn detached(fd: i32) -> File {
    use std::os::fd::FromRawFd;
    // SAFETY: caller transfers unique ownership from ParcelFileDescriptor.detachFd.
    unsafe { File::from_raw_fd(fd) }
}
#[test]
fn out_of_order() -> io::Result<()> {
    let p = std::env::temp_dir().join(format!("zdf2-{}", std::process::id()));
    let f = OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(&p)?;
    allocate(&f, 6)?;
    write(&f, 3, b"def")?;
    write(&f, 0, b"abc")?;
    let mut data = [0; 6];
    read(&f, 0, &mut data)?;
    assert_eq!(&data, b"abcdef");
    drop(f);
    fs::remove_file(p)
}
