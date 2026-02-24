/// Hard-coded OIDs and schemas for bootstrap catalogs.
/// These never change within a PostgreSQL major version.

// Catalog OIDs (from pg_*_d.h headers)
pub const RELATION_RELATION_ID: u32 = 1259;    // pg_class
pub const ATTRIBUTE_RELATION_ID: u32 = 1249;   // pg_attribute
pub const TYPE_RELATION_ID: u32 = 1247;        // pg_type
pub const NAMESPACE_RELATION_ID: u32 = 2615;   // pg_namespace
pub const DATABASE_RELATION_ID: u32 = 1262;    // pg_database (shared)

// Namespace OIDs
pub const PG_CATALOG_NAMESPACE: u32 = 11;
pub const PG_PUBLIC_NAMESPACE: u32 = 2200;

// Default database OID
pub const POSTGRES_DB_OID: u32 = 5;

// Column descriptor for hard-coded catalog schemas
#[derive(Debug, Clone)]
pub struct ColDef {
    pub name: &'static str,
    pub type_oid: u32,
    pub attlen: i16,   // -1 = varlena, -2 = cstring, >0 = fixed
    pub attalign: u8,  // b'c'=1, b's'=2, b'i'=4, b'd'=8
    pub attbyval: bool,
}

impl ColDef {
    pub const fn fixed(name: &'static str, type_oid: u32, attlen: i16, attalign: u8, attbyval: bool) -> Self {
        ColDef { name, type_oid, attlen, attalign, attbyval }
    }
    pub const fn varlena(name: &'static str, type_oid: u32) -> Self {
        // attlen=-1, attalign='i' (4 bytes) for varlena
        ColDef { name, type_oid, attlen: -1, attalign: b'i', attbyval: false }
    }
}

// Type OIDs (from pg_type_d.h / catalog/pg_type.h)
pub mod type_oid {
    pub const BOOL: u32 = 16;
    pub const BYTEA: u32 = 17;
    pub const CHAR: u32 = 18;
    pub const NAME: u32 = 19;
    pub const INT8: u32 = 20;
    pub const INT2: u32 = 21;
    pub const INT4: u32 = 23;
    pub const TEXT: u32 = 25;
    pub const OID: u32 = 26;
    pub const FLOAT4: u32 = 700;
    pub const FLOAT8: u32 = 701;
    pub const ABSTIME: u32 = 702;
    pub const BPCHAR: u32 = 1042;
    pub const VARCHAR: u32 = 1043;
    pub const DATE: u32 = 1082;
    pub const TIME: u32 = 1083;
    pub const TIMESTAMP: u32 = 1114;
    pub const TIMESTAMPTZ: u32 = 1184;
    pub const INTERVAL: u32 = 1186;
    pub const NUMERIC: u32 = 1700;
    pub const XID: u32 = 28;
    pub const CID: u32 = 29;
    pub const TID: u32 = 27;
}

/// pg_database fixed-part column definitions.
/// From src/include/catalog/pg_database.h
/// We only need the fixed prefix to find `oid` and `datname`.
pub fn pg_database_cols() -> Vec<ColDef> {
    use type_oid::*;
    vec![
        ColDef::fixed("oid",            OID,   4, b'i', true),
        ColDef::fixed("datname",        NAME,  64, b'c', false),
        ColDef::fixed("datdba",         OID,   4, b'i', true),
        ColDef::fixed("encoding",       INT4,  4, b'i', true),
        ColDef::fixed("datlocprovider", CHAR,  1, b'c', true),
        ColDef::fixed("datistemplate",  BOOL,  1, b'c', true),
        ColDef::fixed("datallowconn",   BOOL,  1, b'c', true),
        ColDef::fixed("dathasloginevt", BOOL,  1, b'c', true),
        ColDef::fixed("datconnlimit",   INT4,  4, b'i', true),
        ColDef::fixed("datfrozenxid",   XID,   4, b'i', true),
        ColDef::fixed("datminmxid",     XID,   4, b'i', true),  // MultiXactId = u32
        ColDef::fixed("dattablespace",  OID,   4, b'i', true),
        // remaining fields are varlena (datcollate, datctype, datlocale, etc.)
        ColDef::varlena("datcollate",   TEXT),
        ColDef::varlena("datctype",     TEXT),
        ColDef::varlena("datlocale",    TEXT),
        ColDef::varlena("daticurules",  TEXT),
        ColDef::varlena("datcollversion", TEXT),
        ColDef::varlena("datacl",       TEXT),
    ]
}

