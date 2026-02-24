/// Datum scanning: extract raw byte slices for each attribute from a raw heap tuple.
/// This implements the nocachegetattr algorithm from heaptuple.c.

use crate::catalog::defs::ColDef;
use crate::tuple::TupleHeader;
use crate::varlena::{decode_varlena, VarlenaDecoded};

/// Result for one column's datum.
#[derive(Debug)]
pub enum Datum<'a> {
    Null,
    Bytes(&'a [u8]),
    /// Inline compressed varlena. `rawsize` = uncompressed size, `method` = 0 (pglz) or 1 (lz4).
    Compressed { rawsize: u32, method: u32, bytes: &'a [u8] },
    /// External TOAST pointer. `rawsize` = uncompressed size, `extinfo` = va_extinfo word.
    Toast { value_id: u32, toast_rel: u32, rawsize: i32, extinfo: u32 },
}

/// Align `pos` up to `align` bytes (must be power of two).
fn align_up(pos: usize, align: usize) -> usize {
    (pos + align - 1) & !(align - 1)
}

fn alignment_of(attalign: u8) -> usize {
    match attalign {
        b'c' => 1,
        b's' => 2,
        b'i' => 4,
        b'd' => 8,
        _ => 4,
    }
}

/// Extract all attribute datums from a raw tuple byte slice.
///
/// `cols` should be the column descriptors for the relation (ordered by attnum).
/// Returns a Vec with one entry per column in `cols`.
pub fn deform_tuple<'a>(raw: &'a [u8], hdr: &TupleHeader, cols: &[ColDef]) -> Vec<Datum<'a>> {
    let natts = hdr.natts() as usize;
    let ncols = cols.len().min(natts);
    let mut result = Vec::with_capacity(ncols);

    // User data starts at t_hoff
    let data_start = hdr.t_hoff as usize;
    if data_start > raw.len() {
        for _ in 0..ncols {
            result.push(Datum::Null);
        }
        return result;
    }

    let data = &raw[data_start..];
    let mut pos = 0usize; // position within data[]

    for (i, col) in cols.iter().enumerate().take(ncols) {
        // Check null bitmap
        if hdr.is_null(raw, i) {
            result.push(Datum::Null);
            // Null attributes consume no storage
            continue;
        }

        if col.attlen == -1 {
            // Variable-length (varlena)
            // Note: 1-byte header varlenas are NOT pre-aligned.
            // We must check the first byte to determine the header size.
            // Only apply alignment if it's a 4-byte header.
            if pos < data.len() {
                let first_byte = data[pos];
                // 4-byte header: first_byte & 0x01 == 0 → apply 4-byte alignment
                if first_byte & 0x01 == 0x00 && first_byte != 0x00 {
                    pos = align_up(pos, 4);
                }
                // 1-byte header (0x01 bit set): no alignment needed
            }

            match decode_varlena(data, pos) {
                Some((VarlenaDecoded::Inline(bytes), consumed)) => {
                    result.push(Datum::Bytes(bytes));
                    pos += consumed;
                }
                Some((VarlenaDecoded::Compressed { rawsize, method, bytes }, consumed)) => {
                    result.push(Datum::Compressed { rawsize, method, bytes });
                    pos += consumed;
                }
                Some((VarlenaDecoded::Toast(tp), consumed)) => {
                    result.push(Datum::Toast {
                        value_id: tp.va_valueid,
                        toast_rel: tp.va_toastrelid,
                        rawsize: tp.va_rawsize,
                        extinfo: tp.va_extinfo,
                    });
                    pos += consumed;
                }
                None => {
                    result.push(Datum::Null);
                }
            }
        } else if col.attlen == -2 {
            // C string (null-terminated)
            let start = pos;
            while pos < data.len() && data[pos] != 0 {
                pos += 1;
            }
            if pos < data.len() {
                result.push(Datum::Bytes(&data[start..pos]));
                pos += 1; // consume the null terminator
            } else {
                result.push(Datum::Bytes(&data[start..]));
            }
        } else {
            // Fixed-length
            let len = col.attlen as usize;
            let align = alignment_of(col.attalign);
            pos = align_up(pos, align);
            if pos + len <= data.len() {
                result.push(Datum::Bytes(&data[pos..pos + len]));
            } else {
                result.push(Datum::Null);
            }
            pos += len;
        }
    }

    result
}

/// Extract a single fixed-width u32 from datum bytes.
pub fn datum_as_u32(d: &Datum) -> Option<u32> {
    if let Datum::Bytes(b) = d {
        if b.len() >= 4 {
            return Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        }
    }
    None
}

/// Extract a NameData (64-byte null-terminated string).
pub fn datum_as_name(d: &Datum) -> Option<String> {
    if let Datum::Bytes(b) = d {
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        return Some(String::from_utf8_lossy(&b[..end]).into_owned());
    }
    None
}

pub fn datum_as_i16(d: &Datum) -> Option<i16> {
    if let Datum::Bytes(b) = d {
        if b.len() >= 2 {
            return Some(i16::from_le_bytes([b[0], b[1]]));
        }
    }
    None
}

pub fn datum_as_bool(d: &Datum) -> Option<bool> {
    if let Datum::Bytes(b) = d {
        if !b.is_empty() {
            return Some(b[0] != 0);
        }
    }
    None
}

pub fn datum_as_u8(d: &Datum) -> Option<u8> {
    if let Datum::Bytes(b) = d {
        if !b.is_empty() {
            return Some(b[0]);
        }
    }
    None
}
