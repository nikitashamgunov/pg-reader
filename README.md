# pg-reader

A command-line tool written in Rust that reads PostgreSQL table data directly from the data directory — no running server required.

It parses the raw heap files, resolves catalog metadata, decompresses TOAST values, and prints rows in a human-readable table or CSV format.

## Features

- Reads heap pages directly from `PGDATA` without a running PostgreSQL instance
- Resolves table and column metadata from `pg_class` and `pg_attribute`
- Handles all common PostgreSQL types (int, text, bool, float, date, timestamp, etc.)
- Decompresses inline pglz-compressed varlena values
- Fetches and reconstructs out-of-line TOAST values (with pglz decompression)
- Supports multi-segment relation files (> 1 GB tables)
- Table and CSV output formats

## Usage

```
pg-reader --data-dir <PGDATA> --table <table>
```

### Options

| Flag | Description | Default |
|------|-------------|---------|
| `-d`, `--data-dir` | Path to PostgreSQL data directory (PGDATA) | required |
| `-t`, `--table` | Table name to read | required |
| `-D`, `--database` | Database name | `postgres` |
| `-s`, `--schema` | Schema name | `public` |
| `-f`, `--format` | Output format: `table` or `csv` | `table` |
| `--include-dead` | Include dead (deleted) tuples | false |

### Examples

```bash
# Read a user table
pg-reader --data-dir /var/lib/postgresql/data --table employees

# Read a system catalog
pg-reader --data-dir /var/lib/postgresql/data --table pg_database --schema pg_catalog

# CSV output
pg-reader --data-dir /var/lib/postgresql/data --table orders --format csv > orders.csv

# Different database
pg-reader --data-dir /var/lib/postgresql/data --table products --database myapp
```

## Build

```bash
cargo build --release
```

Requires Rust 1.70+. No external C dependencies.

## How It Works

### Catalog lookup

On startup, pg-reader reads the binary `pg_filenode.map` files to locate the system catalog heap files, then scans `pg_database`, `pg_class`, and `pg_attribute` to find the target table's filenode and column layout — exactly as PostgreSQL does internally, but without shared memory or a backend process.

### Page and tuple parsing

PostgreSQL stores table data in 8 KB pages. Each page has a header with a line pointer array; each line pointer points to a heap tuple within the page. pg-reader parses the `HeapTupleHeader` to check tuple visibility (live vs. dead) and locate the attribute data, then walks the attributes using the same `nocachegetattr` algorithm as PostgreSQL.

### Varlena and TOAST

Variable-length values (text, bytea, etc.) use PostgreSQL's varlena format:

- **1-byte header** — short inline values (≤ 126 bytes)
- **4-byte header, uncompressed** — inline values up to 1 GB
- **4-byte header, compressed** — inline pglz or lz4 compressed data
- **TOAST pointer** — out-of-line storage in a separate `pg_toast_<oid>` table

For compressed inline values, pg-reader decompresses using a built-in pglz implementation. For out-of-line TOAST, it locates the TOAST relation via `pg_class`, scans all chunk rows matching the value OID, reassembles them in sequence order, and decompresses if needed.

## Limitations

- **lz4 compression** is not yet supported (pglz is the default and most common)
- **Tuple visibility** uses a heuristic (checks `t_xmax` flags) rather than a full MVCC snapshot — results may include recently-deleted rows if VACUUM has not run
- **Tablespaces** other than the default are not supported
- Read-only; no write support
