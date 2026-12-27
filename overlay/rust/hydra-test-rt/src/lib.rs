//! Primitive bindings used only to run the canonical test modules.
pub mod test_env;
pub use hydra_rt::*;
pub mod lib {
    pub use hydra_rt::lib::*;
    pub mod effects;
    pub mod files;
    pub mod system;
    pub mod hashing {
        use hydra_rt::{List, Str};
        use sha2::{Digest, Sha256};
        pub fn sha256(bytes: List<u8>) -> List<u8> {
            Sha256::digest(bytes.iter().copied().collect::<Vec<_>>())
                .into_iter()
                .collect()
        }
        pub fn sha256_hex(bytes: List<u8>) -> Str {
            format!(
                "{:x}",
                Sha256::digest(bytes.iter().copied().collect::<Vec<_>>())
            )
            .into()
        }
    }
    pub mod text {
        use hydra_rt::{Either, List, Str};
        pub fn encode_utf8(s: Str) -> List<u8> {
            s.bytes().collect()
        }
        pub fn decode_utf8(b: List<u8>) -> Either<Str, Str> {
            String::from_utf8(b.iter().copied().collect())
                .map(Str::from)
                .map_err(|e| Str::from(e.to_string()))
                .into()
        }
    }
}
