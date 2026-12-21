use crate::error::ProtocolError;
use crate::types::FileId;
use bytes::{Buf, BufMut, Bytes, BytesMut};

/// Fixed binary header size for route-independent chunk frames.
pub const FRAME_HEADER_LEN: usize = 32;

/// Frame magic bytes: ASCII `"ZD"`.
pub const FRAME_MAGIC: [u8; 2] = *b"ZD";

/// Current binary chunk frame version.
pub const FRAME_VERSION: u8 = 0x01;

/// Flag indicating payload bytes are compressed with LZ4.
pub const FRAME_FLAG_COMPRESSED_LZ4: u8 = 0x01;

/// Flag indicating this frame is the final chunk of the file.
pub const FRAME_FLAG_LAST_CHUNK: u8 = 0x02;

/// Fixed 32-byte route-independent chunk frame header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkFrameHeader {
    pub flags: u8,
    pub version: u8,
    pub file_id: FileId,
    pub block_index: u32,
    pub offset: u64,
    pub payload_len: u32,
    pub bao_slice_len: u32,
}

impl ChunkFrameHeader {
    #[must_use]
    pub const fn is_compressed(&self) -> bool {
        (self.flags & FRAME_FLAG_COMPRESSED_LZ4) != 0
    }

    #[must_use]
    pub const fn is_last(&self) -> bool {
        (self.flags & FRAME_FLAG_LAST_CHUNK) != 0
    }

    /// Encode header into exactly 32 bytes (big-endian).
    #[must_use]
    pub fn encode(&self) -> [u8; FRAME_HEADER_LEN] {
        let mut buf = [0u8; FRAME_HEADER_LEN];
        let mut slice = &mut buf[..];
        slice.put_slice(&FRAME_MAGIC);
        slice.put_u8(self.flags);
        slice.put_u8(self.version);
        slice.put_u32(self.file_id.0);
        slice.put_u32(self.block_index);
        slice.put_u64(self.offset);
        slice.put_u32(self.payload_len);
        slice.put_u32(self.bao_slice_len);
        slice.put_u32(0); // reserved
        buf
    }

    /// Decode header from a 32-byte slice.
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() < FRAME_HEADER_LEN {
            return Err(ProtocolError::TruncatedFrame {
                expected: FRAME_HEADER_LEN,
                actual: bytes.len(),
            });
        }
        let mut slice = &bytes[..FRAME_HEADER_LEN];
        let magic = [slice.get_u8(), slice.get_u8()];
        if magic != FRAME_MAGIC {
            return Err(ProtocolError::InvalidMagic(magic));
        }
        let flags = slice.get_u8();
        let version = slice.get_u8();
        if version != FRAME_VERSION {
            return Err(ProtocolError::UnsupportedVersion(version));
        }
        let file_id = FileId(slice.get_u32());
        let block_index = slice.get_u32();
        let offset = slice.get_u64();
        let payload_len = slice.get_u32();
        let bao_slice_len = slice.get_u32();
        let _reserved = slice.get_u32();

        Ok(Self {
            flags,
            version,
            file_id,
            block_index,
            offset,
            payload_len,
            bao_slice_len,
        })
    }
}

/// Complete route-independent chunk frame with verification slice and payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkFrame {
    pub header: ChunkFrameHeader,
    pub bao_slice: Bytes,
    pub payload: Bytes,
}

impl ChunkFrame {
    #[must_use]
    pub fn new(
        file_id: FileId,
        block_index: u32,
        offset: u64,
        flags: u8,
        bao_slice: Bytes,
        payload: Bytes,
    ) -> Self {
        let header = ChunkFrameHeader {
            flags,
            version: FRAME_VERSION,
            file_id,
            block_index,
            offset,
            payload_len: payload.len() as u32,
            bao_slice_len: bao_slice.len() as u32,
        };
        Self {
            header,
            bao_slice,
            payload,
        }
    }

    #[must_use]
    pub fn encode(&self) -> Bytes {
        let total = FRAME_HEADER_LEN + self.bao_slice.len() + self.payload.len();
        let mut buf = BytesMut::with_capacity(total);
        buf.put_slice(&self.header.encode());
        buf.put_slice(&self.bao_slice);
        buf.put_slice(&self.payload);
        buf.freeze()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let header = ChunkFrameHeader::decode(bytes)?;
        let expected = FRAME_HEADER_LEN + header.bao_slice_len as usize + header.payload_len as usize;
        if bytes.len() < expected {
            return Err(ProtocolError::TruncatedFrame {
                expected,
                actual: bytes.len(),
            });
        }
        let bao_start = FRAME_HEADER_LEN;
        let bao_end = bao_start + header.bao_slice_len as usize;
        let payload_end = bao_end + header.payload_len as usize;

        Ok(Self {
            header,
            bao_slice: Bytes::copy_from_slice(&bytes[bao_start..bao_end]),
            payload: Bytes::copy_from_slice(&bytes[bao_end..payload_end]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_frame_roundtrip() {
        let frame = ChunkFrame::new(
            FileId(7),
            3,
            393_216,
            FRAME_FLAG_COMPRESSED_LZ4 | FRAME_FLAG_LAST_CHUNK,
            Bytes::from_static(b"proof-bytes"),
            Bytes::from_static(b"hello zestdeck"),
        );
        let encoded = frame.encode();
        assert_eq!(encoded.len(), FRAME_HEADER_LEN + 11 + 14);
        let decoded = ChunkFrame::decode(&encoded).expect("valid frame");
        assert_eq!(decoded, frame);
        assert!(decoded.header.is_compressed());
        assert!(decoded.header.is_last());
    }

    #[test]
    fn invalid_magic_rejected() {
        let mut bytes = [0u8; FRAME_HEADER_LEN];
        bytes[0] = b'X';
        bytes[1] = b'Y';
        assert!(matches!(
            ChunkFrameHeader::decode(&bytes),
            Err(ProtocolError::InvalidMagic([b'X', b'Y']))
        ));
    }
}
