//! Identity, TLS 1.3 TOFU verification, SAS codes, BLAKE3 verified streaming, and SPAKE2 pairing.

pub mod error;
#[cfg(feature = "identity")]
pub mod identity;
#[cfg(feature = "identity")]
pub mod sas;
pub mod spake2_pairing;
#[cfg(feature = "identity")]
pub mod tls;
#[cfg(feature = "identity")]
pub mod verified_stream;

pub use error::CryptoError;
#[cfg(feature = "identity")]
pub use identity::{derive_default_alias, NodeIdentity};
#[cfg(feature = "identity")]
pub use sas::{compute_sas, SasCode};
pub use spake2_pairing::{generate_pairing_code, Spake2Pairing};
#[cfg(feature = "identity")]
pub use tls::{build_client_config, build_server_config};
#[cfg(feature = "identity")]
pub use verified_stream::{hash_bytes, hash_file_stream, verify_chunk_digest, ChunkGroupDigest};
