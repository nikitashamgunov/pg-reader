/// Fetch and reconstruct an out-of-line TOAST value.
///
/// The TOAST table (pg_toast.pg_toast_<tableoid>) has three columns:
///   chunk_id   OID   — identifies which value this chunk belongs to
///   chunk_seq  INT4  — ordering of chunks (0, 1, 2, …)
///   chunk_data BYTEA — up to ~2000 bytes of (possibly compressed) data

use std::path::Path;
use crate::catalog::CatalogReader;
use crate::catalog::defs::{ColDef, type_oid};
use crate::page::{read_line_pointers, get_tuple_bytes};
use crate::relation::RelationReader;
use crate::tuple::TupleHeader;
use crate::datum::{deform_tuple, datum_as_u32, Datum};
use crate::pglz;

// Compression method IDs stored in bits 0-1 of va_extinfo.
const PGLZ_COMPRESSION_ID: u32 = 0;
const TOAST_INVALID_COMPRESSION_ID: u32 = 3;

/// Fetch the value with `value_id` from the TOAST relation `toast_rel_oid`,
/// decompress if necessary, and return the raw attribute bytes.
pub fn fetch_toast(
    data_dir: &Path,
    db_oid: u32,
    toast_rel_oid: u32,
    value_id: u32,
    va_rawsize: i32,
    va_extinfo: u32,
) -> Option<Vec<u8>> {
    let catalog = CatalogReader::new(data_dir);
    let (toast_filenode, _) = catalog.find_relation_filenode(db_oid, toast_rel_oid).ok()?;

    // pg_toast columns: chunk_id (OID), chunk_seq (INT4), chunk_data (BYTEA)
    let toast_cols = vec![
        ColDef::fixed("chunk_id",   type_oid::OID,  4, b'i', true),
        ColDef::fixed("chunk_seq",  type_oid::INT4,  4, b'i', true),
        ColDef::varlena("chunk_data", type_oid::BYTEA),
    ];

    let mut chunks: Vec<(i32, Vec<u8>)> = Vec::new();

    let mut reader = RelationReader::new(data_dir, db_oid, toast_filenode);
    loop {
        let page = match reader.next_page().ok()? {
            Some(p) => p,
            None => break,
        };

        let items = read_line_pointers(&page);
        for item in &items {
            if let Some(tuple_bytes) = get_tuple_bytes(&page, item) {
                if let Some(hdr) = TupleHeader::parse(tuple_bytes) {
                    if !hdr.is_live() {
                        continue;
                    }

                    let datums = deform_tuple(tuple_bytes, &hdr, &toast_cols);

                    let chunk_id = match datums.get(0) {
                        Some(d) => datum_as_u32(d)?,
                        None => continue,
                    };
                    if chunk_id != value_id {
                        continue;
                    }

                    let chunk_seq = match datums.get(1) {
                        Some(Datum::Bytes(b)) if b.len() >= 4 =>
                            i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                        _ => continue,
                    };

                    let chunk_data = match datums.get(2) {
                        Some(Datum::Bytes(b)) => b.to_vec(),
                        _ => continue,
                    };

                    chunks.push((chunk_seq, chunk_data));
                }
            }
        }
    }

    if chunks.is_empty() {
        return None;
    }

    // Sort by sequence number and concatenate all chunk data.
    chunks.sort_unstable_by_key(|(seq, _)| *seq);
    let mut raw: Vec<u8> = Vec::new();
    for (_, data) in chunks {
        raw.extend_from_slice(&data);
    }

    // Determine compression from va_extinfo (VARLENA_EXTSIZE_BITS = 30):
    //   bits  0-29: extsize (compressed size; 0 means uncompressed)
    //   bits 30-31: compression method (0=pglz, 1=lz4, 3=invalid/none)
    let extsize = va_extinfo & 0x3FFF_FFFF;
    let method  = va_extinfo >> 30;
    let is_compressed = extsize != 0 && method != TOAST_INVALID_COMPRESSION_ID;

    if is_compressed {
        let rawsize = va_rawsize as usize;
        match method {
            PGLZ_COMPRESSION_ID => pglz::decompress(&raw, rawsize),
            _ => None, // lz4 not yet supported
        }
    } else {
        Some(raw)
    }
}
