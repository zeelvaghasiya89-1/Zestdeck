//! Encrypted direct file transfers.
#![deny(unsafe_code)]
mod frame;
#[allow(unsafe_code)]
mod io_positional;
mod parallel;
pub mod session;
mod socket_tune;
mod stage;
mod tuning;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

/// One leaf file in an offer.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Item {
    pub name: String,
    pub size: u64,
}

/// The sender label is unverified. Display the actual address as well.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Offer {
    pub sender: String,
    pub files: Vec<Item>,
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

impl Offer {
    /// Validate before showing the prompt or creating any files.
    ///
    /// ~~~
    /// use zest_direct::Offer;
    /// assert!(Offer { sender: "PC".into(), files: vec![] }.total().is_err());
    /// ~~~
    pub fn total(&self) -> io::Result<u64> {
        if self.files.is_empty()
            || self.files.len() > 512
            || self.sender.len() > 128
            || self.sender.chars().any(char::is_control)
        {
            return Err(invalid("Invalid file selection"));
        }
        self.files.iter().try_fold(0_u64, |sum, f| {
            let n = &f.name;
            let stem = n
                .split('.')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_uppercase();
            if n.is_empty()
                || n.len() > 220
                || n.ends_with([' ', '.'])
                || n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
                || n.chars()
                    .any(|c| c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c))
                || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.len() == 4
                    && stem.as_bytes()[3].is_ascii_digit()
            {
                return Err(invalid("Rename unsupported file before sending"));
            }
            sum.checked_add(f.size)
                .ok_or_else(|| invalid("Selection too large"))
        })
    }
}

/// Copy exactly the advertised bytes, keeping peak buffer size independent of file size.
pub fn stream(
    input: &mut (impl Read + Send),
    output: &mut impl Write,
    size: u64,
) -> io::Result<[u8; 32]> {
    copy(input, output, size, &mut vec![0; 256 * 1024], &mut |_| {})
}

fn copy(
    input: &mut (impl Read + Send),
    output: &mut impl Write,
    size: u64,
    buf: &mut [u8],
    progress: &mut impl FnMut(u64),
) -> io::Result<[u8; 32]> {
    copy_hash(
        input,
        output,
        size,
        buf,
        progress,
        &mut blake3::Hasher::new(),
    )
}
fn copy_hash(
    input: &mut (impl Read + Send),
    output: &mut impl Write,
    mut size: u64,
    buf: &mut [u8],
    progress: &mut impl FnMut(u64),
    hash: &mut blake3::Hasher,
) -> io::Result<[u8; 32]> {
    if size >= 4 * 1024 * 1024 {
        // Two alternating blocks overlap source I/O with integrity checking
        // and destination I/O. Both channels are bounded, including on errors.
        return std::thread::scope(|scope| -> io::Result<[u8; 32]> {
            let (free, empty) = std::sync::mpsc::sync_channel(2);
            let (full, ready) = std::sync::mpsc::sync_channel(2);
            for _ in 0..2 {
                free.send(vec![0u8; 512 * 1024]).unwrap();
            }
            let producer = scope.spawn(move || -> io::Result<()> {
                let mut left = size;
                while left > 0 {
                    let Ok(mut block) = empty.recv() else { break };
                    let len = block.len().min(left as usize);
                    input.read_exact(&mut block[..len])?;
                    left -= len as u64;
                    if full.send((block, len)).is_err() {
                        break;
                    }
                }
                Ok(())
            });

            for (block, len) in ready.iter() {
                hash.update(&block[..len]);
                output.write_all(&block[..len])?;
                progress(len as u64);
                let _ = free.send(block);
            }
            producer
                .join()
                .map_err(|_| invalid("Source reader stopped"))??;
            Ok(*hash.finalize().as_bytes())
        });
    }

    while size > 0 {
        let n = buf.len().min(usize::try_from(size).unwrap_or(usize::MAX));
        input.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        output.write_all(&buf[..n])?;
        size -= n as u64;
        progress(n as u64);
    }
    Ok(*hash.finalize().as_bytes())
}

#[cfg(target_os = "android")]
#[allow(unsafe_code)]
mod jni_bridge;
