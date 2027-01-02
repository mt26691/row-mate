//! What a tab is called on the screen.

use crate::{errors::foreign, strings::tabs as text};
use gpui_kit::SharedString;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use tandem_core::{Environment, SourceId, Tab, TabId, Workspace};

/// As in the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name {
    pub text: SharedString,
    /// As it would read if it were the only one.
    pub alone: String,
    /// Only if another open tab on another source has the same name.
    pub source: Option<SharedString>,
}

impl Name {
    /// The end of the text that tells it from another tab on the same source.
    pub fn number(&self) -> Option<&str> {
        let number = self.text.strip_prefix(&*self.alone)?;
        (!number.is_empty()).then_some(number)
    }
}

/// Of every open tab. Two that would read the same get their source behind the name, or a number if that is the same
/// too. The number follows the age of the tabs and not their place, so moving a tab gives no other one a new name.
pub fn of_open(workspace: &Workspace) -> HashMap<TabId, Name> {
    let mut alike: BTreeMap<String, BTreeMap<SourceId, BTreeSet<TabId>>> = BTreeMap::new();
    for tab in workspace.tabs() {
        let sources = alike.entry(of(tab, workspace)).or_default();
        sources.entry(tab.source).or_default().insert(tab.id);
    }
    let taken: HashSet<_> = alike.keys().cloned().collect();
    let mut names = HashMap::new();
    for (name, sources) in &alike {
        let several = sources.len() > 1;
        for (source, tabs) in sources {
            let source = several.then(|| source_name(workspace, *source)).flatten();
            let numbered = (2..).map(|number| text::numbered(name, number));
            let free = numbered.filter(|numbered| !taken.contains(numbered));
            let all = std::iter::once(name.clone()).chain(free);
            names.extend(tabs.iter().zip(all).map(|(tab, text)| {
                let name = Name {
                    text: text.into(),
                    alone: name.clone(),
                    source: source.clone(),
                };
                (*tab, name)
            }));
        }
    }
    names
}

/// Of one tab alone, such as a closed one.
pub fn of(tab: &Tab, workspace: &Workspace) -> String {
    match &tab.title {
        Some(title) => foreign::name(title),
        None => own(tab, workspace),
    }
}

/// What a tab is called while nobody has given it a name: what its text says, else its source.
pub fn own(tab: &Tab, workspace: &Workspace) -> String {
    if let Some(name) = &tab.from_text {
        return foreign::name(name);
    }
    source_name(workspace, tab.source).map_or_else(|| text::NO_NAME.to_owned(), Into::into)
}

/// Its name, and how careful one has to be there.
pub fn source(workspace: &Workspace, source: SourceId) -> Option<(SharedString, Environment)> {
    let environment = workspace.source(source)?.environment;
    Some((source_name(workspace, source)?, environment))
}

pub fn source_name(workspace: &Workspace, source: SourceId) -> Option<SharedString> {
    let source = workspace.source(source)?;
    Some(foreign::name(&source.name).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tandem_core::{
        Layout, NoRun, PasswordState, PostgresConfig, Revision, Side, Source, SourceConfig, Stored,
        StoredWorkspace, TlsMode,
    };

    fn source(id: u64, name: &str) -> Source {
        Source {
            id: SourceId::new(id),
            name: name.into(),
            environment: Environment::Development,
            config: SourceConfig::Postgres(PostgresConfig {
                host: "localhost".into(),
                port: 5432,
                database: "orders".into(),
                role: "tester".into(),
                schema: None,
                tls: TlsMode::at_first("localhost"),
                authority: None,
                instance: None,
            }),
            password: PasswordState::NotGiven,
            group: None,
        }
    }

    /// Tabs with these ids, sources and names, in the order of the bar.
    fn names(tabs: &[(u64, u64, Option<&str>)]) -> Vec<(String, Option<String>)> {
        let tabs = tabs.iter().map(|(id, source, title)| Tab {
            id: TabId::new(*id),
            source: SourceId::new(*source),
            title: title.map(Into::into),
            from_text: None,
            side: Side::Left,
            text: "".into(),
            revision: Revision::FIRST,
            run: None,
            no_run: NoRun::Never,
            opened_by: None,
        });
        let tabs: Vec<_> = tabs.map(Into::into).collect();
        let workspace = Workspace::new(Stored {
            sources: vec![source(1, "orders-replica"), source(2, "orders-staging")].into(),
            workspace: StoredWorkspace {
                layout: Layout {
                    left: tabs.first().map(|tab: &std::sync::Arc<Tab>| tab.id),
                    ..Layout::default()
                },
                tabs,
                ..StoredWorkspace::default()
            },
            ..Stored::default()
        });
        let names = of_open(&workspace);
        let tabs = workspace.tabs().iter();
        tabs.map(|tab| &names[&tab.id])
            .map(|name| {
                let source = name.source.as_ref().map(ToString::to_string);
                (name.text.to_string(), source)
            })
            .collect()
    }

    fn alone(name: &str) -> (String, Option<String>) {
        (name.to_owned(), None)
    }

    #[test]
    fn a_tab_without_a_name_has_that_of_its_source() {
        let tabs = [(5, 1, None), (6, 1, None), (7, 2, None), (8, 3, None)];
        assert_eq!(
            names(&tabs),
            [
                "orders-replica",
                "orders-replica 2",
                "orders-staging",
                "No name"
            ]
            .map(alone)
        );
    }

    #[test]
    fn the_same_name_on_two_sources_has_the_source_behind_it() {
        let payments = Some("payments");
        let on = |source: &str, name: &str| (name.to_owned(), Some(source.to_owned()));
        assert_eq!(
            names(&[
                (5, 1, payments),
                (6, 2, payments),
                (7, 1, payments),
                (8, 1, Some("refunds"))
            ]),
            [
                on("orders-replica", "payments"),
                on("orders-staging", "payments"),
                on("orders-replica", "payments 2"),
                alone("refunds"),
            ]
        );
    }

    #[test]
    fn moving_a_tab_gives_none_another_name() {
        let payments = Some("payments");
        assert_eq!(
            names(&[(6, 1, payments), (5, 1, payments)]),
            ["payments 2", "payments"].map(alone)
        );
    }

    #[test]
    fn a_number_that_somebody_wrote_is_not_given_again() {
        let payments = Some("payments");
        assert_eq!(
            names(&[
                (5, 1, payments),
                (6, 1, Some("payments 2")),
                (7, 1, payments)
            ]),
            ["payments", "payments 2", "payments 3"].map(alone)
        );
    }

    #[test]
    fn a_name_is_one_line_and_hides_nothing() {
        assert_eq!(
            names(&[(5, 1, Some("orders\nby \u{202e}status"))]),
            [alone("orders by U+202E status")].map(|_| {
                let expected = foreign::name("orders\nby \u{202e}status");
                (expected, None)
            })
        );
    }
}
