use std::path::Path;
use crc32c::crc32c;
use crate::error::PgError;

const RELMAPPER_FILEMAGIC: i32 = 0x592717;
const MAX_MAPPINGS: usize = 64;

/// Size in bytes of the RelMapFile structure:
///   4 (magic) + 4 (num_mappings) + 64 * 8 (mappings) + 4 (crc) = 524
pub const RELMAP_FILE_SIZE: usize = 4 + 4 + MAX_MAPPINGS * 8 + 4;

/// Maps catalog OIDs to their physical file numbers for a single database.
pub struct RelMap {
    entries: Vec<(u32, u32)>, // (oid, filenumber)
}

impl RelMap {
    /// Read and validate a pg_filenode.map file.
    pub fn read(path: &Path) -> Result<Self, PgError> {
        let bytes = std::fs::read(path)?;
        if bytes.len() < RELMAP_FILE_SIZE {
            return Err(PgError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("pg_filenode.map too small: {} bytes", bytes.len()),
            )));
        }

        let magic = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if magic != RELMAPPER_FILEMAGIC {
            return Err(PgError::InvalidRelmapMagic(magic));
        }

        // CRC covers everything before the crc field
        let crc_offset = RELMAP_FILE_SIZE - 4;
        let expected_crc = u32::from_le_bytes([
            bytes[crc_offset],
            bytes[crc_offset + 1],
            bytes[crc_offset + 2],
            bytes[crc_offset + 3],
        ]);
        let actual_crc = crc32c(&bytes[..crc_offset]);
        if actual_crc != expected_crc {
            return Err(PgError::RelmapCrcMismatch);
        }

        let num_mappings = i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
        let num_mappings = num_mappings.min(MAX_MAPPINGS);

        let mut entries = Vec::with_capacity(num_mappings);
        for i in 0..num_mappings {
            let base = 8 + i * 8;
            let oid = u32::from_le_bytes([bytes[base], bytes[base+1], bytes[base+2], bytes[base+3]]);
            let filenum = u32::from_le_bytes([bytes[base+4], bytes[base+5], bytes[base+6], bytes[base+7]]);
            entries.push((oid, filenum));
        }

        Ok(RelMap { entries })
    }

    /// Look up the file number for a catalog OID.
    pub fn lookup(&self, oid: u32) -> Option<u32> {
        self.entries.iter().find(|(o, _)| *o == oid).map(|(_, f)| *f)
    }

    /// Look up or error.
    pub fn lookup_required(&self, oid: u32) -> Result<u32, PgError> {
        self.lookup(oid).ok_or(PgError::OidNotMapped(oid))
    }
}
