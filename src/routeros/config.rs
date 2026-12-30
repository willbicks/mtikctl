use std::{collections::BTreeMap, fmt, str::FromStr};

use serde::Serialize;

use super::{
    command::{self, QualifiedCommand},
    export_parser::{self, ParseError, StatementLocation, scan},
    menu::MenuPath,
};

/// A parsed RouterOS configuration export, grouped by menu.
#[derive(Debug, Default)]
pub struct Config {
    /// Menus keyed by normalized paths such as `/ip/firewall/filter`.
    /// Entries within a menu stay in source order; a header alone creates an empty menu.
    pub menus: BTreeMap<MenuPath, Vec<ExportEntry>>,
}

impl Config {
    /// Parses export-style menu headers and `add` and `set` commands, not arbitrary scripts.
    pub fn parse(input: &str) -> Result<Self, ParseError> {
        export_parser::parse(input)
    }
}

/// A single `add` or `set` entry from the export. Entries targeting the same
/// item are not merged.
#[derive(Debug, Serialize)]
pub struct ExportEntry {
    /// The 1-based physical line where the command starts, before joining continuations.
    pub line: usize,
    /// The command verb, selector, and property arguments.
    pub body: command::Body,
}

impl ExportEntry {
    /// Builds an absolute command using the menu containing this export record.
    pub fn to_command(&self, path: &MenuPath) -> QualifiedCommand {
        QualifiedCommand {
            path: path.clone(),
            body: self.body.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Scope {
    Full,
    Menu(MenuPath),
}

impl FromStr for Scope {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value == "full" {
            return Ok(Self::Full);
        }
        if !value.contains('.')
            && let Ok(path) = value.parse()
        {
            return Ok(Self::Menu(path));
        }
        Err("expected 'full' or a RouterOS menu path such as ip/firewall".into())
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.path() {
            Some(path) => path.fmt(f),
            None => f.write_str("full"),
        }
    }
}

impl Scope {
    pub fn path(&self) -> Option<&MenuPath> {
        match self {
            Self::Full => None,
            Self::Menu(path) => Some(path),
        }
    }

    /// Generate a RouterOS command for exporting this scope.
    pub(super) fn export_command(&self, verbose: bool) -> QualifiedCommand {
        let mut args = command::Properties::new();
        if verbose {
            args.insert("verbose".into(), command::Property::Flag);
        }
        QualifiedCommand {
            path: match self {
                Self::Full => MenuPath::root(),
                Self::Menu(path) => path.clone(),
            },
            body: command::Body {
                cmd: command::Kind::Export,
                args,
            },
        }
    }

    /// Keep the file header and statements under this scope, without rewriting source bytes.
    pub fn filter(&self, export: &str) -> String {
        let Self::Menu(path) = self else {
            return export.to_owned();
        };

        let mut result = String::new();
        let mut in_scope = true; // Preserve the file header before the first menu.
        for statement in scan(export) {
            let keep = match statement.location() {
                StatementLocation::Menu(menu) => {
                    in_scope = menu.starts_with(path);
                    in_scope
                }
                StatementLocation::Absolute(menu) => menu.starts_with(path),
                StatementLocation::Relative => in_scope,
                StatementLocation::InvalidAbsolute => false,
            };
            if keep {
                result.push_str(&export[statement.range]);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::Scope;

    #[test]
    fn serializes_export_entries() {
        let config = super::Config::parse("/ip dns\nset servers=1.1.1.1\n").unwrap();
        let entry = &config.menus[&"/ip/dns".parse().unwrap()][0];
        assert_eq!(
            serde_json::to_value(entry).unwrap(),
            serde_json::json!({
                "line": 2,
                "body": {
                    "cmd": {"set": "singleton"},
                    "args": {"servers": {"value": "1.1.1.1"}}
                }
            })
        );
    }

    #[test]
    fn scopes_and_commands() {
        let full: Scope = "full".parse().unwrap();
        assert_eq!(full.export_command(false).to_string(), "/export");
        assert_eq!(full.export_command(true).to_string(), "/export verbose");
        for path in ["ip/firewall", "/ip/firewall"] {
            let scope: Scope = path.parse().unwrap();
            assert_eq!(scope.path(), Some(&"/ip/firewall".parse().unwrap()));
            assert_eq!(scope.to_string(), "/ip/firewall");
            assert_eq!(
                scope.export_command(false).to_string(),
                "/ip/firewall/export"
            );
            assert_eq!(
                scope.export_command(true).to_string(),
                "/ip/firewall/export verbose"
            );
        }
        for path in ["", "/", "//ip", "ip/", "ip;reboot", "ip firewall", "../ip"] {
            assert!(path.parse::<Scope>().is_err(), "{path}");
        }
    }

    #[test]
    fn absolute_commands_do_not_change_the_current_menu() {
        let scope: Scope = "ip/service".parse().unwrap();
        let export = r#"/ip service
/ip dns set servers=1.1.1.1
set www disabled=yes
/ip dns
/ip/service/print where name~"www"
/ip/service/set ssh disabled=yes
set servers=8.8.8.8
"#;
        let expected = r#"/ip service
set www disabled=yes
/ip/service/print where name~"www"
/ip/service/set ssh disabled=yes
"#;
        assert_eq!(scope.filter(export), expected);
    }

    #[test]
    fn preserves_original_bytes_without_parsing_command_bodies() {
        let scope: Scope = "ip/service".parse().unwrap();
        let selected = "\t/ip service # menu\r\n\x20add name=www comment=\"café\\\r\n\
            /ip dns # quoted continuation\"\r\nunknown field=é";
        let export =
            format!("# header\r\n/ip dns\r\n# trailing backslash in comment \\\r\n{selected}");
        let expected = format!("# header\r\n{selected}");
        assert_eq!(scope.filter(&export), expected);
    }

    #[test]
    fn filters_full_and_partial_exports() {
        let scope: Scope = "ip/firewall".parse().unwrap();
        let export = r"# header
# router
/ip address
add address=1
# other
/ip firewall filter
# keep
add comment=\
/ip not-a-header
/ip firewall nat
add chain=srcnat
/ip firewall-extra
# discard
";
        let expected = r"# header
# router
/ip firewall filter
# keep
add comment=\
/ip not-a-header
/ip firewall nat
add chain=srcnat
";
        assert_eq!(scope.filter(export), expected);
        assert_eq!(scope.filter(expected), expected);
        assert_eq!("full".parse::<Scope>().unwrap().filter(export), export);
    }
}
