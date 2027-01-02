use std::fmt::Write;
use std::io;

use sha2::{Digest, Sha256};
use tandem_core::{Secret, TokenHash};

/// In front of every token, so that a person, and a program that looks for secrets, sees what it is.
const PREFIX: &str = "tdm_";

/// A new token of 256 random bits, and what is kept of it. Show it once and drop it: nobody can read it again.
///
/// Fails only if the system has no random numbers, and then no agent can be connected.
pub fn new_token() -> io::Result<(Secret, TokenHash)> {
    let mut random = [0; 32];
    getrandom::fill(&mut random).map_err(|_| io::Error::other("no random numbers"))?;
    let mut token = String::from(PREFIX);
    for byte in random {
        // Writing to a string cannot fail.
        let _ = write!(token, "{byte:02x}");
    }
    let token = Secret::new(token);
    let hash = hash(&token);
    Ok((token, hash))
}

/// Without salt and without delay, which are for passwords: nobody can guess 256 random bits.
pub(super) fn hash(token: &Secret) -> TokenHash {
    TokenHash::new(Sha256::digest(token.expose()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_long_and_never_the_same() {
        let (one, its_hash) = new_token().unwrap();
        let (other, other_hash) = new_token().unwrap();
        let digits = one.expose().strip_prefix("tdm_").unwrap();
        assert_eq!(digits.len(), 64);
        assert!(digits.chars().all(|digit| digit.is_ascii_hexdigit()));
        assert!(one != other && its_hash != other_hash);
        assert_eq!(hash(&one), its_hash);
    }

    /// Stored clients would be strangers after an update that hashes in another way.
    #[test]
    fn the_hash_is_sha_256() {
        let expected = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ];
        assert_eq!(hash(&Secret::new("abc")).bytes(), &expected);
    }
}
