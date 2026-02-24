/// Varlena header decoding for little-endian machines (x86/amd64).
///
/// From varatt.h (little-endian layout):
///   xxxxxx00  4-byte length word, aligned, uncompressed data (up to 1G)
///   xxxxxx10  4-byte length word, aligned, *compressed* data (up to 1G)
///   00000001  1-byte length word, TOAST pointer (external)
///   xxxxxxx1  1-byte length word, unaligned, uncompressed data (up to 126b)
///
/// The length field includes the header bytes themselves.
/// VARTAG_ONDISK = 18 (for on-disk TOAST pointers).

pub const VARTAG_ONDISK: u8 = 18;

/// Total size in bytes of an on-disk TOAST pointer (varattrib_1b_e + varatt_external):
///   1 (va_header) + 1 (va_tag) + 16 (varatt_external) = 18 bytes
pub const TOAST_POINTER_SIZE: usize = 18;

/// varatt_external layout (16 bytes, no padding):
///   0: va_rawsize    i32
///   4: va_extinfo    u32  (bits 0-1 = compression method, bits 2-31 = compressed size)
///   8: va_valueid    u32 (OID)
///  12: va_toastrelid u32 (OID)
pub struct ToastPointer {
    pub va_rawsize: i32,
    pub va_extinfo: u32,
    pub va_valueid: u32,
    pub va_toastrelid: u32,
}

/// Result of decoding a varlena header at the given position.
pub enum VarlenaDecoded<'a> {
    /// Inline data (uncompressed). Slice contains just the data bytes (no header).
    Inline(&'a [u8]),
    /// Compressed inline data.
    /// `rawsize` = uncompressed size (from va_tcinfo bits 2-31).
    /// `method`  = compression method (0=pglz, 1=lz4).
    /// `bytes`   = raw compressed payload (no headers).
    Compressed { rawsize: u32, method: u32, bytes: &'a [u8] },
    /// External TOAST pointer.
    Toast(ToastPointer),
}

/// Decode a varlena value at `data[pos..]`.
/// Returns `(decoded, total_bytes_consumed)`.
pub fn decode_varlena<'a>(data: &'a [u8], pos: usize) -> Option<(VarlenaDecoded<'a>, usize)> {
    if pos >= data.len() {
        return None;
    }
    let first_byte = data[pos];

    if first_byte == 0x01 {
        // External TOAST pointer: va_header=0x01, va_tag follows
        if pos + TOAST_POINTER_SIZE > data.len() {
            return None;
        }
        let tag = data[pos + 1];
        if tag == VARTAG_ONDISK {
            // varatt_external starts at pos+2
            let d = &data[pos + 2..];
            let tp = ToastPointer {
                va_rawsize:    i32::from_le_bytes([d[0],  d[1],  d[2],  d[3]]),
                va_extinfo:    u32::from_le_bytes([d[4],  d[5],  d[6],  d[7]]),
                va_valueid:    u32::from_le_bytes([d[8],  d[9],  d[10], d[11]]),
                va_toastrelid: u32::from_le_bytes([d[12], d[13], d[14], d[15]]),
            };
            return Some((VarlenaDecoded::Toast(tp), TOAST_POINTER_SIZE));
        }
        // Other external types (indirect, expanded) — treat as opaque, skip
        return Some((VarlenaDecoded::Inline(&[][..]), TOAST_POINTER_SIZE));
    }

    if first_byte & 0x01 == 0x01 {
        // 1-byte header: unaligned uncompressed data
        // Total length (including header byte) = first_byte >> 1
        let total_len = (first_byte >> 1) as usize;
        if total_len == 0 || pos + total_len > data.len() {
            return None;
        }
        let payload = &data[pos + 1..pos + total_len];
        return Some((VarlenaDecoded::Inline(payload), total_len));
    }

    // 4-byte header (must be 4-byte aligned by caller, but we read it unaligned here)
    if pos + 4 > data.len() {
        return None;
    }
    let header = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);

    if header & 0x03 == 0x02 {
        // Compressed: total_len includes header (4 bytes) + va_tcinfo (4 bytes) + data.
        let total_len = (header >> 2) as usize;
        if total_len < 8 || pos + total_len > data.len() {
            return None;
        }
        // va_tcinfo layout (VARLENA_EXTSIZE_BITS = 30):
        //   bits  0-29: rawsize (original uncompressed data size, excl. header)
        //   bits 30-31: compression method (0=pglz, 1=lz4, 3=invalid/none)
        let tcinfo  = u32::from_le_bytes([data[pos+4], data[pos+5], data[pos+6], data[pos+7]]);
        let rawsize = tcinfo & 0x3FFF_FFFF;
        let method  = tcinfo >> 30;
        let payload = &data[pos + 8..pos + total_len];
        return Some((VarlenaDecoded::Compressed { rawsize, method, bytes: payload }, total_len));
    }

    // Uncompressed 4-byte header
    let total_len = (header >> 2) as usize;
    if total_len < 4 || pos + total_len > data.len() {
        return None;
    }
    let payload = &data[pos + 4..pos + total_len];
    Some((VarlenaDecoded::Inline(payload), total_len))
}
