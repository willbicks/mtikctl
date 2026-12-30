//! Parser for declarative RouterOS exports

use std::{fmt, ops::Range};

use winnow::{
    ModalResult, Parser,
    ascii::{alpha1, space0, space1, take_escaped},
    combinator::{alt, cut_err, delimited, eof, not, opt, peek, preceded, separated, terminated},
    error::{ContextError, ErrMode},
    token::{any, one_of, take_while},
};

use super::{
    command,
    config::{Config, ExportEntry},
    menu::MenuPath,
};

/// An error encountered while scanning or parsing an export, with a source line.
#[derive(Debug)]
pub struct ParseError {
    line: usize,
    message: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

pub(super) fn parse(input: &str) -> Result<Config, ParseError> {
    let mut config = Config::default();
    let mut menu = None;
    for scanned in scan(input) {
        if let Some(error) = scanned.error {
            return Err(error);
        }
        let code = scanned.code.trim();
        if code.is_empty() {
            continue;
        }
        let line = scanned.line;
        let statement = statement.parse(code).map_err(|error| ParseError {
            line,
            message: error
                .inner()
                .context()
                .copied()
                .next()
                .unwrap_or("invalid export statement"),
        })?;

        match statement {
            Statement::Menu(path) => {
                config.menus.entry(path.clone()).or_default();
                menu = Some(path);
            }
            Statement::Command { path, body } => {
                let path = path.or_else(|| menu.clone()).ok_or(ParseError {
                    line,
                    message: "expected an absolute menu path",
                })?;
                config
                    .menus
                    .entry(path)
                    .or_default()
                    .push(ExportEntry { line, body });
            }
        }
    }
    Ok(config)
}

/// A logical statement with joined continuations and a span into the original export.
pub(super) struct ScannedStatement {
    /// Byte range in the original input, including comments, indentation and line endings.
    pub range: Range<usize>,
    code: String,
    line: usize,
    error: Option<ParseError>,
}

/// How a scanned statement relates to the current menu, without parsing its command body.
pub(super) enum StatementLocation {
    /// No absolute path; the current menu is unchanged.
    Relative,
    /// A standalone header that changes the current menu to this normalized path.
    Menu(MenuPath),
    /// An inline absolute form targeting this normalized path without changing the current menu.
    Absolute(MenuPath),
    /// A leading `/` that could not be parsed as an absolute head.
    InvalidAbsolute,
}

impl ScannedStatement {
    pub(super) fn location(&self) -> StatementLocation {
        let code = self.code.trim();
        if !code.starts_with('/') {
            return StatementLocation::Relative;
        }
        match absolute_head.parse_peek(code) {
            Ok(("", (path, None))) => StatementLocation::Menu(path),
            Ok((_, (path, _))) => StatementLocation::Absolute(path),
            Err(_) => StatementLocation::InvalidAbsolute,
        }
    }
}

pub(super) fn scan(input: &str) -> impl Iterator<Item = ScannedStatement> {
    let mut lines = input.split_inclusive('\n');
    let mut offset = 0;
    let mut line_number = 0;
    std::iter::from_fn(move || {
        let start = offset;
        let line = line_number + 1;
        let mut code = String::new();
        let mut error = None;
        let mut quoted = false;
        let mut continued = false;

        for physical in lines.by_ref() {
            offset += physical.len();
            line_number += 1;
            let text = physical.strip_suffix('\n').unwrap_or(physical);
            let text = text.strip_suffix('\r').unwrap_or(text).trim_start();
            if !quoted && text.starts_with("#error exporting") {
                error.get_or_insert(ParseError {
                    line: line_number,
                    message: "RouterOS reported an incomplete export",
                });
            }

            let content = without_comment(text, &mut quoted);
            continued = content.len() == text.len()
                && content.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1;
            if !continued {
                code.push_str(content);
                break;
            }

            code.push_str(&content[..content.len() - 1]);
            // Only quoted strings can continue a token across physical lines.
            if !quoted {
                code.push(' ');
            }
        }

        if continued {
            error.get_or_insert(ParseError {
                line,
                message: "unterminated line continuation",
            });
        }

        (start < offset).then_some(ScannedStatement {
            range: start..offset,
            code,
            line,
            error,
        })
    })
}

fn without_comment<'a>(line: &'a str, quoted: &mut bool) -> &'a str {
    let mut escaped = false;
    for (i, b) in line.bytes().enumerate() {
        match b {
            _ if escaped => escaped = false,
            b'\\' if *quoted => escaped = true,
            b'"' => *quoted = !*quoted,
            b'#' if !*quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

/// A parsed menu header or command, before resolving relative commands to a menu.
enum Statement {
    Menu(MenuPath),
    Command {
        path: Option<MenuPath>,
        body: command::Body,
    },
}

type SyntaxResult<T> = ModalResult<T, ContextError<&'static str>>;

fn statement(input: &mut &str) -> SyntaxResult<Statement> {
    if !input.starts_with('/') {
        let verb = verb
            .context("unsupported command (expected add or set)")
            .parse_next(input)?;
        return command(input, None, verb);
    }

    let (path, verb) = absolute_head.parse_next(input)?;
    match verb {
        Some(verb) => command(input, Some(path), verb),
        None => Ok(Statement::Menu(path)),
    }
}

fn absolute_head<'i>(input: &mut &'i str) -> SyntaxResult<(MenuPath, Option<&'i str>)> {
    let parts = preceded(
        '/',
        separated(
            1..,
            preceded(not(verb), path_component).map(str::to_owned),
            path_separator,
        ),
    )
    .context("invalid menu path")
    .parse_next(input)?;
    let verb = opt(preceded(path_separator, verb)).parse_next(input)?;
    // Ignore leading whitespace in the command body, if there is one.
    space0.parse_next(input)?;
    Ok((MenuPath::from_parsed_parts(parts), verb))
}

fn path_component<'i>(input: &mut &'i str) -> SyntaxResult<&'i str> {
    terminated(identifier, alt((peek('/').void(), word_end)))
        .verify(|component: &str| MenuPath::valid_component(component))
        .parse_next(input)
}

