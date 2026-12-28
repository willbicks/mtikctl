//! Structured RouterOS command arguments shared by configuration records.

use std::collections::BTreeMap;

/// The kinds of configuration commands supported by the export parser.
#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    /// Adds a new item to the menu.
    Add,
    /// Updates settings in the menu or on its selected items.
    Set(Selector),
}

/// How a `set` command specifies what it modifies.
#[derive(Debug, PartialEq, Eq)]
pub enum Selector {
    /// No explicit item selector, as in `/system identity set name=router`.
    Singleton,
    /// A positional item name or number, stored as text without resolving it.
    Item(String),
    /// A `[find ...]` query. The parser supports only `name=value` filters here.
    Find(Properties),
}

/// Property arguments keyed by name. The parser rejects duplicate names.
pub type Properties = BTreeMap<String, Property>;

/// The form in which a property is specified in the export.
#[derive(Debug, PartialEq, Eq)]
pub enum Property {
    /// An explicit `name=value` assignment. The value is decoded text and may be empty.
    Value(String),
    /// A bare property name, such as `fib`.
    Flag,
    /// An explicit `!name`, distinct from omitting the property.
    Unset,
}
