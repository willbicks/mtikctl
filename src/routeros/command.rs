//! Structured RouterOS commands shared by the export parser and planner.

use std::{collections::BTreeMap, fmt};

use serde::Serialize;

use super::menu::MenuPath;

/// A command and its arguments, independent of its menu path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Body {
    pub cmd: Kind,
    pub args: Properties,
}

/// An absolute RouterOS command.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct QualifiedCommand {
    pub path: MenuPath,
    pub body: Body,
}

/// The kinds of configuration commands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Adds a new item to the menu.
    Add,
    /// Updates settings in the menu or on its selected items.
    Set(Selector),
    /// Removes the items selected by the selector.
    Remove(Selector),
    /// Exports configuration from a menu.
    Export,
}

/// How a command specifies the items it acts on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Selector {
    /// No explicit item selector, as in `/system identity set name=router`.
    Singleton,
    /// A positional item name or number, stored as text without resolving it.
    Item(String),
    /// A `[find ...]` query. The parser supports only `name=value` filters here.
    Find(Properties),
    /// A `[find ...]` query that must match exactly one item. Display wraps the command
    /// in a script that errors out before running it when the match count differs.
    FindOne(Properties),
}

/// Property arguments keyed by RouterOS identifier. The parser rejects duplicate names.
pub type Properties = BTreeMap<String, Property>;

/// The form in which a property is specified in the export.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    /// An explicit `name=value` assignment. The value is decoded text and may be empty.
    Value(String),
    /// A typed boolean rendered as an unquoted `yes` or `no`.
    Boolean(bool),
    /// A bare property name, such as `fib`.
    Flag,
    /// An explicit `!name`, distinct from omitting the property.
    Unset,
}

impl fmt::Display for QualifiedCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (verb, selector) = match &self.body.cmd {
            Kind::Add => ("add", None),
            Kind::Set(selector) => ("set", Some(selector)),
            Kind::Remove(selector) => ("remove", Some(selector)),
            Kind::Export => ("export", None),
        };
        let path = &self.path;

        if let Some(Selector::FindOne(filters)) = selector {
            write!(f, "{{ :local ids [{path}/find where ")?;
            for (i, (name, value)) in filters.iter().enumerate() {
                if i > 0 {
                    f.write_str(" and ")?;
                }
                write_property(f, name, value)?;
            }
            f.write_str(
                "]; :if ([:len $ids] != 1) do={ :error \"expected one matching item\" }; ",
            )?;
        }
        write!(f, "{path}/{verb}")?;

        match selector {
            None | Some(Selector::Singleton) => {}
            Some(Selector::Item(item)) => {
                f.write_str(" ")?;
                let number = !item.is_empty() && item.bytes().all(|b| b.is_ascii_digit());
                let id = item
                    .strip_prefix('*')
                    .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit()));
                if number || id {
                    f.write_str(item)?;
                } else {
                    write_literal(f, item)?;
                }
            }
            Some(Selector::Find(filters)) => {
                f.write_str(" [find")?;
                write_properties(f, filters)?;
                f.write_str("]")?;
            }
            Some(Selector::FindOne(_)) => f.write_str(" $ids")?,
        }

        write_properties(f, &self.body.args)?;
        if matches!(selector, Some(Selector::FindOne(_))) {
            f.write_str(" }")?;
        }

        Ok(())
    }
}

fn write_properties(f: &mut fmt::Formatter<'_>, properties: &Properties) -> fmt::Result {
    for (name, value) in properties {
        f.write_str(" ")?;
        write_property(f, name, value)?;
    }
    Ok(())
}

fn write_property(f: &mut fmt::Formatter<'_>, name: &str, value: &Property) -> fmt::Result {
    match value {
        Property::Value(value) => {
            write!(f, "{name}=")?;
            write_literal(f, value)
        }
        Property::Boolean(value) => write!(f, "{name}={}", if *value { "yes" } else { "no" }),
        Property::Flag => f.write_str(name),
        Property::Unset => write!(f, "!{name}"),
    }
}

fn write_literal(f: &mut fmt::Formatter<'_>, value: &str) -> fmt::Result {
    use fmt::Write;

    f.write_char('"')?;
    for b in value.bytes() {
        match b {
            b'"' | b'\\' | b'$' => {
                f.write_char('\\')?;
                f.write_char(char::from(b))?;
            }
            b' '..=b'~' if b != b'?' => f.write_char(char::from(b))?,
            _ => write!(f, "\\{b:02X}")?,
        }
    }
    f.write_char('"')
}