fn path_separator(input: &mut &str) -> SyntaxResult<()> {
    alt(('/'.void(), space1.void())).parse_next(input)
}

fn verb<'i>(input: &mut &'i str) -> SyntaxResult<&'i str> {
    terminated(identifier, word_end)
        .verify(|verb: &str| {
            matches!(
                verb,
                "add"
                    | "set"
                    | "remove"
                    | "enable"
                    | "disable"
                    | "print"
                    | "find"
                    | "get"
                    | "export"
                    | "comment"
                    | "move"
                    | "reset"
                    | "unset"
                    | "edit"
            )
        })
        .parse_next(input)
}

fn command(input: &mut &str, path: Option<MenuPath>, verb: &str) -> SyntaxResult<Statement> {
    if !matches!(verb, "add" | "set") {
        return Err(syntax_error("unsupported command (expected add or set)"));
    }
    space0.parse_next(input)?;
    let kind = if verb == "set" {
        let target = opt(alt((find_selector, item_selector))).parse_next(input)?;
        space0.parse_next(input)?;
        command::Kind::Set(target.unwrap_or(command::Selector::Singleton))
    } else {
        command::Kind::Add
    };
    let min = usize::from(kind != command::Kind::Add);
    let args = separated(min.., property, space1)
        .context("expected name=value, name, or !name")
        .parse_next(input)?;
    Ok(Statement::Command {
        path,
        body: command::Body {
            cmd: kind,
            args: unique_properties(args)?,
        },
    })
}

fn find_selector(input: &mut &str) -> SyntaxResult<command::Selector> {
    '['.parse_next(input)?;
    let filters = cut_err(delimited(
        (space0, "find", space1, opt(terminated("where", space1))),
        separated(1.., assignment, space1),
        (space0, ']'),
    ))
    .context("expected a find selector with simple equality filters")
    .parse_next(input)?;
    unique_properties(filters).map(command::Selector::Find)
}

fn item_selector(input: &mut &str) -> SyntaxResult<command::Selector> {
    alt((
        quoted_literal,
        terminated(
            preceded(not('!'), take_while(1.., |c| bare_char(c) && c != '=')),
            word_end,
        )
        .map(str::to_owned),
    ))
    .map(command::Selector::Item)
    .parse_next(input)
}

