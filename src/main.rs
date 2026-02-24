mod error;
mod page;
mod tuple;
mod varlena;
mod relmapper;
mod relation;
mod datum;
mod pglz;
mod toast;
mod types;
mod catalog;

use std::path::PathBuf;
use anyhow::{Context, Result};
use clap::Parser;

use catalog::CatalogReader;
use catalog::defs::PG_PUBLIC_NAMESPACE;
use datum::{deform_tuple, Datum};
use page::{read_line_pointers, get_tuple_bytes, RawPage};
use relation::RelationReader;
use tuple::TupleHeader;
use types::{format_datum, ToastFetcher};

#[derive(Parser)]
#[command(
    name = "pg-reader",
    about = "Read PostgreSQL table data directly from the data directory (no running server required)"
)]
struct Cli {
    /// Path to the PostgreSQL data directory (PGDATA)
    #[arg(short, long)]
    data_dir: PathBuf,

    /// Table name to read
    #[arg(short, long)]
    table: String,

    /// Database name
    #[arg(short = 'D', long, default_value = "postgres")]
    database: String,

    /// Schema name
    #[arg(short, long, default_value = "public")]
    schema: String,

    /// Output format: table, csv
    #[arg(short, long, default_value = "table")]
    format: String,

    /// Include dead (deleted) tuples in output
    #[arg(long, default_value_t = false)]
    include_dead: bool,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    let catalog = CatalogReader::new(&cli.data_dir);

    // Step 1: find database OID
    let db_oid = catalog
        .find_database_oid(&cli.database)
        .with_context(|| format!("Looking up database '{}'", cli.database))?;

    eprintln!("Database '{}' has OID {}", cli.database, db_oid);

    // Step 2: find table in pg_class
    let schema_oid = if cli.schema == "public" {
        Some(PG_PUBLIC_NAMESPACE)
    } else if cli.schema == "pg_catalog" {
        Some(catalog::defs::PG_CATALOG_NAMESPACE)
    } else {
        None // will accept any schema
    };

    let (table_oid, filenode, _relnatts, relnamespace, relisshared, _reltoastrelid) = catalog
        .find_table(db_oid, &cli.table, schema_oid)
        .with_context(|| format!("Looking up table '{}' in pg_class", cli.table))?;

    eprintln!(
        "Table '{}' (ns={}) has OID={}, filenode={}, shared={}",
        cli.table, relnamespace, table_oid, filenode, relisshared
    );

    // Step 3: load column descriptors from pg_attribute
    let columns = catalog
        .load_columns(db_oid, table_oid)
        .with_context(|| format!("Loading columns for table OID {}", table_oid))?;

    eprintln!("Found {} columns", columns.len());

    // Build ColDef list for datum scanning
    let col_defs: Vec<catalog::defs::ColDef> = columns
        .iter()
        .map(|c| c.to_col_def())
        .collect();

    // Step 4: scan relation pages and print tuples
    let col_names: Vec<&str> = columns.iter().map(|c| c.attname.as_str()).collect();

    match cli.format.as_str() {
        "csv" => print_csv_header(&col_names),
        _ => print_table_header(&col_names),
    }

    let toast_fetcher = ToastFetcher { data_dir: &cli.data_dir, db_oid };

    let mut row_count = 0u64;
    let mut reader = if relisshared {
        RelationReader::new_with_path(cli.data_dir.join("global"), filenode)
    } else {
        RelationReader::new(&cli.data_dir, db_oid, filenode)
    };

    loop {
        let page: RawPage = match reader.next_page()? {
            Some(p) => p,
            None => break,
        };

        let items = read_line_pointers(&page);
        for item in &items {
            if let Some(tuple_bytes) = get_tuple_bytes(&page, item) {
                if let Some(hdr) = TupleHeader::parse(tuple_bytes) {
                    if !cli.include_dead && !hdr.is_live() {
                        continue;
                    }

                    let datums = deform_tuple(tuple_bytes, &hdr, &col_defs);

                    let values: Vec<String> = columns
                        .iter()
                        .enumerate()
                        .map(|(i, col)| {
                            let d = datums.get(i).unwrap_or(&Datum::Null);
                            format_datum(d, col.atttypid, col.atttypmod, Some(&toast_fetcher))
                        })
                        .collect();

                    match cli.format.as_str() {
                        "csv" => print_csv_row(&values),
                        _ => print_table_row(&values),
                    }
                    row_count += 1;
                }
            }
        }
    }

    if cli.format.as_str() == "table" {
        println!("({} rows)", row_count);
    }

    Ok(())
}

fn print_table_header(cols: &[&str]) {
    let row: Vec<String> = cols.iter().map(|c| format!("{:>20}", c)).collect();
    println!("{}", row.join(" | "));
    let sep: Vec<String> = cols.iter().map(|_| "-".repeat(20)).collect();
    println!("{}", sep.join("-+-"));
}

fn print_table_row(values: &[String]) {
    let row: Vec<String> = values.iter().map(|v| {
        // Truncate long values for display
        let s = if v.chars().count() > 20 {
            let truncated: String = v.chars().take(19).collect();
            format!("{}…", truncated)
        } else {
            v.clone()
        };
        format!("{:>20}", s)
    }).collect();
    println!("{}", row.join(" | "));
}

fn print_csv_header(cols: &[&str]) {
    println!("{}", cols.join(","));
}

fn print_csv_row(values: &[String]) {
    let row: Vec<String> = values.iter().map(|v| {
        if v.contains(',') || v.contains('"') || v.contains('\n') {
            format!("\"{}\"", v.replace('"', "\"\""))
        } else {
            v.clone()
        }
    }).collect();
    println!("{}", row.join(","));
}
