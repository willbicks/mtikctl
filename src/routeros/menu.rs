use std::{fmt, str::FromStr};

use serde::{Serialize, Serializer};

/// A RouterOS menu path, ordered lexicographically by component.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MenuPath(Vec<String>);

/// How a data-bearing menu presents its configuration or state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuResourceKind {
    Singleton,
    /// A collection whose row order does not matter.
    Collection,
    OrderedCollection,
}

impl MenuPath {
    /// The root menu, used for commands that apply to the entire router.
    pub(super) fn root() -> Self {
        Self(Vec::new())
    }

    /// Construct a path from the nonempty list of components validated by the export parser.
    pub(super) fn from_parsed_parts(parts: Vec<String>) -> Self {
        Self(parts)
    }

    pub(super) fn components(&self) -> &[String] {
        &self.0
    }

    /// Return a new path with one validated component appended.
    pub fn append(&self, component: &str) -> Result<Self, &'static str> {
        if !Self::valid_component(component) {
            return Err("expected a single RouterOS path component");
        }
        let mut path = self.clone();
        path.0.push(component.to_owned());
        Ok(path)
    }

    /// Whether this is the same menu as `prefix` or one of its submenus.
    pub fn starts_with(&self, prefix: &Self) -> bool {
        self.0.starts_with(&prefix.0)
    }

    pub(super) fn valid_component(component: &str) -> bool {
        !matches!(component, "" | "." | "..")
            && component
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    }
}

impl FromStr for MenuPath {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let parts = value.strip_prefix('/').unwrap_or(value).split('/');
        let mut path = Vec::new();
        for part in parts {
            if !Self::valid_component(part) {
                return Err("expected a RouterOS menu path such as /ip/firewall");
            }
            path.push(part.to_owned());
        }
        Ok(Self(path))
    }
}

impl Serialize for MenuPath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl fmt::Display for MenuPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for part in &self.0 {
            write!(f, "/{part}")?;
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum InspectNode {
    Path(String),
    Directory(String),
    Command { name: String, args: Vec<String> },
}

/// The addressed node and its immediate children. Command arguments live on the command node.
#[derive(Debug, PartialEq, Eq)]
pub struct InspectResult {
    pub node: InspectNode,
    pub children: Vec<InspectNode>,
}

impl InspectResult {
    /// Infer a menu's data shape from its `get` arguments and use `move` as a
    /// proxy for meaningful row order. Returns `None` for containers or when
    /// the inspection does not give a clear signal.
    pub fn menu_kind(&self) -> Option<MenuResourceKind> {
        if matches!(self.node, InspectNode::Command { .. }) {
            return None;
        }

        let command_args = |command: &str| {
            self.children.iter().find_map(|child| match child {
                InspectNode::Command { name, args } if name == command => Some(args.as_slice()),
                _ => None,
            })
        };
        let get = command_args("get")?;
        let can_move = command_args("move").is_some();
        if get.iter().any(|arg| arg == "number") {
            return Some(if can_move {
                MenuResourceKind::OrderedCollection
            } else {
                MenuResourceKind::Collection
            });
        }

        let has_row_commands = can_move
            || command_args("find").is_some()
            || command_args("set").is_some_and(|args| args.iter().any(|arg| arg == "numbers"));
        (get.iter().any(|arg| arg == "value-name") && !has_row_commands)
            .then_some(MenuResourceKind::Singleton)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_one_validated_component() {
        let menu: MenuPath = "/interface/ethernet".parse().unwrap();
        assert_eq!(
            menu.append("reset-mac-address").unwrap(),
            "/interface/ethernet/reset-mac-address".parse().unwrap()
        );
        assert_eq!(menu.to_string(), "/interface/ethernet");
        for component in [
            "",
            ".",
            "..",
            "/set",
            "set/name",
            "set name",
            "set;print",
            "é",
        ] {
            assert!(menu.append(component).is_err(), "{component:?}");
        }
    }

    #[test]
    fn infers_menu_kind_from_get_and_move() {
        let classify = |name: &str, commands: &[(&str, &[&str])]| {
            InspectResult {
                node: InspectNode::Directory(name.into()),
                children: commands
                    .iter()
                    .map(|(name, args)| InspectNode::Command {
                        name: (*name).into(),
                        args: args.iter().map(|arg| (*arg).into()).collect(),
                    })
                    .collect(),
            }
            .menu_kind()
        };

        assert_eq!(
            classify("identity", &[("get", &["value-name"]), ("set", &["name"])]),
            Some(MenuResourceKind::Singleton)
        );
        assert_eq!(
            classify(
                "connection",
                &[("get", &["number", "value-name"]), ("find", &[])]
            ),
            Some(MenuResourceKind::Collection)
        );
        assert_eq!(
            classify(
                "filter",
                &[("get", &["number", "value-name"]), ("move", &["numbers"])]
            ),
            Some(MenuResourceKind::OrderedCollection)
        );
        assert_eq!(classify("firewall", &[("export", &[])]), None);
        assert_eq!(classify("unknown", &[("get", &[])]), None);
        assert_eq!(
            classify("ambiguous", &[("get", &["value-name"]), ("find", &[])]),
            None
        );
    }
}