fn property<'i>(input: &mut &'i str) -> SyntaxResult<(&'i str, command::Property)> {
    alt((
        preceded('!', cut_err(terminated(identifier, word_end)))
            .context("invalid unset property")
            .map(|key| (key, command::Property::Unset)),
        assignment,
        terminated(preceded(peek(alpha1), identifier), word_end)
            .map(|key| (key, command::Property::Flag)),
    ))
    .parse_next(input)
}

fn assignment<'i>(input: &mut &'i str) -> SyntaxResult<(&'i str, command::Property)> {
    let value = preceded(
        not((space1, identifier, '='))
            .context("missing value before another assignment; use \"\" for an empty string"),
        preceded(space0, alt((quoted_literal, bare_literal))),
    );
    (
        terminated(identifier, '='),
        cut_err(value).context("expected a literal value"),
    )
        .map(|(key, value)| (key, command::Property::Value(value)))
        .parse_next(input)
}

fn unique_properties(args: Vec<(&str, command::Property)>) -> SyntaxResult<command::Properties> {
    let mut properties = command::Properties::new();
    for (key, value) in args {
        if properties.insert(key.to_owned(), value).is_some() {
            return Err(syntax_error("duplicate property"));
        }
    }
    Ok(properties)
}

fn identifier<'i>(input: &mut &'i str) -> SyntaxResult<&'i str> {
    take_while(1.., |c: char| {
        c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
    })
    .parse_next(input)
}

fn word_end(input: &mut &str) -> SyntaxResult<()> {
    peek(alt((eof.void(), one_of(['[', ']']).void(), space1.void()))).parse_next(input)
}

fn bare_char(c: char) -> bool {
    !c.is_whitespace()
        && !matches!(
            c,
            '"' | '\\' | '$' | '[' | ']' | '{' | '}' | '(' | ')' | ';'
        )
}

fn bare_literal(input: &mut &str) -> SyntaxResult<String> {
    terminated(take_while(1.., bare_char), word_end)
        .map(str::to_owned)
        .parse_next(input)
}

fn quoted_literal(input: &mut &str) -> SyntaxResult<String> {
    '"'.parse_next(input)?;
    let body = cut_err(terminated(
        take_escaped(take_while(1.., |c| !matches!(c, '"' | '\\')), '\\', any),
        ('"', word_end),
    ))
    .context("expected a complete quoted literal")
    .parse_next(input)?;
    decode_quoted(body).map_err(syntax_error)
}

