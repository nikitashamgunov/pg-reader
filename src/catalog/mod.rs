pub mod defs;

use std::path::{Path, PathBuf};
use crate::error::PgError;
use crate::page::{read_line_pointers, get_tuple_bytes, RawPage};
use crate::relation::RelationReader;
use crate::relmapper::RelMap;
use crate::tuple::TupleHeader;
use crate::datum::{deform_tuple, datum_as_u32, datum_as_name, datum_as_i16, datum_as_bool, datum_as_u8, Datum};
use defs::*;

/// Column descriptor for a user table's columns (built from pg_attribute).
#[derive(Debug, Clone)]
pub struct ColumnDescriptor {
    pub attname: String,
    pub atttypid: u32,
    pub attlen: i16,
    pub attnum: i16,
    pub attalign: u8,
    pub attbyval: bool,
    pub atttypmod: i32,
}

impl ColumnDescriptor {
    pub fn to_col_def(&self) -> crate::catalog::defs::ColDef {
        ColDef {
            name: "",  // not needed at runtime
            type_oid: self.atttypid,
            attlen: self.attlen,
            attalign: self.attalign,
            attbyval: self.attbyval,
        }
    }
}

pub struct CatalogReader {
    data_dir: PathBuf,
}

impl CatalogReader {
    pub fn new(data_dir: &Path) -> Self {
        CatalogReader { data_dir: data_dir.to_owned() }
    }

