/// PostgreSQL page (block) size — default 8192 bytes.
pub const BLCKSZ: usize = 8192;

/// Maximum blocks per segment file (1 GB / 8192).
pub const RELSEG_SIZE: u64 = 131072;

/// Size of PageHeaderData up to (but not including) the pd_linp array.
/// Matches offsetof(PageHeaderData, pd_linp) = 24.
pub const PAGE_HEADER_SIZE: usize = 24;

/// Raw page as a fixed-size byte array.
pub type RawPage = [u8; BLCKSZ];

/// Parsed page header fields we need.
pub struct PageHeader {
    pub pd_lower: u16,
    pub pd_upper: u16,
    pub pd_special: u16,
    pub pd_pagesize_version: u16,
}

impl PageHeader {
    pub fn parse(page: &RawPage) -> Self {
        // Layout (little-endian):
        //  0: pd_lsn_xlogid   u32
        //  4: pd_lsn_xrecoff  u32
        //  8: pd_checksum     u16
        // 10: pd_flags        u16
        // 12: pd_lower        u16
        // 14: pd_upper        u16
        // 16: pd_special      u16
        // 18: pd_pagesize_version u16
        // 20: pd_prune_xid    u32
        // 24: pd_linp[]
        PageHeader {
            pd_lower: u16::from_le_bytes([page[12], page[13]]),
            pd_upper: u16::from_le_bytes([page[14], page[15]]),
            pd_special: u16::from_le_bytes([page[16], page[17]]),
            pd_pagesize_version: u16::from_le_bytes([page[18], page[19]]),
        }
    }

    /// Number of ItemId entries in the line pointer array.
    pub fn num_line_pointers(&self) -> usize {
        if self.pd_lower < PAGE_HEADER_SIZE as u16 {
            return 0;
        }
        ((self.pd_lower as usize) - PAGE_HEADER_SIZE) / 4
    }
}

/// A decoded ItemId (line pointer).
/// Bitfield layout (little-endian u32):
///   bits  0-14: lp_off  (offset to tuple from start of page)
///   bits 15-16: lp_flags
///   bits 17-31: lp_len  (byte length of tuple)
#[derive(Debug, Clone, Copy)]
pub struct ItemId {
    pub lp_off: u16,
    pub lp_flags: u8,
    pub lp_len: u16,
}

pub const LP_UNUSED: u8 = 0;
pub const LP_NORMAL: u8 = 1;
pub const LP_REDIRECT: u8 = 2;
pub const LP_DEAD: u8 = 3;

impl ItemId {
    pub fn from_u32(raw: u32) -> Self {
        ItemId {
            lp_off: (raw & 0x7FFF) as u16,
            lp_flags: ((raw >> 15) & 0x3) as u8,
            lp_len: ((raw >> 17) & 0x7FFF) as u16,
        }
    }

    pub fn is_normal(&self) -> bool {
        self.lp_flags == LP_NORMAL && self.lp_len > 0
    }
}

/// Read all line pointers from a page.
pub fn read_line_pointers(page: &RawPage) -> Vec<ItemId> {
    let header = PageHeader::parse(page);
    let n = header.num_line_pointers();
    let mut items = Vec::with_capacity(n);
    for i in 0..n {
        let offset = PAGE_HEADER_SIZE + i * 4;
        let raw = u32::from_le_bytes([
            page[offset],
            page[offset + 1],
            page[offset + 2],
            page[offset + 3],
        ]);
        items.push(ItemId::from_u32(raw));
    }
    items
}

/// Return the raw bytes of one tuple given its ItemId.
pub fn get_tuple_bytes<'a>(page: &'a RawPage, item: &ItemId) -> Option<&'a [u8]> {
    if !item.is_normal() {
        return None;
    }
    let start = item.lp_off as usize;
    let end = start + item.lp_len as usize;
    if end > BLCKSZ {
        return None;
    }
    Some(&page[start..end])
}
