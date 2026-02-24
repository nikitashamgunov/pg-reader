/// Parsed heap tuple header.
/// HeapTupleHeaderData fixed part is 23 bytes before t_bits[].
/// Layout (little-endian):
///   0: t_xmin          u32   (HeapTupleFields.t_xmin)
///   4: t_xmax          u32   (HeapTupleFields.t_xmax)
///   8: t_cid/t_xvac    u32
///  12: t_ctid_blkid_hi u16
///  14: t_ctid_blkid_lo u16
///  16: t_ctid_posid    u16
///  18: t_infomask2     u16
///  20: t_infomask      u16
///  22: t_hoff          u8
///  23: t_bits[]        (variable, only if HEAP_HASNULL)

pub const SIZEOF_HEAP_TUPLE_HEADER: usize = 23;

// t_infomask bits
pub const HEAP_HASNULL: u16 = 0x0001;
pub const HEAP_XMIN_COMMITTED: u16 = 0x0100;
pub const HEAP_XMIN_INVALID: u16 = 0x0200;
pub const HEAP_XMIN_FROZEN: u16 = HEAP_XMIN_COMMITTED | HEAP_XMIN_INVALID;
pub const HEAP_XMAX_COMMITTED: u16 = 0x0400;
pub const HEAP_XMAX_INVALID: u16 = 0x0800;
pub const HEAP_XMAX_LOCK_ONLY: u16 = 0x0080;
pub const HEAP_XMAX_IS_MULTI: u16 = 0x1000;

// t_infomask2 bits
pub const HEAP_NATTS_MASK: u16 = 0x07FF;

#[derive(Debug)]
pub struct TupleHeader {
    pub t_xmin: u32,
    pub t_xmax: u32,
    pub t_infomask2: u16,
    pub t_infomask: u16,
    pub t_hoff: u8,
}

impl TupleHeader {
    pub fn parse(data: &[u8]) -> Option<Self> {
        if data.len() < SIZEOF_HEAP_TUPLE_HEADER {
            return None;
        }
        Some(TupleHeader {
            t_xmin: u32::from_le_bytes([data[0], data[1], data[2], data[3]]),
            t_xmax: u32::from_le_bytes([data[4], data[5], data[6], data[7]]),
            t_infomask2: u16::from_le_bytes([data[18], data[19]]),
            t_infomask: u16::from_le_bytes([data[20], data[21]]),
            t_hoff: data[22],
        })
    }

    pub fn natts(&self) -> u16 {
        self.t_infomask2 & HEAP_NATTS_MASK
    }

    pub fn has_nulls(&self) -> bool {
        self.t_infomask & HEAP_HASNULL != 0
    }

    /// Heuristic visibility: include if xmax is invalid/zero (not deleted).
    /// This works correctly for vacuumed data and recently inserted rows.
    pub fn is_live(&self) -> bool {
        // xmax == 0 means never deleted
        if self.t_xmax == 0 {
            return true;
        }
        // HEAP_XMAX_INVALID: deleting transaction aborted
        if self.t_infomask & HEAP_XMAX_INVALID != 0 {
            return true;
        }
        // HEAP_XMAX_LOCK_ONLY: xmax is just a row lock, not a delete
        if self.t_infomask & HEAP_XMAX_LOCK_ONLY != 0 {
            return true;
        }
        false
    }

    /// Is the null bitmap bit set for attribute index `att` (0-based)?
    /// From tupmacs.h: `!(BITS[ATT >> 3] & (1 << (ATT & 0x07)))`
    pub fn is_null(&self, raw_tuple: &[u8], att: usize) -> bool {
        if !self.has_nulls() {
            return false;
        }
        let bitmap_byte = raw_tuple[SIZEOF_HEAP_TUPLE_HEADER + (att >> 3)];
        (bitmap_byte & (1 << (att & 7))) == 0
    }
}