    /// Scan a catalog relation and call `visitor` for each live tuple.
    /// `visitor` receives the raw tuple bytes and the parsed header.
    /// Return `true` from visitor to stop early.
    fn scan_relation<F>(
        &self,
        db_oid: u32,
        filenode: u32,
        mut visitor: F,
    ) -> Result<(), PgError>
    where
        F: FnMut(&[u8], &TupleHeader) -> bool,
    {
        let mut reader = RelationReader::new(&self.data_dir, db_oid, filenode);
        loop {
            let page: RawPage = match reader.next_page()? {
                Some(p) => p,
                None => break,
            };
            let items = read_line_pointers(&page);
            for item in &items {
                if let Some(tuple_bytes) = get_tuple_bytes(&page, item) {
                    if let Some(hdr) = TupleHeader::parse(tuple_bytes) {
                        if hdr.is_live() {
                            if visitor(tuple_bytes, &hdr) {
                                return Ok(());
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Find a database OID by name from pg_database (shared catalog in global/).
    pub fn find_database_oid(&self, db_name: &str) -> Result<u32, PgError> {
        let global_map_path = self.data_dir.join("global").join("pg_filenode.map");
        let relmap = RelMap::read(&global_map_path)?;
        let filenode = relmap.lookup_required(DATABASE_RELATION_ID)?;

        let cols = pg_database_cols();
        let mut found_oid: Option<u32> = None;

        // pg_database lives in "global/" directory, not "base/<oid>/".
        // Use db_oid=0 as a special sentinel; we'll handle the path manually.
        let db_dir = self.data_dir.join("global");
        let mut reader = RelationReader::new_with_path(db_dir, filenode);

        loop {
            let page: RawPage = match reader.next_page()? {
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
                        let datums = deform_tuple(tuple_bytes, &hdr, &cols);
                        // col 0 = oid, col 1 = datname
                        let oid = datum_as_u32(datums.get(0).unwrap_or(&Datum::Null));
                        let name = datum_as_name(datums.get(1).unwrap_or(&Datum::Null));
                        if let (Some(oid), Some(name)) = (oid, name) {
                            if name == db_name {
                                found_oid = Some(oid);
                                break;
                            }
                        }
                    }
                }
            }
            if found_oid.is_some() {
                break;
            }
        }

        found_oid.ok_or_else(|| PgError::DatabaseNotFound(db_name.to_owned()))
    }

    /// Find table info from pg_class.
    /// Returns (table_oid, relfilenode, relnatts, relnamespace, relisshared, reltoastrelid).
    pub fn find_table(
        &self,
        db_oid: u32,
        table_name: &str,
        schema_oid: Option<u32>,
    ) -> Result<(u32, u32, i16, u32, bool, u32), PgError> {
        let local_map_path = self.data_dir
            .join("base")
            .join(db_oid.to_string())
            .join("pg_filenode.map");
        let local_relmap = RelMap::read(&local_map_path)?;
        let filenode = local_relmap.lookup_required(RELATION_RELATION_ID)?;

        let global_map_path = self.data_dir.join("global").join("pg_filenode.map");
        let global_relmap = RelMap::read(&global_map_path)?;

        let cols = pg_class_cols();
        let mut result: Option<(u32, u32, i16, u32, bool, u32)> = None;

        self.scan_relation(db_oid, filenode, |tuple_bytes, hdr| {
            let datums = deform_tuple(tuple_bytes, hdr, &cols);
            // col 0=oid, 1=relname, 2=relnamespace, 7=relfilenode,
            // col 13=reltoastrelid, 15=relisshared, 17=relkind, 18=relnatts
            let oid           = datum_as_u32(datums.get(0).unwrap_or(&Datum::Null));
            let relname       = datum_as_name(datums.get(1).unwrap_or(&Datum::Null));
            let relnamespace  = datum_as_u32(datums.get(2).unwrap_or(&Datum::Null));
            let relfilenode   = datum_as_u32(datums.get(7).unwrap_or(&Datum::Null));
            let reltoastrelid = datum_as_u32(datums.get(13).unwrap_or(&Datum::Null)).unwrap_or(0);
            let relisshared   = datum_as_bool(datums.get(15).unwrap_or(&Datum::Null)).unwrap_or(false);
            let relkind       = datum_as_u8(datums.get(17).unwrap_or(&Datum::Null));
            let relnatts      = datum_as_i16(datums.get(18).unwrap_or(&Datum::Null));

            if let (Some(oid), Some(name), Some(relnamespace), Some(relfilenode), Some(relkind), Some(relnatts)) =
                (oid, relname, relnamespace, relfilenode, relkind, relnatts)
            {
                if name == table_name && relkind == b'r' {
                    if let Some(wanted_ns) = schema_oid {
                        if relnamespace != wanted_ns {
                            return false;
                        }
                    }
                    // relfilenode=0 means use the catalog's mapped filenode
                    let actual_filenode = if relfilenode == 0 {
                        if relisshared {
                            global_relmap.lookup(oid).unwrap_or(oid)
                        } else {
                            local_relmap.lookup(oid).unwrap_or(oid)
                        }
                    } else {
                        relfilenode
                    };
                    result = Some((oid, actual_filenode, relnatts, relnamespace, relisshared, reltoastrelid));
                    return true; // stop scanning
                }
            }
            false
        })?;

        result.ok_or_else(|| PgError::TableNotFound(table_name.to_owned()))
    }

    /// Find the filenode for any relation given its OID.
    /// Returns (filenode, relisshared).
    pub fn find_relation_filenode(&self, db_oid: u32, rel_oid: u32) -> Result<(u32, bool), PgError> {
        let local_map_path = self.data_dir
            .join("base")
            .join(db_oid.to_string())
            .join("pg_filenode.map");
        let local_relmap = RelMap::read(&local_map_path)?;
        let pg_class_filenode = local_relmap.lookup_required(RELATION_RELATION_ID)?;

        let global_map_path = self.data_dir.join("global").join("pg_filenode.map");
        let global_relmap = RelMap::read(&global_map_path)?;

        let cols = pg_class_cols();
        let mut result: Option<(u32, bool)> = None;

        self.scan_relation(db_oid, pg_class_filenode, |tuple_bytes, hdr| {
            let datums = deform_tuple(tuple_bytes, hdr, &cols);
            let oid         = datum_as_u32(datums.get(0).unwrap_or(&Datum::Null));
            let relfilenode = datum_as_u32(datums.get(7).unwrap_or(&Datum::Null));
            let relisshared = datum_as_bool(datums.get(15).unwrap_or(&Datum::Null)).unwrap_or(false);

            if let (Some(oid), Some(relfilenode)) = (oid, relfilenode) {
                if oid == rel_oid {
                    let actual_filenode = if relfilenode == 0 {
                        if relisshared {
                            global_relmap.lookup(oid).unwrap_or(oid)
                        } else {
                            local_relmap.lookup(oid).unwrap_or(oid)
                        }
                    } else {
                        relfilenode
                    };
                    result = Some((actual_filenode, relisshared));
                    return true;
                }
            }
            false
        })?;

        result.ok_or_else(|| PgError::TableNotFound(format!("OID {}", rel_oid)))
    }

    /// Load column descriptors for a table from pg_attribute.
    pub fn load_columns(&self, db_oid: u32, table_oid: u32) -> Result<Vec<ColumnDescriptor>, PgError> {
        let local_map_path = self.data_dir
            .join("base")
            .join(db_oid.to_string())
            .join("pg_filenode.map");
        let relmap = RelMap::read(&local_map_path)?;
        let filenode = relmap.lookup_required(ATTRIBUTE_RELATION_ID)?;

        let cols = pg_attribute_cols();
        let mut columns: Vec<ColumnDescriptor> = Vec::new();

        self.scan_relation(db_oid, filenode, |tuple_bytes, hdr| {
            let datums = deform_tuple(tuple_bytes, hdr, &cols);
            // col 0=attrelid, 1=attname, 2=atttypid, 3=attlen, 4=attnum,
            // 5=atttypmod, 6=attndims, 7=attbyval, 8=attalign, 9=attstorage,
            // 16=attisdropped, 19=attcollation
            let attrelid = datum_as_u32(datums.get(0).unwrap_or(&Datum::Null));
            if attrelid != Some(table_oid) {
                return false;
            }
            let attname = datum_as_name(datums.get(1).unwrap_or(&Datum::Null));
            let atttypid = datum_as_u32(datums.get(2).unwrap_or(&Datum::Null));
            let attlen = datum_as_i16(datums.get(3).unwrap_or(&Datum::Null));
            let attnum = datum_as_i16(datums.get(4).unwrap_or(&Datum::Null));
            let atttypmod_bytes = datums.get(5).unwrap_or(&Datum::Null);
            let atttypmod = if let Datum::Bytes(b) = atttypmod_bytes {
                if b.len() >= 4 { i32::from_le_bytes([b[0],b[1],b[2],b[3]]) } else { -1 }
            } else { -1 };
            let attbyval = datum_as_bool(datums.get(7).unwrap_or(&Datum::Null));
            let attalign = datum_as_u8(datums.get(8).unwrap_or(&Datum::Null));
            let attisdropped = datum_as_bool(datums.get(16).unwrap_or(&Datum::Null));

            if let (Some(attname), Some(atttypid), Some(attlen), Some(attnum), Some(attbyval), Some(attalign)) =
                (attname, atttypid, attlen, attnum, attbyval, attalign)
            {
                // Skip system columns (attnum <= 0) and dropped columns
                if attnum > 0 && attisdropped != Some(true) {
                    columns.push(ColumnDescriptor {
                        attname,
                        atttypid,
                        attlen,
                        attnum,
                        attalign,
                        attbyval,
                        atttypmod,
                    });
                }
            }
            false
        })?;

        if columns.is_empty() {
            return Err(PgError::NoColumnsFound(table_oid));
        }

        // Sort by attnum
        columns.sort_by_key(|c| c.attnum);
        Ok(columns)
    }
}