/// pg_class fixed-part column definitions.
/// From src/include/catalog/pg_class.h
pub fn pg_class_cols() -> Vec<ColDef> {
    use type_oid::*;
    vec![
        ColDef::fixed("oid",            OID,   4, b'i', true),
        ColDef::fixed("relname",        NAME,  64, b'c', false),
        ColDef::fixed("relnamespace",   OID,   4, b'i', true),
        ColDef::fixed("reltype",        OID,   4, b'i', true),
        ColDef::fixed("reloftype",      OID,   4, b'i', true),
        ColDef::fixed("relowner",       OID,   4, b'i', true),
        ColDef::fixed("relam",          OID,   4, b'i', true),
        ColDef::fixed("relfilenode",    OID,   4, b'i', true),
        ColDef::fixed("reltablespace",  OID,   4, b'i', true),
        ColDef::fixed("relpages",       INT4,  4, b'i', true),
        ColDef::fixed("reltuples",      FLOAT4, 4, b'i', true),
        ColDef::fixed("relallvisible",  INT4,  4, b'i', true),
        ColDef::fixed("relallfrozen",   INT4,  4, b'i', true),
        ColDef::fixed("reltoastrelid",  OID,   4, b'i', true),
        ColDef::fixed("relhasindex",    BOOL,  1, b'c', true),
        ColDef::fixed("relisshared",    BOOL,  1, b'c', true),
        ColDef::fixed("relpersistence", CHAR,  1, b'c', true),
        ColDef::fixed("relkind",        CHAR,  1, b'c', true),
        ColDef::fixed("relnatts",       INT2,  2, b's', true),
        ColDef::fixed("relchecks",      INT2,  2, b's', true),
        ColDef::fixed("relhasrules",    BOOL,  1, b'c', true),
        ColDef::fixed("relhastriggers", BOOL,  1, b'c', true),
        ColDef::fixed("relhassubclass", BOOL,  1, b'c', true),
        ColDef::fixed("relrowsecurity", BOOL,  1, b'c', true),
        ColDef::fixed("relforcerowsecurity", BOOL, 1, b'c', true),
        ColDef::fixed("relispopulated", BOOL,  1, b'c', true),
        ColDef::fixed("relreplident",   CHAR,  1, b'c', true),
        ColDef::fixed("relispartition", BOOL,  1, b'c', true),
        ColDef::fixed("relrewrite",     OID,   4, b'i', true),
        ColDef::fixed("relfrozenxid",   XID,   4, b'i', true),
        ColDef::fixed("relminmxid",     XID,   4, b'i', true),
        // varlena fields follow
        ColDef::varlena("relacl",       TEXT),
        ColDef::varlena("reloptions",   TEXT),
        ColDef::varlena("relpartbound", TEXT),
    ]
}

/// pg_attribute fixed-part column definitions.
/// From src/include/catalog/pg_attribute.h
pub fn pg_attribute_cols() -> Vec<ColDef> {
    use type_oid::*;
    vec![
        ColDef::fixed("attrelid",       OID,   4, b'i', true),
        ColDef::fixed("attname",        NAME,  64, b'c', false),
        ColDef::fixed("atttypid",       OID,   4, b'i', true),
        ColDef::fixed("attlen",         INT2,  2, b's', true),
        ColDef::fixed("attnum",         INT2,  2, b's', true),
        ColDef::fixed("atttypmod",      INT4,  4, b'i', true),
        ColDef::fixed("attndims",       INT2,  2, b's', true),
        ColDef::fixed("attbyval",       BOOL,  1, b'c', true),
        ColDef::fixed("attalign",       CHAR,  1, b'c', true),
        ColDef::fixed("attstorage",     CHAR,  1, b'c', true),
        ColDef::fixed("attcompression", CHAR,  1, b'c', true),
        ColDef::fixed("attnotnull",     BOOL,  1, b'c', true),
        ColDef::fixed("atthasdef",      BOOL,  1, b'c', true),
        ColDef::fixed("atthasmissing",  BOOL,  1, b'c', true),
        ColDef::fixed("attidentity",    CHAR,  1, b'c', true),
        ColDef::fixed("attgenerated",   CHAR,  1, b'c', true),
        ColDef::fixed("attisdropped",   BOOL,  1, b'c', true),
        ColDef::fixed("attislocal",     BOOL,  1, b'c', true),
        ColDef::fixed("attinhcount",    INT2,  2, b's', true),
        ColDef::fixed("attcollation",   OID,   4, b'i', true),
        // varlena fields follow (attmissingval, attacl, attoptions, attfdwoptions, attstatstarget)
        ColDef::varlena("attmissingval", TEXT),
        ColDef::varlena("attacl",       TEXT),
        ColDef::varlena("attoptions",   TEXT),
        ColDef::varlena("attfdwoptions",TEXT),
        ColDef::varlena("attstatstarget", INT4),
    ]
}
