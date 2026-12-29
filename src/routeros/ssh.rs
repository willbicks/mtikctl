use std::{io, process::Output};

use openssh::{KnownHosts, Session};

use super::{command::Command, config::Scope};

async fn connect(target: &str) -> io::Result<Session> {
    if target.is_empty() || target.starts_with('-') || target.starts_with("ssh://") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected an SSH destination (user@host or SSH config alias)",
        ));
    }

    Session::connect(target, KnownHosts::Strict)
        .await
        .map_err(|error| io::Error::other(format!("connect to {target}: {error}")))
}

async fn run_command(session: &Session, target: &str, command: &str) -> io::Result<Output> {
    let output = session
        .raw_command(command)
        .output()
        .await
        .map_err(|error| io::Error::other(format!("run {command} on {target}: {error}")))?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(command_error(target, command, &output));
    }
    Ok(output)
}

fn command_error(target: &str, command: &str, output: &Output) -> io::Error {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut details = Vec::new();
    if !stdout.trim().is_empty() {
        details.push(format!("stdout: {}", stdout.trim()));
    }
    if !stderr.trim().is_empty() {
        details.push(format!("stderr: {}", stderr.trim()));
    }
    let details = if details.is_empty() {
        String::new()
    } else {
        format!(": {}", details.join("; "))
    };
    io::Error::other(format!(
        "{command} on {target} failed ({}){details}",
        output.status
    ))
}

pub async fn export_config(target: &str, scope: &Scope) -> io::Result<Vec<u8>> {
    let session = connect(target).await?;
    Ok(run_command(&session, target, &scope.export_command())
        .await?
        .stdout)
}

pub async fn exec_commands(target: &str, commands: &[Command]) -> io::Result<()> {
    let session = connect(target).await?;

    for command in commands {
        let command = command.to_string();
        let output = run_command(&session, target, &command).await?;
        if !output.stdout.is_empty() {
            return Err(command_error(target, &command, &output));
        }
    }

    Ok(())
}
