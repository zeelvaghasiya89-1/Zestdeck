use sha2::{Digest, Sha256};
use zest_protocol::NodeId;

const SAS_WORDS: &[&str] = &[
    "anchor", "arrow", "bamboo", "beacon", "berry", "breeze", "bridge", "canyon", "cedar",
    "citrus", "cloud", "clover", "cobalt", "comet", "compass", "coral", "copper", "crane", "delta",
    "dune", "ember", "falcon", "fern", "fjord", "flame", "flint", "forest", "frost", "garden",
    "glider", "grove", "harbor", "haven", "horizon", "island", "ivory", "jade", "juniper",
    "lantern", "laurel", "lemon", "lotus", "maple", "meadow", "meteor", "mint", "nectar", "nebula",
    "oak", "oasis", "orbit", "orchid", "otter", "pebble", "phoenix", "pine", "planet", "quartz",
    "radar", "river", "robin", "saffron", "sage", "spark",
];

/// Out-of-band Short Authentication String for MITM verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SasCode {
    /// 6-digit numeric verification pin (zero-padded).
    pub digits: String,
    /// 4-word human-readable mnemonic.
    pub words: [String; 4],
}

impl SasCode {
    #[must_use]
    pub fn mnemonic(&self) -> String {
        self.words.join("-")
    }
}

/// Compute a symmetric SAS from two node IDs and a shared context/exporter secret.
#[must_use]
pub fn compute_sas(a: &NodeId, b: &NodeId, context_secret: &[u8]) -> SasCode {
    let (first, second) = if a <= b { (a, b) } else { (b, a) };

    let mut hasher = Sha256::new();
    hasher.update(b"zestdeck-sas-v1");
    hasher.update(first.as_bytes());
    hasher.update(second.as_bytes());
    hasher.update(context_secret);
    let digest = hasher.finalize();

    let num = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    let digits = format!("{num:06}");

    let words = [
        SAS_WORDS[usize::from(digest[4]) % SAS_WORDS.len()].to_string(),
        SAS_WORDS[usize::from(digest[5]) % SAS_WORDS.len()].to_string(),
        SAS_WORDS[usize::from(digest[6]) % SAS_WORDS.len()].to_string(),
        SAS_WORDS[usize::from(digest[7]) % SAS_WORDS.len()].to_string(),
    ];

    SasCode { digits, words }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sas_is_symmetric() {
        let a = NodeId([1u8; 32]);
        let b = NodeId([2u8; 32]);
        let secret = b"shared-tls-exporter";
        assert_eq!(compute_sas(&a, &b, secret), compute_sas(&b, &a, secret));
        assert_eq!(compute_sas(&a, &b, secret).digits.len(), 6);
    }
}
