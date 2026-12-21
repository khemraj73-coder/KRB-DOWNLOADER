use anyhow::{Context, Result, bail};
use krb_downloader::legacy_import::import_python_data;
use std::path::PathBuf;

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let source = args
        .next()
        .map(PathBuf::from)
        .context("Usage: krb-import-python <PYTHON_DATA_DIRECTORY> <RUST_HISTORY_DATABASE>")?;
    let target = args
        .next()
        .map(PathBuf::from)
        .context("Usage: krb-import-python <PYTHON_DATA_DIRECTORY> <RUST_HISTORY_DATABASE>")?;
    if args.next().is_some() {
        bail!("Expected exactly two arguments: Python data directory and Rust database path");
    }

    let report = import_python_data(&source, &target)?;
    println!("Backup created at: {}", report.backup_directory.display());
    if report.already_imported {
        println!("This exact source snapshot was already imported; no rows were duplicated.");
    } else {
        println!("Settings imported: {}", report.settings_imported);
        println!("History rows imported: {}", report.history_imported);
        println!(
            "Sensitive URL rows skipped: {}",
            report.sensitive_rows_skipped
        );
        println!("Original Python data was left unchanged.");
    }
    Ok(())
}
