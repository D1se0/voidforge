//! Data recovery. Everything here works on a [`source::ReadOnlySource`]: the type has no write
//! method, files are opened read-only, and extracted data can never be written to the source device.
pub mod carve;
pub mod ext4;
pub mod extract;
pub mod fat;
pub mod image;
pub mod layout;
pub mod ntfs;
pub mod session;
pub mod sig;
pub mod source;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extent {
    pub offset: u64,
    pub len: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Carve,
    Ntfs,
    Fat,
    Exfat,
    Ext4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FoundFile {
    pub id: u64,
    pub origin: Origin,
    pub name: String,
    /// Full path inside the filesystem when known (`/dir/sub/name`).
    pub path: String,
    /// Detected type / extension (`jpg`, `docx`, ...).
    pub kind: String,
    pub size: u64,
    pub modified_unix: Option<i64>,
    pub deleted: bool,
    /// Where the content lives, in order. Several extents = fragmented.
    pub extents: Vec<Extent>,
    /// Content stored inside the metadata (small NTFS files), when there are no extents.
    pub inline_data: Option<Vec<u8>>,
    /// 0..=100 estimate of how likely the content is intact.
    pub quality: u8,
    pub note: String,
}

impl FoundFile {
    pub fn is_fragmented(&self) -> bool {
        self.extents.len() > 1
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecoverError {
    #[error("io: {0}")]
    Io(String),
    #[error("refused: {0}")]
    Refused(String),
    #[error("unsupported or corrupt filesystem: {0}")]
    Fs(String),
    #[error("cancelled")]
    Cancelled,
}

impl From<std::io::Error> for RecoverError {
    fn from(e: std::io::Error) -> Self {
        RecoverError::Io(e.to_string())
    }
}
