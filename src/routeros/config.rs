#[derive(Clone, Debug)]
pub struct Scope(Option<String>);

impl std::str::FromStr for Scope {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value == "full" {
            return Ok(Self(None));
        }
        let path = value.strip_prefix('/').unwrap_or(value);
        if path.is_empty()
            || !path.split('/').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            })
        {
            return Err("expected 'full' or a RouterOS menu path such as ip/firewall".into());
        }
        Ok(Self(Some(path.to_owned())))
    }
}

impl Scope {
    /// Generate a routeros command for exporting the config for a [`Scope`].
    pub(super) fn export_command(&self) -> String {
        match &self.0 {
            Some(path) => format!("/{path}/export"),
            None => "/export".to_owned(),
        }
    }

    /// Filter a config to only the entries under the [`Scope`]
    pub fn filter(&self, export: &[u8]) -> Vec<u8> {
        let Some(path) = &self.0 else {
            return export.to_vec();
        };
        let wanted: Vec<_> = path.split('/').collect();

        let mut result = Vec::new();
        let mut selected = true; // Preserve the file header before the first menu.
        let mut continued = false;

        for line in export.split_inclusive(|&b| b == b'\n') {
            let text = line.strip_suffix(b"\n").unwrap_or(line);
            let text = text.strip_suffix(b"\r").unwrap_or(text);

            if !continued && text.starts_with(b"/") {
                if let Ok(header) = std::str::from_utf8(&text[1..]) {
                    let components: Vec<_> =
                        header.split([' ', '/']).filter(|s| !s.is_empty()).collect();
                    selected = components.starts_with(&wanted);
                } else {
                    selected = false;
                }
            }

            if selected {
                result.extend_from_slice(line);
            }
            continued = text.iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::Scope;

    #[test]
    fn scopes_and_commands() {
        assert_eq!("full".parse::<Scope>().unwrap().export_command(), "/export");
        for path in ["ip/firewall", "/ip/firewall"] {
            assert_eq!(
                path.parse::<Scope>().unwrap().export_command(),
                "/ip/firewall/export"
            );
        }
        for path in ["", "/", "//ip", "ip/", "ip;reboot", "ip firewall", "../ip"] {
            assert!(path.parse::<Scope>().is_err(), "{path}");
        }
    }

    #[test]
    fn filters_full_and_partial_exports() {
        let scope: Scope = "ip/firewall".parse().unwrap();
        let export = br"# header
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
        let expected = br"# header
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
