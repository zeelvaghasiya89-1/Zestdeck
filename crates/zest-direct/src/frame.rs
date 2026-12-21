use super::*;
#[cfg(target_os = "android")]
use aes_gcm::{aead::AeadInPlace, Aes128Gcm, KeyInit, Nonce, Tag};
pub const CHUNK: usize = 2 * 1024 * 1024;
pub const PACKED_BATCH: u32 = 4;
const AEAD: u32 = 2;
const LZ4: u32 = 1;
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zdf2Header {
    pub file_id: u32,
    pub chunk_index: u32,
    pub flags: u32,
    pub file_offset: u64,
    pub uncompressed_len: u32,
    pub payload_len: u32,
    pub aead_tag: [u8; 16],
    pub blake3_128: [u8; 16],
}
impl Zdf2Header {
    pub fn encode(&self) -> [u8; 64] {
        let mut b = [0; 64];
        b[..4].copy_from_slice(b"ZDF2");
        for (i, v) in [
            (4, self.file_id),
            (8, self.chunk_index),
            (12, self.flags),
            (24, self.uncompressed_len),
            (28, self.payload_len),
        ] {
            b[i..i + 4].copy_from_slice(&v.to_le_bytes());
        }
        b[16..24].copy_from_slice(&self.file_offset.to_le_bytes());
        b[32..48].copy_from_slice(&self.aead_tag);
        b[48..].copy_from_slice(&self.blake3_128);
        b
    }
    pub fn decode(b: &[u8; 64]) -> io::Result<Self> {
        let n = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        if &b[..4] != b"ZDF2" || n(12) & !5 != AEAD || n(24) > (2 * CHUNK) as u32 || n(28) > n(24) {
            return Err(invalid("Invalid ZDF2 header"));
        }
        Ok(Self {
            file_id: n(4),
            chunk_index: n(8),
            flags: n(12),
            file_offset: u64::from_le_bytes(b[16..24].try_into().unwrap()),
            uncompressed_len: n(24),
            payload_len: n(28),
            aead_tag: b[32..48].try_into().unwrap(),
            blake3_128: b[48..].try_into().unwrap(),
        })
    }
    fn nonce(&self, dir: u8) -> [u8; 12] {
        let mut n = [0; 12];
        n[0] = dir;
        n[4..].copy_from_slice(&self.encode()[4..12]);
        n
    }
}
pub fn digest(b: &[u8]) -> [u8; 16] {
    blake3::hash(b).as_bytes()[..16].try_into().unwrap()
}
pub fn probe(name: &str) -> bool {
    !matches!(
        name.rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "mp4"
            | "mkv"
            | "mov"
            | "webm"
            | "jpg"
            | "jpeg"
            | "png"
            | "heic"
            | "webp"
            | "zip"
            | "rar"
            | "7z"
            | "gz"
            | "zst"
            | "apk"
            | "pdf"
            | "mp3"
            | "aac"
            | "flac"
    )
}
#[cfg(not(target_os = "android"))]
use ring::aead::{Aad, LessSafeKey, Nonce, Tag, UnboundKey, AES_128_GCM};
pub struct Cipher(
    #[cfg(target_os = "android")] Aes128Gcm,
    #[cfg(not(target_os = "android"))] LessSafeKey,
    pub u8,
);
#[derive(Default)]
pub struct Worker {
    pub scratch: Vec<u8>,
    pub stats: tuning::Stats,
    pub limit: usize,
}
use std::time::Instant;
impl Cipher {
    pub fn new(key: &[u8; 32], dir: u8) -> Self {
        #[cfg(target_os = "android")]
        let aes = Aes128Gcm::new_from_slice(&key[..16]).unwrap();
        #[cfg(not(target_os = "android"))]
        let aes = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &key[..16]).unwrap());
        Self(aes, dir)
    }
    fn seal(&self, h: &mut Zdf2Header, b: &mut [u8]) -> io::Result<()> {
        #[cfg(target_os = "android")]
        let tag = self
            .0
            .encrypt_in_place_detached(Nonce::from_slice(&h.nonce(self.1)), &h.encode(), b)
            .map_err(|_| invalid("Encryption failed"))?;
        #[cfg(not(target_os = "android"))]
        let tag = self
            .0
            .seal_in_place_separate_tag(
                Nonce::assume_unique_for_key(h.nonce(self.1)),
                Aad::from(h.encode()),
                b,
            )
            .map_err(|_| invalid("Encryption failed"))?;
        h.aead_tag.copy_from_slice(tag.as_ref());
        Ok(())
    }
    pub fn send(
        &self,
        mut w: impl Write,
        mut h: Zdf2Header,
        b: &mut [u8],
        check: bool,
        worker: &mut Worker,
    ) -> io::Result<()> {
        let st = &mut worker.stats;
        let now = Instant::now();
        h.blake3_128 = digest(b);
        st.hash += now.elapsed().as_nanos() as u64;
        h.flags |= AEAD;
        let mut payload = b;
        if check && !payload.is_empty() {
            let now = Instant::now();
            let scratch = &mut worker.scratch;
            let mut compress = |src: &[u8]| {
                let needed = lz4_flex::block::get_maximum_output_size(src.len());
                if scratch.len() < needed {
                    scratch.resize(needed, 0)
                }
                lz4_flex::block::compress_into(src, scratch)
                    .map_err(|_| invalid("Compression failed"))
            };
            let sample = &payload[..payload.len().min(65536)];
            let mut n = compress(sample)?;
            if n * 5 <= sample.len() * 4 {
                if sample.len() != payload.len() {
                    n = compress(payload)?
                }
                if n * 5 <= payload.len() * 4 {
                    payload = &mut scratch[..n];
                    h.flags |= LZ4;
                    st.compressed = true;
                }
            }
            st.codec += now.elapsed().as_nanos() as u64;
        }
        h.payload_len = payload.len() as u32;
        let now = Instant::now();
        self.seal(&mut h, payload)?;
        st.aes += now.elapsed().as_nanos() as u64;
        let now = Instant::now();
        w.write_all(&h.encode())?;
        w.write_all(payload)?;
        st.net += now.elapsed().as_nanos() as u64;
        Ok(())
    }
    pub fn recv(
        &self,
        mut r: impl Read,
        b: &mut Vec<u8>,
        worker: &mut Worker,
    ) -> io::Result<Zdf2Header> {
        let st = &mut worker.stats;
        let now = Instant::now();
        let mut head = [0; 64];
        r.read_exact(&mut head)?;
        let mut h = Zdf2Header::decode(&head)?;
        if h.uncompressed_len as usize > worker.limit {
            return Err(invalid("Exceeded negotiated chunk size"));
        }
        let payload = if h.flags & LZ4 != 0 {
            &mut worker.scratch
        } else {
            &mut *b
        };
        payload.resize(h.payload_len as usize, 0);
        r.read_exact(payload)?;
        st.net += now.elapsed().as_nanos() as u64;
        let now = Instant::now();
        let tag = std::mem::take(&mut h.aead_tag);
        #[cfg(target_os = "android")]
        self.0
            .decrypt_in_place_detached(
                Nonce::from_slice(&h.nonce(self.1)),
                &h.encode(),
                payload,
                Tag::from_slice(&tag),
            )
            .map_err(|_| invalid("Authentication failed"))?;
        #[cfg(not(target_os = "android"))]
        self.0
            .open_in_place_separate_tag(
                Nonce::assume_unique_for_key(h.nonce(self.1)),
                Aad::from(h.encode()),
                Tag::from(tag),
                payload,
                0..,
            )
            .map_err(|_| invalid("Authentication failed"))?;
        st.aes += now.elapsed().as_nanos() as u64;
        if h.flags & LZ4 != 0 {
            let now = Instant::now();
            b.resize(h.uncompressed_len as usize, 0);
            if lz4_flex::block::decompress_into(&worker.scratch, b)
                .map_err(|_| invalid("Bad compression"))?
                != b.len()
            {
                return Err(invalid("Bad compression length"));
            }
            st.codec += now.elapsed().as_nanos() as u64;
            st.compressed = true;
        }
        let now = Instant::now();
        if b.len() != h.uncompressed_len as usize || digest(b) != h.blake3_128 {
            return Err(invalid("Chunk hash mismatch"));
        }
        st.hash += now.elapsed().as_nanos() as u64;
        Ok(h)
    }
}
#[test]
fn header_and_tamper() {
    let mut h = Zdf2Header {
        file_id: 9,
        chunk_index: 7,
        file_offset: 1 << 34,
        flags: 2,
        uncompressed_len: 3,
        payload_len: 3,
        ..Default::default()
    };
    assert_eq!(Zdf2Header::decode(&h.encode()).unwrap(), h);
    let cipher = Cipher::new(&[1; 32], 1);
    let mut b = b"abc".to_vec();
    cipher.seal(&mut h, &mut b).unwrap();
    let mut w = h.encode().to_vec();
    w.extend(b);
    assert_eq!(
        cipher
            .recv(
                &w[..],
                &mut vec![],
                &mut Worker {
                    limit: CHUNK,
                    ..Default::default()
                }
            )
            .unwrap_err()
            .to_string(),
        "Chunk hash mismatch"
    );
    w[64] ^= 1;
    assert_eq!(
        cipher
            .recv(
                &w[..],
                &mut vec![],
                &mut Worker {
                    limit: CHUNK,
                    ..Default::default()
                }
            )
            .unwrap_err()
            .to_string(),
        "Authentication failed"
    );
    assert!(!probe("a.MP4"));
}

