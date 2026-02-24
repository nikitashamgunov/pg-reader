use thiserror::Error;

#[derive(Debug, Error)]
pub enum PgError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid pg_filenode.map magic: expected 0x592717, got {0:#x}")]
    InvalidRelmapMagic(i32),

    #[error("pg_filenode.map CRC mismatch")]
    RelmapCrcMismatch,

    #[error("OID {0} not found in pg_filenode.map")]
    OidNotMapped(u32),

    #[error("Database '{0}' not found in pg_database")]
    DatabaseNotFound(String),

    #[error("Table '{0}' not found in pg_class")]
    TableNotFound(String),

    #[error("No columns found for table OID {0}")]
    NoColumnsFound(u32),

    #[error("Page size mismatch: expected 8192, got {0}")]
    PageSizeMismatch(u16),

    #[error("Tuple data out of bounds")]
    TupleOutOfBounds,

    #[error("Unsupported attlen {0} for column '{1}'")]
    UnsupportedAttlen(i16, String),
}
