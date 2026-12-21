use thiserror::Error;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("certificate generation error: {0}")]
    CertGen(String),

    #[cfg(feature = "identity")]
    #[error("tls configuration error: {0}")]
    Tls(#[from] rustls::Error),

    #[error("invalid key material: {0}")]
    InvalidKey(String),

    #[error("spake2 handshake failed: {0}")]
    Spake2(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
