mod routeros;

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use diffy::{DiffOptions, PatchFormatter};

#[derive(Parser)]
#[command(version, about = "Manage RouterOS configurations remotely")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Export the whole device configuration
    Get {
        /// SSH destination (user@host or SSH config alias)
        target: String,
        /// Write to this file instead of stdout
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Compare a live export against a local file
    Diff {
        /// SSH destination (user@host or SSH config alias)
        target: String,
        /// Local RouterOS export to compare
        #[arg(short, long)]
        file: PathBuf,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Get { target, output } => get(&target, output).await.map(|()| false),
        Command::Diff { target, file } => diff(&target, file).await,
    };

    match result {
        Ok(true) => ExitCode::from(1),
        Ok(false) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mtikctl: {error}");
            ExitCode::from(2)
        }
    }
}

async fn get(target: &str, output: Option<PathBuf>) -> io::Result<()> {
    let export = routeros::export_config(target).await?;
    if let Some(path) = output {
        fs::write(&path, export)
            .map_err(|error| io::Error::other(format!("write {}: {error}", path.display())))?;
    } else {
        io::stdout().lock().write_all(&export)?;
    }
    Ok(())
}

async fn diff(target: &str, file: PathBuf) -> io::Result<bool> {
    let local = fs::read(&file)
        .map_err(|error| io::Error::other(format!("read {}: {error}", file.display())))?;
    let live = routeros::export_config(target).await?;
    write_diff(&live, &local, io::stdout().lock())
}

fn write_diff(live: &[u8], local: &[u8], output: impl Write) -> io::Result<bool> {
    if live == local {
        return Ok(false);
    }

    let patch = DiffOptions::new()
        .set_original_filename("live")
        .set_modified_filename("local")
        .create_patch_bytes(live, local);
    PatchFormatter::new()
        .suppress_blank_empty(false)
        .write_patch_into(&patch, output)?;
    Ok(true)
}