#[cfg(not(target_os = "android"))]
#[test]
fn android_and_desktop_compatible() {
    use aes_gcm::{aead::AeadInPlace, Aes128Gcm, KeyInit};
    let key = [9; 32];
    let cipher = Cipher::new(&key, 1);
    let android = Aes128Gcm::new_from_slice(&key[..16]).unwrap();
    let mut data = vec![42; 1024 * 1024];
    let mut h = Zdf2Header {
        file_id: 11,
        chunk_index: 4,
        flags: AEAD,
        uncompressed_len: data.len() as u32,
        payload_len: data.len() as u32,
        blake3_128: digest(&data),
        ..Default::default()
    };
    let aad = h.encode();
    let nonce = h.nonce(1);
    let mut other = data.clone();
    let tag = android
        .encrypt_in_place_detached(aes_gcm::Nonce::from_slice(&nonce), &aad, &mut other)
        .unwrap();
    cipher.seal(&mut h, &mut data).unwrap();
    assert!(data == other);
    assert_eq!(h.aead_tag, <[u8; 16]>::from(tag));
}
#[test]
fn compressed_reuse_and_limit() {
    let cipher = Cipher::new(&[2; 32], 0);
    let mut tx = Worker {
        limit: 2 * CHUNK,
        ..Default::default()
    };
    let mut rx = Worker {
        limit: 2 * CHUNK,
        ..Default::default()
    };
    let mut buf = vec![];
    for (i, n) in [2 * CHUNK, 256 << 10, 2 * CHUNK].into_iter().enumerate() {
        let mut input = vec![7; n];
        let mut wire = vec![];
        cipher
            .send(
                &mut wire,
                Zdf2Header {
                    file_id: 3,
                    chunk_index: i as u32,
                    uncompressed_len: n as u32,
                    ..Default::default()
                },
                &mut input,
                true,
                &mut tx,
            )
            .unwrap();
        assert!(wire.len() < n);
        let mut small = Worker {
            limit: n - 1,
            ..Default::default()
        };
        assert!(cipher.recv(wire.as_slice(), &mut buf, &mut small).is_err());
        cipher.recv(wire.as_slice(), &mut buf, &mut rx).unwrap();
        assert_eq!(buf.len(), n);
        assert!(buf.iter().all(|v| *v == 7));
    }
}
