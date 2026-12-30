use std::{io, process::Output};

use openssh::{KnownHosts, Session};

use super::{
    command::QualifiedCommand,
    config::Scope,
    menu::{InspectNode, InspectResult, MenuPath},
};

/// Wrapper around an SSH session that provides methods for performing RouterOS commands.
pub struct Connection {
    target: String,
    session: Session,
}

impl Connection {
    /// Establish a new SSH connection to the specified target.
    pub async fn connect(target: &str) -> io::Result<Self> {
        if target.is_empty() || target.starts_with('-') || target.contains('/') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected an SSH destination (user@host or SSH config alias)",
            ));
        }

        let session = Session::connect(target, KnownHosts::Strict)
            .await
            .map_err(|error| io::Error::other(format!("connect to {target}: {error}")))?;
        Ok(Self {
            target: target.to_owned(),
            session,
        })
    }

    async fn run(&self, command: &str) -> io::Result<Output> {
        let output = self
            .session
            .raw_command(command)
            .output()
            .await
            .map_err(|error| {
                io::Error::other(format!("run {command} on {}: {error}", self.target))
            })?;
        if !output.status.success() || !output.stderr.is_empty() {
            return Err(command_error(&self.target, command, &output));
        }
        Ok(output)
    }

    /// Export the running config from target, scoped, with optional verbose export (includes
    /// defaults).
    pub async fn export_config(&self, scope: &Scope, verbose: bool) -> io::Result<Vec<u8>> {
        let command = scope.export_command(verbose).to_string();
        Ok(self.run(&command).await?.stdout)
    }

    /// Execute a [`QualifiedCommand`] against the target.
    pub async fn execute(&self, command: &QualifiedCommand) -> io::Result<()> {
        let command = command.to_string();
        let output = self.run(&command).await?;
        if !output.stdout.is_empty() {
            return Err(command_error(&self.target, &command, &output));
        }
        Ok(())
    }

    /// Inspect a menu and look up the arguments of all its immediate commands.
    pub async fn inspect(&self, path: &MenuPath) -> io::Result<InspectResult> {
        let mut result = self.inspect_node(path).await?;

        if matches!(result.node, InspectNode::Command { .. }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("inspect {path}: expected a menu, not a command"),
            ));
        }

        for child in &mut result.children {
            let InspectNode::Command { name, args } = child else {
                continue;
            };

            let child_path = path
                .append(name)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

            match self.inspect_node(&child_path).await?.node {
                InspectNode::Command {
                    name: found,
                    args: found_args,
                } if found == *name => {
                    *args = found_args;
                }
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(
                            "inspect {child_path} on {}: expected command {name}",
                            self.target
                        ),
                    ));
                }
            }
        }

        Ok(result)
    }

    async fn inspect_node(&self, path: &MenuPath) -> io::Result<InspectResult> {
        let command = format!(
            "/console/inspect path={} request=self without-paging",
            path.components().join(",")
        );
        let stdout = self.run(&command).await?.stdout;
        let result = std::str::from_utf8(&stdout)
            .map_err(|_| "output is not UTF-8")
            .and_then(parse_inspect);
        result.map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("inspect {path} on {}: {error}", self.target),
            )
        })
    }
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

fn parse_inspect(output: &str) -> Result<InspectResult, &'static str> {
    let mut rows = output.lines().map(str::trim).filter(|line| {
        !line.is_empty() && !line.starts_with("Columns:") && !line.starts_with("TYPE ")
    });
    fn parse_row<'a>(
        line: &'a str,
        expected_type: &str,
    ) -> Result<(&'a str, &'a str), &'static str> {
        let mut columns = line.split_whitespace();
        let (Some(row_type), Some(name), Some(kind), None) = (
            columns.next(),
            columns.next(),
            columns.next(),
            columns.next(),
        ) else {
            return Err("invalid inspect row");
        };
        if row_type != expected_type {
            return Err("expected one self row followed by child rows");
        }
        Ok((name, kind))
    }

    let parse_node = |name: &str, kind: &str| match kind {
        "path" => Ok(InspectNode::Path(name.into())),
        "dir" => Ok(InspectNode::Directory(name.into())),
        "cmd" => Ok(InspectNode::Command {
            name: name.into(),
            args: Vec::new(),
        }),
        "arg" => Err("arguments are only supported as children of a command"),
        _ => Err("unknown inspect node type"),
    };

    let (name, kind) = parse_row(rows.next().ok_or("missing inspect self row")?, "self")?;
    let mut node = parse_node(name, kind)?;
    let mut children = Vec::new();
    for line in rows {
        let (name, kind) = parse_row(line, "child")?;
        if let InspectNode::Command { args, .. } = &mut node {
            if kind != "arg" {
                return Err("expected an argument under a command");
            }
            args.push(name.into());
        } else {
            children.push(parse_node(name, kind)?);
        }
    }
    Ok(InspectResult { node, children })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_parses_children_and_detects_move_commands() {
        let has_cmd = |result: &InspectResult, name: &str| {
            result.children.iter().any(|child| {
                matches!(child, InspectNode::Command { name: command, .. } if command == name)
            })
        };
        let firewall = parse_inspect(
            "Columns: TYPE, NAME, NODE-TYPE\r\n\
             TYPE   NAME          NODE-TYPE\r\n\
             self   firewall      dir\r\n\
             child  address-list  dir\r\n\
             child  export        cmd\r\n\
             child  filter        dir\r\n",
        )
        .unwrap();
        assert_eq!(firewall.node, InspectNode::Directory("firewall".into()));
        assert_eq!(
            firewall.children[0],
            InspectNode::Directory("address-list".into())
        );
        assert!(has_cmd(&firewall, "export"));
        assert!(!has_cmd(&firewall, "filter"));

        let address_list = parse_inspect("self address-list dir\nchild remove cmd\n").unwrap();
        assert!(!has_cmd(&address_list, "move"));

        let filter = parse_inspect("self filter dir\nchild move cmd\nchild unset cmd\n").unwrap();
        assert!(has_cmd(&filter, "move"));
    }

    #[test]
    fn inspect_parses_command_arguments() {
        let set = parse_inspect("self set cmd\nchild name arg\nchild numbers arg\n").unwrap();
        assert_eq!(
            set.node,
            InspectNode::Command {
                name: "set".into(),
                args: vec!["name".into(), "numbers".into()],
            }
        );
        assert!(set.children.is_empty());
    }

    #[test]
    fn inspect_rejects_invalid_output() {
        for output in [
            "",
            "no such command or directory",
            "child move cmd\n",
            "self filter dir\nchild move\n",
            "self filter dir\nself move cmd\n",
            "self set cmd\nchild other cmd\n",
            "self numbers arg\n",
            "self ethernet dir\nchild numbers arg\n",
            "self interface path\nchild numbers arg\n",
        ] {
            assert!(parse_inspect(output).is_err(), "{output:?}");
        }
    }
}
