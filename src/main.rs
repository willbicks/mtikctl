use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use diffy::{DiffOptions, PatchFormatter};
use mtikctl::routeros::{config::Scope, ssh::Connection};

#[derive(Parser)]
#[command(version, about = "Manage RouterOS configurations remotely")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Export a device configuration or menu
    Get {
        /// Menu path (with or without a leading slash), or 'full'
        scope: Scope,
        /// SSH destination (user@host or SSH config alias)
        target: String,
        /// Write to this file instead of stdout
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Compare a live export against a local file
    Diff {
        /// Menu path (with or without a leading slash), or 'full'
        scope: Scope,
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
        Command::Get {
            scope,
            target,
            output,
        } => get(&target, &scope, output).await.map(|()| false),
        Command::Diff {
            scope,
            target,
            file,
        } => diff(&target, &scope, file).await,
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

async fn get(target: &str, scope: &Scope, output: Option<PathBuf>) -> io::Result<()> {
    let export = Connection::connect(target)
        .await?
        .export_config(scope, false)
        .await?;
    if let Some(path) = output {
        fs::write(&path, export)
            .map_err(|error| io::Error::other(format!("write {}: {error}", path.display())))?;
    } else {
        io::stdout().lock().write_all(&export)?;
    }
    Ok(())
}

async fn diff(target: &str, scope: &Scope, file: PathBuf) -> io::Result<bool> {
    let local = scope.filter(&read_export(&file)?);
    let live = export_text(target, scope).await?;
    write_diff(live.as_bytes(), local.as_bytes(), io::stdout().lock())
}

fn read_export(path: &Path) -> io::Result<String> {
    fs::read_to_string(path)
        .map_err(|error| io::Error::new(error.kind(), format!("read {}: {error}", path.display())))
}

async fn export_text(target: &str, scope: &Scope) -> io::Result<String> {
    let export = Connection::connect(target)
        .await?
        .export_config(scope, false)
        .await?;
    String::from_utf8(export).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("export from {target}: {error}"),
        )
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
