use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use crate::error::PgError;
use crate::page::{RawPage, BLCKSZ, RELSEG_SIZE};

/// Iterates over all pages in a PostgreSQL heap relation.
/// Handles multi-segment files: <filenode>, <filenode>.1, <filenode>.2, …
pub struct RelationReader {
    /// Directory containing the relation files (e.g. base/<db_oid>/ or global/).
    dir: PathBuf,
    filenode: u32,
    // current state
    segment: u64,
    block_in_seg: u64,
    current_file: Option<File>,
}

impl RelationReader {
    /// Create a reader for a normal per-database relation.
    pub fn new(data_dir: &Path, db_oid: u32, filenode: u32) -> Self {
        RelationReader {
            dir: data_dir.join("base").join(db_oid.to_string()),
            filenode,
            segment: 0,
            block_in_seg: 0,
            current_file: None,
        }
    }

    /// Create a reader with an explicit directory (e.g. for global/ shared catalogs).
    pub fn new_with_path(dir: PathBuf, filenode: u32) -> Self {
        RelationReader {
            dir,
            filenode,
            segment: 0,
            block_in_seg: 0,
            current_file: None,
        }
    }

    fn segment_path(&self, segment: u64) -> PathBuf {
        let filename = if segment == 0 {
            format!("{}", self.filenode)
        } else {
            format!("{}.{}", self.filenode, segment)
        };
        self.dir.join(filename)
    }

    /// Read the next page. Returns None when all pages have been read.
    pub fn next_page(&mut self) -> Result<Option<RawPage>, PgError> {
        loop {
            // Open segment file if needed
            if self.current_file.is_none() {
                let path = self.segment_path(self.segment);
                match File::open(&path) {
                    Ok(f) => self.current_file = Some(f),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                    Err(e) => return Err(PgError::Io(e)),
                }
            }

            let file = self.current_file.as_mut().unwrap();
            let byte_offset = self.block_in_seg * BLCKSZ as u64;
            file.seek(SeekFrom::Start(byte_offset))?;

            let mut page = [0u8; BLCKSZ];
            let mut bytes_read = 0;
            while bytes_read < BLCKSZ {
                match file.read(&mut page[bytes_read..])? {
                    0 => break,
                    n => bytes_read += n,
                }
            }

            if bytes_read == 0 {
                // End of this segment; move to next
                self.current_file = None;
                self.segment += 1;
                self.block_in_seg = 0;
                continue;
            }

            if bytes_read < BLCKSZ {
                // Partial page — stop here
                return Ok(None);
            }

            self.block_in_seg += 1;
            if self.block_in_seg >= RELSEG_SIZE {
                self.current_file = None;
                self.segment += 1;
                self.block_in_seg = 0;
            }

            return Ok(Some(page));
        }
    }
}
