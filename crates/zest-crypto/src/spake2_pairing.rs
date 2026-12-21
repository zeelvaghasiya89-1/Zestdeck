use crate::error::CryptoError;
use rand::Rng;
use spake2::{Ed25519Group, Identity, Password, Spake2};

const PAIRING_WORDS: &[&str] = &[
    "apple", "atlas", "badge", "bison", "bloom", "brave", "brick", "brook", "cabin", "camel",
    "cargo", "chalk", "cider", "cliff", "clock", "coral", "crisp", "crown", "daisy", "drift",
    "eagle", "ember", "fable", "flame", "flint", "frost", "glide", "grape", "grove", "haven",
    "honey", "ivory", "jewel", "karma", "kayak", "lemon", "linen", "lotus", "mango", "maple",
    "melon", "mocha", "noble", "oasis", "olive", "onion", "orbit", "otter", "panda", "peach",
    "pearl", "petal", "pilot", "plum", "prism", "quilt", "raven", "ridge", "river", "robin",
    "sable", "scout", "shine", "tiger",
];

/// Generate a human-readable 3-word SPAKE2 pairing code (e.g., `4-tiger-compass`).
#[must_use]
pub fn generate_pairing_code() -> String {
    let mut rng = rand::thread_rng();
    let num: u8 = rng.gen_range(1..=99);
    let w1 = PAIRING_WORDS[rng.gen_range(0..PAIRING_WORDS.len())];
    let w2 = PAIRING_WORDS[rng.gen_range(0..PAIRING_WORDS.len())];
    format!("{num}-{w1}-{w2}")
}

/// Wrapper around SPAKE2 symmetric key agreement over a short verbal code.
pub struct Spake2Pairing {
    state: Spake2<Ed25519Group>,
    pub outbound_msg: Vec<u8>,
}

impl Spake2Pairing {
    /// Start a symmetric SPAKE2 pairing exchange using the given verbal code.
    #[must_use]
    pub fn start(code: &str) -> Self {
        let (state, outbound_msg) = Spake2::<Ed25519Group>::start_symmetric(
            &Password::new(code.as_bytes()),
            &Identity::new(b"zestdeck-spake2-v1"),
        );
        Self {
            state,
            outbound_msg,
        }
    }

    /// Finish the exchange with the peer's SPAKE2 message and return the 32-byte shared key.
    pub fn finish(self, peer_msg: &[u8]) -> Result<[u8; 32], CryptoError> {
        let raw = self
            .state
            .finish(peer_msg)
            .map_err(|e| CryptoError::Spake2(e.to_string()))?;
        raw.try_into()
            .map_err(|_| CryptoError::Spake2("unexpected shared key length".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spake2_derives_matching_key() {
        let code = generate_pairing_code();
        let alice = Spake2Pairing::start(&code);
        let bob = Spake2Pairing::start(&code);
        let alice_msg = alice.outbound_msg.clone();
        let bob_msg = bob.outbound_msg.clone();

        let key_a = alice.finish(&bob_msg).expect("alice ok");
        let key_b = bob.finish(&alice_msg).expect("bob ok");
        assert_eq!(key_a, key_b);
    }
}
