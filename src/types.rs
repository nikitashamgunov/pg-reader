use std::path::Path;
use crate::catalog::defs::type_oid;
use crate::datum::Datum;
use crate::pglz;
use crate::toast;

/// Context needed to resolve out-of-line and compressed TOAST values.
pub struct ToastFetcher<'a> {
    pub data_dir: &'a Path,
    pub db_oid: u32,
}

/// Format a datum as a human-readable string for display.
pub fn format_datum(d: &Datum, type_oid_val: u32, atttypmod: i32, ctx: Option<&ToastFetcher>) -> String {
    match d {
        Datum::Null => "NULL".to_owned(),

        Datum::Compressed { rawsize, method, bytes } => {
            match method {
                0 => match pglz::decompress(bytes, *rawsize as usize) {
                    Some(decompressed) => format_bytes(&decompressed, type_oid_val, atttypmod),
                    None => "<pglz decompression failed>".to_owned(),
                },
                1 => "<lz4 compressed (unsupported)>".to_owned(),
                _ => "<compressed>".to_owned(),
            }
        }

        Datum::Toast { value_id, toast_rel, rawsize, extinfo } => {
            match ctx {
                Some(fetcher) => {
                    match toast::fetch_toast(
                        fetcher.data_dir, fetcher.db_oid,
                        *toast_rel, *value_id, *rawsize, *extinfo,
                    ) {
                        Some(bytes) => format_bytes(&bytes, type_oid_val, atttypmod),
                        None => format!("<TOAST fetch failed: val={}, rel={}>", value_id, toast_rel),
                    }
                }
                None => format!("<TOAST:val={},rel={}>", value_id, toast_rel),
            }
        }

        Datum::Bytes(b) => format_bytes(b, type_oid_val, atttypmod),
    }
}

fn format_bytes(b: &[u8], toid: u32, atttypmod: i32) -> String {
    match toid {
        type_oid::BOOL => {
            if b.is_empty() { return "NULL".into(); }
            if b[0] != 0 { "t".into() } else { "f".into() }
        }
        type_oid::CHAR => {
            if b.is_empty() { return "".into(); }
            (b[0] as char).to_string()
        }
        type_oid::NAME => {
            let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            String::from_utf8_lossy(&b[..end]).into_owned()
        }
        type_oid::INT2 => {
            if b.len() < 2 { return hex(b); }
            i16::from_le_bytes([b[0], b[1]]).to_string()
        }
        type_oid::INT4 => {
            if b.len() < 4 { return hex(b); }
            i32::from_le_bytes([b[0], b[1], b[2], b[3]]).to_string()
        }
        type_oid::INT8 => {
            if b.len() < 8 { return hex(b); }
            i64::from_le_bytes([b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7]]).to_string()
        }
        type_oid::OID | type_oid::XID | type_oid::CID => {
            if b.len() < 4 { return hex(b); }
            u32::from_le_bytes([b[0], b[1], b[2], b[3]]).to_string()
        }
        type_oid::FLOAT4 => {
            if b.len() < 4 { return hex(b); }
            f32::from_le_bytes([b[0], b[1], b[2], b[3]]).to_string()
        }
        type_oid::FLOAT8 => {
            if b.len() < 8 { return hex(b); }
            f64::from_le_bytes([b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7]]).to_string()
        }
        type_oid::TEXT | type_oid::VARCHAR | type_oid::BPCHAR => {
            let s = String::from_utf8_lossy(b).into_owned();
            // For bpchar, trim trailing spaces if typmod > 0
            if toid == type_oid::BPCHAR && atttypmod > 4 {
                s.trim_end_matches(' ').to_owned()
            } else {
                s
            }
        }
        type_oid::BYTEA => {
            format!("\\x{}", hex(b))
        }
        type_oid::DATE => {
            // PostgreSQL DATE is days since 2000-01-01, stored as i32
            if b.len() < 4 { return hex(b); }
            let days = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            format_pg_date(days)
        }
        type_oid::TIMESTAMP => {
            if b.len() < 8 { return hex(b); }
            let usec = i64::from_le_bytes([b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7]]);
            format_pg_timestamp(usec, false)
        }
        type_oid::TIMESTAMPTZ => {
            if b.len() < 8 { return hex(b); }
            let usec = i64::from_le_bytes([b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7]]);
            format_pg_timestamp(usec, true)
        }
        type_oid::INTERVAL => {
            if b.len() < 16 { return hex(b); }
            let usec = i64::from_le_bytes([b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7]]);
            let days = i32::from_le_bytes([b[8],b[9],b[10],b[11]]);
            let months = i32::from_le_bytes([b[12],b[13],b[14],b[15]]);
            format!("{} months {} days {} usec", months, days, usec)
        }
        type_oid::TID => {
            // ItemPointerData: 4-byte block + 2-byte offset
            if b.len() < 6 { return hex(b); }
            let block = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            let offset = u16::from_le_bytes([b[4], b[5]]);
            format!("({},{})", block, offset)
        }
        type_oid::NUMERIC => {
            // Complex binary format; just show hex for now
            format!("<numeric:{}>", hex(b))
        }
        _ => {
            // Unknown type: try UTF-8, fall back to hex
            match std::str::from_utf8(b) {
                Ok(s) if s.chars().all(|c| !c.is_control() || c == '\n' || c == '\t') => {
                    s.to_owned()
                }
                _ => format!("\\x{}", hex(b)),
            }
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|byte| format!("{:02x}", byte)).collect()
}

/// PostgreSQL DATE: days since 2000-01-01.
fn format_pg_date(days: i32) -> String {
    // Simple approach: convert to year/month/day
    // Days since 2000-01-01
    let epoch_days: i64 = days as i64;
    // Unix epoch (1970-01-01) is 10957 days before 2000-01-01
    let unix_days = epoch_days + 10957;
    let (y, m, d) = days_to_ymd(unix_days);
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// PostgreSQL TIMESTAMP/TIMESTAMPTZ: microseconds since 2000-01-01 00:00:00.
fn format_pg_timestamp(usec: i64, with_tz: bool) -> String {
    const USECS_PER_DAY: i64 = 86_400_000_000;
    let day = if usec >= 0 {
        usec / USECS_PER_DAY
    } else {
        (usec - USECS_PER_DAY + 1) / USECS_PER_DAY
    };
    let time_usec = usec - day * USECS_PER_DAY;
    let time_usec = if time_usec < 0 { time_usec + USECS_PER_DAY } else { time_usec };

    let unix_days = day + 10957;
    let (y, mo, d) = days_to_ymd(unix_days);

    let secs = time_usec / 1_000_000;
    let usec_frac = time_usec % 1_000_000;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;

    if with_tz {
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:06}+00", y, mo, d, h, m, s, usec_frac)
    } else {
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:06}", y, mo, d, h, m, s, usec_frac)
    }
}

/// Convert Unix days (since 1970-01-01) to (year, month, day).
/// Uses the proleptic Gregorian calendar algorithm.
fn days_to_ymd(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era: i64 = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}
