use std::io;

use openssh::{KnownHosts, Session};

pub async fn export_config(target: &str) -> io::Result<Vec<u8>> {
    if target.is_empty() || target.starts_with('-') || target.starts_with("ssh://") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected an SSH destination (user@host or SSH config alias)",
        ));
    }

    let session = Session::connect(target, KnownHosts::Strict)
        .await
        .map_err(|error| io::Error::other(format!("connect to {target}: {error}")))?;
    let output = session
        .command("/export")
        .output()
        .await
        .map_err(|error| io::Error::other(format!("run /export on {target}: {error}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "/export on {target} failed ({}): {}",
            output.status,
            stderr.trim()
        )));
    }
    Ok(output.stdout)
}
