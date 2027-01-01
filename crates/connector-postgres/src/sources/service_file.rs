//! `.pg_service.conf`: sections of `keyword=value`, each with a name that an address can use.

use std::collections::HashSet;

use tandem_connector_api::{AddressError, FoundSource, FoundSources};

use super::places::{Contents, Places, read};
use super::settings::{NOT_UTF_8, Settings};

const MISSING: AddressError =
    AddressError::NotSupported("a service that no service file on this machine names");
const NOT_READABLE: AddressError =
    AddressError::NotSupported("a service from a file that cannot be read");
const BROKEN: AddressError =
    AddressError::NotSupported("a service with a line that PostgreSQL does not accept");
const LDAP: AddressError = AddressError::NotSupported("a service that is looked up through LDAP");

struct Section<'a> {
    /// What stands behind the opening bracket, to the end of the line.
    title: &'a [u8],
    lines: Vec<&'a [u8]>,
}

impl Section<'_> {
    /// libpq compares up to the closing bracket and does not look further.
    fn is_called(&self, name: &str) -> bool {
        self.title
            .strip_prefix(name.as_bytes())
            .is_some_and(|rest| rest.starts_with(b"]"))
    }

    fn name(&self) -> Option<&str> {
        let end = self.title.iter().position(|byte| *byte == b']')?;
        str::from_utf8(&self.title[..end])
            .ok()
            .filter(|name| !name.is_empty())
    }

    /// Keywords and values stand there as they are: no quotes, no spaces around the equals sign, no comment behind a
    /// value.
    fn fill_in(&self, settings: &mut Settings) -> Result<(), AddressError> {
        for line in &self.lines {
            if line.starts_with(b"ldap") {
                return Err(LDAP);
            }
            let line = str::from_utf8(line).map_err(|_| NOT_UTF_8)?;
            match line.split_once('=') {
                // A service cannot name another one.
                Some(("service", _)) | None => return Err(BROKEN),
                Some((keyword, value)) => settings
                    .fill_in(keyword, value.to_owned())
                    .map_err(|_| BROKEN)?,
            }
        }
        Ok(())
    }
}

fn sections(file: &[u8]) -> Vec<Section<'_>> {
    let mut sections: Vec<Section> = Vec::new();
    for line in file.split(|byte| *byte == b'\n') {
        // Also removes the vertical tab, which counts as a space in C and not in Rust.
        let line = trim(line);
        if line.is_empty() || line.starts_with(b"#") {
            continue;
        }
        if let Some(title) = line.strip_prefix(b"[") {
            sections.push(Section {
                title,
                lines: Vec::new(),
            });
        } else if let Some(section) = sections.last_mut() {
            section.lines.push(line);
        }
    }
    sections
}

fn trim(line: &[u8]) -> &[u8] {
    let counts = |byte: &u8| !matches!(byte, b' ' | b'\t'..=b'\r');
    match (line.iter().position(counts), line.iter().rposition(counts)) {
        (Some(first), Some(last)) => &line[first..=last],
        _ => &[],
    }
}

/// Adds what the service says to what the address already said.
pub(super) fn fill_in(
    settings: &mut Settings,
    service: &str,
    places: &Places,
) -> Result<(), AddressError> {
    let named = places.named_service_file();
    for path in places.service_files() {
        match read(&path) {
            Contents::Ignored(_) => return Err(NOT_READABLE),
            // A typing mistake in the variable must not lead to another server of the same name.
            Contents::Missing if Some(&path) == named.as_ref() => return Err(MISSING),
            Contents::Missing => {}
            Contents::Bytes(file) => {
                let sections = sections(&file);
                if let Some(section) = sections.iter().find(|s| s.is_called(service)) {
                    return section.fill_in(settings);
                }
            }
        }
    }
    Err(MISSING)
}

pub(super) fn find(places: &Places, found: &mut FoundSources) {
    let mut seen = HashSet::new();
    for path in places.service_files() {
        let file = match read(&path) {
            Contents::Missing => continue,
            Contents::Ignored(file) => {
                found.ignored.push(file);
                continue;
            }
            Contents::Bytes(file) => file,
        };
        for section in sections(&file) {
            // Only the first section of a name counts, even if it is the broken one.
            let Some(name) = section.name().filter(|name| seen.insert(name.to_string())) else {
                continue;
            };
            let mut settings = Settings::default();
            let draft = section
                .fill_in(&mut settings)
                .and_then(|()| settings.into_draft(places));
            if let Ok(draft) = draft {
                found.sources.push(FoundSource {
                    name: format!("service “{name}”"),
                    place: places.short(&path),
                    draft,
                });
            }
        }
    }
}