fn syntax_error(message: &'static str) -> ErrMode<ContextError<&'static str>> {
    let mut error = ContextError::new();
    error.push(message);
    ErrMode::Cut(error)
}

fn decode_quoted(s: &str) -> Result<String, &'static str> {
    let mut decoded = Vec::new();
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        decoded.push(match b {
            b'"' | b'$' => return Err("unexpected quote or variable in literal"),
            b'\\' => match bytes.next() {
                Some(b @ (b'"' | b'\\' | b'$' | b'?')) => b,
                Some(b'_') => b' ',
                Some(b'a') => 7,
                Some(b'b') => 8,
                Some(b't') => b'\t',
                Some(b'n') => b'\n',
                Some(b'v') => 11,
                Some(b'f') => 12,
                Some(b'r') => b'\r',
                Some(b) => {
                    let high = hex(b).ok_or("invalid string escape")?;
                    let low = bytes.next().and_then(hex).ok_or("invalid hex escape")?;
                    high * 16 + low
                }
                None => return Err("unterminated string escape"),
            },
            b => b,
        });
    }
    String::from_utf8(decoded).map_err(|_| "string is not valid UTF-8")
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn scanner_ranges_include_each_original_byte() {
        let input =
            "# heading\r\n/ip dns\nset comment=\"café\\\r\n  # text\" # end\r\n# no final newline";
        let statements: Vec<_> = scan(input).collect();
        let original: Vec<_> = statements.iter().map(|s| &input[s.range.clone()]).collect();
        assert_eq!(
            original,
            [
                "# heading\r\n",
                "/ip dns\n",
                "set comment=\"café\\\r\n  # text\" # end\r\n",
                "# no final newline",
            ]
        );
        assert_eq!(statements[2].code, "set comment=\"café# text\" ");
        assert_eq!(statements[3].line, 5);
        assert_eq!(scan("").count(), 0);
    }

    #[test]
    fn parses_export_records_and_selectors() {
        let input = r#"# RouterOS export
/interface ethernet
set [ find default-name=ether2 ] name="uplink port"
/ip service
set www disabled=yes
/ip dns
set servers=1.1.1.1,8.8.8.8
/interface 6to4
add !keepalive name=sit1
/ip/firewall/address-list/add list=test address=192.0.2.1
/ip/firewall/address-list add list=test address=192.0.2.2
"#;
        let config = Config::parse(input).unwrap();
        let ethernet = &config.menus[&"/interface/ethernet".parse().unwrap()][0];
        assert_eq!(ethernet.line, 3);
        assert_eq!(
            ethernet.body.cmd,
            command::Kind::Set(command::Selector::Find(BTreeMap::from([(
                "default-name".into(),
                command::Property::Value("ether2".into())
            ),])))
        );
        assert_eq!(
            ethernet.body.args["name"],
            command::Property::Value("uplink port".into())
        );
        assert_eq!(
            config.menus[&"/ip/service".parse().unwrap()][0].body.cmd,
            command::Kind::Set(command::Selector::Item("www".into()))
        );
        assert_eq!(
            config.menus[&"/ip/dns".parse().unwrap()][0].body.cmd,
            command::Kind::Set(command::Selector::Singleton)
        );
        assert_eq!(
            config.menus[&"/interface/6to4".parse().unwrap()][0]
                .body
                .args["keepalive"],
            command::Property::Unset
        );
        let addresses = &config.menus[&"/ip/firewall/address-list".parse().unwrap()];
        assert_eq!(addresses.len(), 2);
        assert_eq!(
            addresses[1].body.args["address"],
            command::Property::Value("192.0.2.2".into())
        );
    }

    #[test]
    fn orders_menu_keys_by_component() {
        let config = Config::parse("/ip a-b\n/ip/a/b\n/ip a\n").unwrap();
        let paths: Vec<_> = config.menus.keys().map(ToString::to_string).collect();
        assert_eq!(paths, ["/ip/a", "/ip/a/b", "/ip/a-b"]);
    }

    #[test]
    fn parses_bare_flags_as_distinct_property_arguments() {
        let config = Config::parse(
            "/routing table\nadd fib name=first\n/routing/table/add name=second !fib\nset [find name=second] fib\n",
        )
        .unwrap();
        let rows = &config.menus[&"/routing/table".parse().unwrap()];
        assert_eq!(rows[0].body.args["fib"], command::Property::Flag);
        assert_eq!(rows[1].body.args["fib"], command::Property::Unset);
        assert_eq!(rows[2].body.args["fib"], command::Property::Flag);
    }

    #[test]
    fn joins_crlf_lines_and_decodes_strings_without_evaluating_them() {
        let input = r#"/ip dns static
add name=\
    example.test comment="hello\
    world \22\$\n\? # []" # trailing comment \
add name=second.test comment=""
"#
        .replace('\n', "\r\n");
        let config = Config::parse(&input).unwrap();
        let rows = &config.menus[&"/ip/dns/static".parse().unwrap()];
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0].body.args["name"],
            command::Property::Value("example.test".into())
        );
        assert_eq!(
            rows[0].body.args["comment"],
            command::Property::Value("helloworld \"$\n? # []".into())
        );
        assert_eq!(rows[1].line, 5);
        assert_eq!(
            rows[1].body.args["comment"],
            command::Property::Value(String::new())
        );
    }

    #[test]
    fn decodes_uppercase_and_lowercase_hex_escapes() {
        let config = Config::parse("/ip dns static\nadd name=test comment=\"\\4a\\4A\"\n").unwrap();
        assert_eq!(
            config.menus[&"/ip/dns/static".parse().unwrap()][0]
                .body
                .args["comment"],
            command::Property::Value("JJ".into())
        );
    }

    #[test]
    fn absolute_commands_do_not_change_the_current_menu() {
        let config = Config::parse(
            r#"/ip service
/ip dns set servers=1.1.1.1
set "a=b # []" disabled=yes
/interface ethernet set [find where default-name=ether1 name="wan port"] disabled=no
"#,
        )
        .unwrap();
        assert_eq!(
            config.menus[&"/ip/dns".parse().unwrap()][0].body.cmd,
            command::Kind::Set(command::Selector::Singleton)
        );
        assert_eq!(
            config.menus[&"/ip/service".parse().unwrap()][0].body.cmd,
            command::Kind::Set(command::Selector::Item("a=b # []".into()))
        );
        assert_eq!(
            config.menus[&"/interface/ethernet".parse().unwrap()][0]
                .body
                .cmd,
            command::Kind::Set(command::Selector::Find(BTreeMap::from([
                (
                    "default-name".into(),
                    command::Property::Value("ether1".into())
                ),
                ("name".into(), command::Property::Value("wan port".into())),
            ])))
        );
    }

    #[test]
    fn unquoted_continuations_preserve_token_boundaries() {
        let config =
            Config::parse("/ip dns static\nadd name=example.test\\\n    address=192.0.2.1\n")
                .unwrap();
        let row = &config.menus[&"/ip/dns/static".parse().unwrap()][0];
        assert_eq!(
            row.body.args["name"],
            command::Property::Value("example.test".into())
        );
        assert_eq!(
            row.body.args["address"],
            command::Property::Value("192.0.2.1".into())
        );

        let error = Config::parse("/ip dns static\nadd address=192.0.2.\\\n    1\n").unwrap_err();
        assert_eq!(error.line, 2);
    }

    #[test]
    fn rejects_missing_values_before_assignments() {
        for line in [
            "set name= enabled=yes",
            "set name=\tenabled=yes",
            "set name=\\\n    enabled=yes",
            "set [find name= enabled=yes] comment=note",
        ] {
            let error = Config::parse(&format!("/system identity\n{line}\n")).unwrap_err();
            assert_eq!(
                error.to_string(),
                "line 2: missing value before another assignment; use \"\" for an empty string",
                "{line:?}"
            );
        }
        let error = Config::parse("/system identity\nset name=\n").unwrap_err();
        assert_eq!(error.to_string(), "line 2: expected a literal value");
    }

    #[test]
    fn accepts_unambiguous_values_before_assignments() {
        let path = "/system/identity".parse().unwrap();
        for (assignment, expected) in [
            ("name=enabled=yes", "enabled=yes"),
            (r#"name= "enabled=yes""#, "enabled=yes"),
            ("name=\\\n    example", "example"),
            ("name=\\\n    \"enabled=yes\"", "enabled=yes"),
            (r#"name="""#, ""),
        ] {
            let input = format!("/system identity\nset {assignment} enabled=yes\n");
            let config =
                Config::parse(&input).unwrap_or_else(|error| panic!("{assignment:?}: {error}"));
            let args = &config.menus[&path][0].body.args;
            assert_eq!(args["name"], command::Property::Value(expected.into()));
            assert_eq!(args["enabled"], command::Property::Value("yes".into()));
        }
    }

    #[test]
    fn reports_specific_errors_without_echoing_export_values() {
        for (line, message) in [
            ("set name=first name=second", "duplicate property"),
            (r#"set name="\ZZ""#, "invalid string escape"),
            (
                "set [find !name] name=value",
                "expected a find selector with simple equality filters",
            ),
        ] {
            let error = Config::parse(&format!("/system identity\n{line}\n")).unwrap_err();
            assert_eq!(error.to_string(), format!("line 2: {message}"));
        }
    }

    #[test]
    fn rejects_incomplete_exports_and_unsupported_syntax() {
        for line in [
            "#error exporting \"/ip/dns\" (timeout)",
            "set name=first name=second",
            "set name=\"unterminated",
            "set name=\\",
            "set name=$var",
            "set name=[/system identity get name]",
            "set [find] name=value",
            "set [find fib] name=value",
            "add fib fib=yes",
            "add fib=$var",
            "set [find name=first name=second] name=value",
            "set [find name=first and name=second] name=value",
            r#"set name="first"second"#,
            r#"set name="first"disabled=no"#,
            "set name=abc; /system reboot",
            "/ip//dns",
            "/ip/address/print",
            "/set name=value",
            "remove 0",
        ] {
            let error = Config::parse(&format!("/system identity\n{line}\n")).unwrap_err();
            assert_eq!(error.line, 2, "{line}");
        }
    }
}
