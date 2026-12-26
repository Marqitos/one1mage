//! SHA-256 hash type and utilities

use sha2::{Digest, Sha256 as Sha256Hasher};
use std::{
    fmt::Display,
    fs::File,
    io::{self, Read},
    path::Path,
};

/// SHA-256 hash wrapper with validation
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct SHA256(String);

impl SHA256 {
    /// Create a new SHA256 from a hex string
    ///
    /// Validates that the string is exactly 64 lowercase hexadecimal characters.
    pub fn new(hash: String) -> io::Result<Self> {
        if hash.len() != 64
            || !hash
                .to_lowercase()
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "el hash SHA-256 debe contener 64 caracteres hexadecimales minúsculos",
            ));
        }
        Ok(SHA256(hash.to_lowercase()))
    }

    /// Compute SHA-256 hash of a file
    pub fn from_file(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        Self::from_reader(&mut file)
    }

    /// Compute SHA-256 hash of an in-memory slice.
    pub fn from_slice(data: &[u8]) -> Self {
        SHA256(format!("{:x}", Sha256Hasher::digest(data)))
    }

    /// Compute SHA-256 hash of data
    pub fn from_reader(reader: &mut dyn Read) -> io::Result<Self> {
        let mut hasher = Sha256Hasher::new();
        let mut buffer = [0; 64 * 1024];

        loop {
            let bytes_read = reader.read(&mut buffer)?;
            if bytes_read == 0 {
                break;
            }
            hasher.update(&buffer[..bytes_read]);
        }

        Ok(SHA256(format!("{:x}", hasher.finalize())))
    }

    /// Get the full hash value
    pub fn value(&self) -> &str {
        &self.0
    }

    /// Get first 2 characters (for sharding)
    pub fn first(&self) -> &str {
        &self.0[..2]
    }

    /// Get remaining characters after first 2
    pub fn last(&self) -> &str {
        &self.0[2..]
    }
}

impl Display for SHA256 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn sha256_new_validates_length() {
        assert!(SHA256::new("a".repeat(63)).is_err());
        assert!(SHA256::new("a".repeat(65)).is_err());
        assert!(SHA256::new("a".repeat(64)).is_ok());
    }

    #[test]
    fn sha256_new_validates_hex() {
        assert!(SHA256::new("g".repeat(64)).is_err());
        assert!(SHA256::new("A".repeat(64)).is_ok()); // uppercase is converted
        assert!(SHA256::new("a".repeat(64)).is_ok());
    }

    #[test]
    fn sha256_from_file() {
        let mut temp = NamedTempFile::new().unwrap();
        temp.write_all(b"hello world").unwrap();
        let hash = SHA256::from_file(temp.path()).unwrap();
        assert_eq!(
            hash.value(),
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
    }

    #[test]
    fn sha256_first_last() {
        let hash = SHA256::new("ab".to_owned() + &"c".repeat(62)).unwrap();
        assert_eq!(hash.first(), "ab");
        assert_eq!(hash.last(), "c".repeat(62));
    }
}
