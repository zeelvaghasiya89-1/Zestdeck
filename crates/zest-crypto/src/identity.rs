use crate::error::CryptoError;
use ed25519_dalek::{SigningKey, VerifyingKey};
use rand::{rngs::OsRng, RngCore};
use rcgen::{CertificateParams, KeyPair, PKCS_ED25519};
use zest_protocol::{NodeId, OsType};

const ADJECTIVES: &[&str] = &[
    "Amber", "Brisk", "Calm", "Crisp", "Ember", "Frost", "Golden", "Ivory", "Jade", "Keen",
    "Lunar", "Misty", "Nova", "Opal", "Rapid", "Solar", "Swift", "Teal", "Vivid", "Zesty",
];

const NOUNS: &[&str] = &[
    "Badger", "Cedar", "Comet", "Crane", "Eagle", "Falcon", "Finch", "Fox", "Heron", "Lynx",
    "Otter", "Owl", "Panda", "Puma", "Raven", "Robin", "Shark", "Spark", "Tiger", "Wolf",
];

/// Persistent Ed25519 node identity and its self-signed X.509 certificate.
pub struct NodeIdentity {
    signing_key: SigningKey,
    pub node_id: NodeId,
    pub alias: String,
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
}

impl NodeIdentity {
    /// Generate a fresh Ed25519 identity and matching self-signed certificate.
    pub fn generate(os_type: OsType) -> Result<Self, CryptoError> {
        let mut seed = [0u8; 32];
        OsRng.fill_bytes(&mut seed);
        Self::from_secret_bytes(seed, os_type)
    }

    /// Reconstruct an identity from its 32-byte Ed25519 seed.
    pub fn from_secret_bytes(secret: [u8; 32], os_type: OsType) -> Result<Self, CryptoError> {
        let signing_key = SigningKey::from_bytes(&secret);
        let verifying_key: VerifyingKey = signing_key.verifying_key();
        let node_id = NodeId(verifying_key.to_bytes());
        let alias = derive_default_alias(&node_id, os_type);

        // Build self-signed X.509 certificate with Ed25519 key material.
        let key_pair = KeyPair::generate_for(&PKCS_ED25519)
            .map_err(|e| CryptoError::CertGen(e.to_string()))?;
        let mut params =
            CertificateParams::new(vec![format!("{}.zestdeck.local", node_id.short_id())])
                .map_err(|e| CryptoError::CertGen(e.to_string()))?;
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, node_id.to_hex());

        let cert = params
            .self_signed(&key_pair)
            .map_err(|e| CryptoError::CertGen(e.to_string()))?;

        let cert_der = cert.der().to_vec();
        let key_der = key_pair.serialize_der();

        Ok(Self {
            signing_key,
            node_id,
            alias,
            cert_der,
            key_der,
        })
    }

    #[must_use]
    pub fn secret_bytes(&self) -> [u8; 32] {
        self.signing_key.to_bytes()
    }
}

/// Derive a deterministic, human-friendly default alias from a `NodeId` and OS.
#[must_use]
pub fn derive_default_alias(node_id: &NodeId, os_type: OsType) -> String {
    let bytes = node_id.as_bytes();
    let adj = ADJECTIVES[usize::from(bytes[0]) % ADJECTIVES.len()];
    let noun = NOUNS[usize::from(bytes[1]) % NOUNS.len()];
    let suffix = match os_type {
        OsType::Windows => "Win",
        OsType::Macos => "Mac",
        OsType::Linux => "Linux",
        OsType::Android => "Android",
        OsType::Ios => "iOS",
        OsType::Web => "Web",
        OsType::Unknown => "Node",
    };
    format!("{adj}-{noun}-{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_generation_and_alias_determinism() {
        let id = NodeIdentity::generate(OsType::Windows).expect("identity generated");
        let again = derive_default_alias(&id.node_id, OsType::Windows);
        assert_eq!(id.alias, again);
        assert!(id.alias.ends_with("-Win"));
        assert!(!id.cert_der.is_empty());
        assert!(!id.key_der.is_empty());
    }
}
