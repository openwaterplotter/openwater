/// Why a line could not be turned into a [`crate::Sentence`].
///
/// Every way a sentence can be wrong is a value of this enum, not a panic (FR-DAT-009).
/// Callers count and discard these; the raw data monitor (FR-DAT-007) can show the message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("sentence contains non-ASCII characters")]
    NotAscii,
    #[error("sentence does not start with '$' or '!'")]
    MissingStart,
    #[error("checksum is not two hex digits")]
    BadChecksum,
    #[error("checksum mismatch: sentence says {expected:02X}, computed {computed:02X}")]
    ChecksumMismatch { expected: u8, computed: u8 },
    #[error("TAG block (\\...\\ before the sentence) is malformed")]
    BadTagBlock,
    #[error("address field is not a 2-letter talker + 3-letter sentence type")]
    BadAddress,
    #[error("unsupported sentence type {0}")]
    Unsupported(String),
    #[error("{sentence}: invalid {field}: {value:?}")]
    InvalidField {
        sentence: &'static str,
        field: &'static str,
        value: String,
    },
}
