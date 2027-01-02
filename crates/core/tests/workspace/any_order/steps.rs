//! What is sent: commands in which everything that depends on the workspace is still open, because ids and revisions are
//! known only when it is their turn.

use std::time::Duration;

use proptest::prelude::*;
use proptest::sample::Index;
use tandem_core::*;

use super::disk::Part;
use crate::desk::{agent, column, tally};

#[derive(Clone, Debug)]
pub struct Step {
    /// One that was used before, or a new one.
    pub used_id: Option<Index>,
    /// Anyone, or whoever may send it.
    pub actor: Option<Actor>,
    /// In milliseconds. A clock can be set back.
    pub wait: i64,
    /// What the disk does before it, and whether that works.
    pub disk: Vec<(Part, bool)>,
    pub what: What,
}

#[derive(Clone, Debug)]
pub enum What {
    /// The app ends and starts again.
    Restart {
        /// Somebody waits until everything is saved.
        clean: bool,
        /// Whether what agents may do can be read.
        readable: bool,
    },
    AddSource {
        kind: Kind,
        password: bool,
        group: Option<&'static str>,
    },
    ChangeSource {
        source: Pick,
        host: &'static str,
        environment: Environment,
        password: PasswordChange,
    },
    /// Google names another address.
    Follow {
        sources: Vec<Pick>,
        host: &'static str,
        way: Way,
    },
    SetPassword {
        source: Pick,
    },
    StorePassword {
        source: Pick,
    },
    Ask {
        source: Pick,
        run: Option<Pick>,
    },
    NobodyAsks {
        source: Pick,
    },
    Answer {
        source: Pick,
        answer: PasswordAnswer,
    },
    PasswordIs {
        source: Pick,
        now: PasswordState,
    },
    /// The next news of the runtime about a password.
    Hear {
        source: Pick,
    },
    /// It begins with the next thing it was asked for, or ends it.
    Keychain {
        source: Pick,
        agrees: bool,
        disk_works: bool,
    },
    LeftPassword {
        source: Pick,
    },
    /// The oldest answer that nobody has heard yet.
    IsSaved,
    SetGroup {
        sources: Vec<Pick>,
        group: Option<&'static str>,
    },
    SaveAgain {
        sources: Vec<Pick>,
    },
    RenameGroup {
        from: &'static str,
        to: &'static str,
    },
    Remove {
        source: Pick,
        leave_password: bool,
    },
    CatalogChanged {
        source: Pick,
    },
    Storage(StorageState),
    Open {
        source: Pick,
        title: Option<&'static str>,
        text: &'static str,
    },
    Rename {
        tab: Pick,
        title: Option<&'static str>,
    },
    Move {
        tab: Pick,
        side: Side,
        index: usize,
    },
    Duplicate {
        tab: Pick,
    },
    Close {
        tab: Pick,
    },
    Reopen {
        tab: Pick,
    },
    SetTabSource {
        tab: Pick,
        source: Pick,
    },
    EndSession {
        tab: Pick,
    },
    Session {
        tab: Pick,
        open: bool,
    },
    Layout {
        left: Option<Pick>,
        right: Option<Pick>,
        focused: Side,
        folded: Vec<&'static str>,
    },
    Edit {
        tab: Pick,
        old: bool,
        edits: Vec<(Index, Index, &'static str)>,
    },
    Run {
        tab: Pick,
        old: bool,
        target: RunTarget,
    },
    Cancel {
        run: Pick,
    },
    LoadMore {
        run: Pick,
    },
    Report {
        run: Pick,
        progress: Progress,
    },
    Finish {
        run: Pick,
        end: RunEnd,
        rows: u64,
    },
    Evict {
        run: Pick,
    },
    AddClient {
        token: u8,
    },
    ChangeClient {
        client: Pick,
        token: Option<u8>,
    },
    Revoke {
        client: Pick,
    },
    Seen {
        /// A stranger if there is none.
        client: Option<Pick>,
        /// With a token that it had before.
        old: bool,
    },
    AgentsSaved,
    AgentsNotSaved,
    StartOver,
    Pause(bool),
    AgentStorage(StorageState),
    Mode {
        source: Pick,
        mode: AgentMode,
        asked: bool,
    },
    Share {
        source: Pick,
        shares_work: bool,
    },
    Mask {
        source: Pick,
        columns: Vec<(ColumnRef, MaskWish)>,
        seen: Vec<u32>,
    },
    FindMasked {
        source: Pick,
        by_itself: bool,
    },
    Found {
        source: Pick,
        /// To the order before the last one.
        late: bool,
        /// Table, number and name of the columns that are there now. `None` if nobody found out.
        there: Option<Vec<ColumnRef>>,
    },
    CheckAgain {
        run: Pick,
    },
    Checked {
        run: Pick,
        late: bool,
        found: bool,
    },
    Select {
        tab: Pick,
        old: bool,
        range: (usize, usize),
    },
    Look {
        tab: Pick,
        /// The one that the tab shows, or any other.
        run: Option<Pick>,
        rows: bool,
    },
}

/// What a source is.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// The human has typed its address.
    Typed,
    /// In Google's list. All of them are the same instance.
    Found,
    BigQuery,
}

/// Most happens to what is in front of the human, such as the newest run of a tab. So that is picked most often.
#[derive(Clone, Debug)]
pub enum Pick {
    Newest(Index),
    Any(Index),
    Unknown,
}

fn pick() -> impl Strategy<Value = Pick> {
    prop_oneof![
        14 => any::<Index>().prop_map(Pick::Newest),
        4 => any::<Index>().prop_map(Pick::Any),
        1 => Just(Pick::Unknown),
    ]
}

fn one_of<T: Clone + std::fmt::Debug + 'static>(all: &[T]) -> impl Strategy<Value = T> + use<T> {
    prop::sample::select(all.to_vec())
}

fn words() -> impl Strategy<Value = &'static str> {
    one_of(&[
        "",
        "SELECT 1;",
        "TABLE orders",
        "-- Đối soát\n",
        "-- Đo\u{302}\u{301}i\n",
        "x",
    ])
}

fn title() -> impl Strategy<Value = Option<&'static str>> {
    one_of(&[None, None, Some("refunds"), Some(" refunds\t"), Some(" ")])
}

/// Three groups, two of them in several spellings.
fn group() -> impl Strategy<Value = &'static str> {
    one_of(&["prod", "Prod", "PROD", "kho hàng", "KHO HÀNG", "test"])
}

fn side() -> impl Strategy<Value = Side> {
    one_of(&[Side::Left, Side::Right])
}

fn old() -> impl Strategy<Value = bool> {
    prop::bool::weighted(0.1)
}

fn progress() -> impl Strategy<Value = Progress> {
    prop_oneof![
        2 => (0..12_usize, 0..12_usize).prop_map(|(a, b)| Progress::Found(TextRange::new(a, b))),
        3 => Just(Progress::Started),
        3 => (0..50_u64).prop_map(|rows| Progress::Rows(tally(rows))),
        4 => (0..50_u64, 0..90_u64).prop_map(|(rows, left)| Progress::Paused {
            tally: tally(rows),
            left: Duration::from_secs(left),
        }),
    ]
}

fn end() -> impl Strategy<Value = RunEnd> {
    one_of(&[
        RunEnd::Succeeded(Extent::All),
        RunEnd::Succeeded(Extent::Limit),
        RunEnd::Succeeded(Extent::Memory),
        RunEnd::Failed(RunError::ConnectionLost),
        RunEnd::Failed(RunError::Broken),
        RunEnd::Cancelled(CancelReason::ByHuman),
        RunEnd::Abandoned(Some(CancelReason::ByHuman)),
        RunEnd::Abandoned(None),
    ])
}

fn target() -> impl Strategy<Value = RunTarget> {
    prop_oneof![
        3 => Just(RunTarget::All),
        1 => (0..8_usize).prop_map(RunTarget::AtCursor),
        1 => (0..8_usize, 0..8_usize).prop_map(|(a, b)| RunTarget::Selection(TextRange::new(a, b))),
    ]
}

fn answer() -> impl Strategy<Value = PasswordAnswer> {
    one_of(&[
        PasswordAnswer::Use {
            password: Secret::new("pass"),
            keep: KeepPassword::ThisSession,
        },
        PasswordAnswer::AskKeychainAgain,
        PasswordAnswer::DoNotConnect,
    ])
}

fn about_a_source() -> impl Strategy<Value = What> {
    // That it is in the keychain is for the keychain to say.
    let now = one_of(&[
        PasswordState::NotGiven,
        PasswordState::Saving,
        PasswordState::OnlyThisSession,
        PasswordState::OnlyThisSessionByChoice,
    ]);
    let password = one_of(&[
        PasswordChange::Keep,
        PasswordChange::Keep,
        PasswordChange::Forget,
        PasswordChange::New(Secret::new("pass")),
    ]);
    let environment = one_of(&[
        Environment::Local,
        Environment::Local,
        Environment::Production,
    ]);
    let agrees = || prop::bool::weighted(0.7);
    let host = || one_of(&["localhost", "db.example.com", "other.example.com"]);
    let kind = one_of(&[Kind::Typed, Kind::Found, Kind::Found, Kind::BigQuery]);
    let way = one_of(&[Way::Private, Way::Private, Way::Public, Way::ByHand]);
    prop_oneof![
        2 => (kind, any::<bool>(), prop::option::of(group()))
            .prop_map(|(kind, password, group)| What::AddSource { kind, password, group }),
        4 => (prop::collection::vec(pick(), 1..3), host(), way)
            .prop_map(|(sources, host, way)| What::Follow { sources, host, way }),
        4 => (pick(), host(), environment, password).prop_map(
            |(source, host, environment, password)| What::ChangeSource {
                source,
                host,
                environment,
                password
            }
        ),
        2 => pick().prop_map(|source| What::SetPassword { source }),
        2 => pick().prop_map(|source| What::StorePassword { source }),
        3 => (pick(), prop::option::of(pick())).prop_map(|(source, run)| What::Ask { source, run }),
        1 => pick().prop_map(|source| What::NobodyAsks { source }),
        3 => (pick(), answer()).prop_map(|(source, answer)| What::Answer { source, answer }),
        2 => (pick(), now).prop_map(|(source, now)| What::PasswordIs { source, now }),
        8 => pick().prop_map(|source| What::Hear { source }),
        8 => (pick(), agrees(), agrees()).prop_map(|(source, agrees, disk_works)| {
            What::Keychain { source, agrees, disk_works }
        }),
        1 => pick().prop_map(|source| What::LeftPassword { source }),
        8 => Just(What::IsSaved),
        3 => (prop::collection::vec(pick(), 0..3), prop::option::of(group()))
            .prop_map(|(sources, group)| What::SetGroup { sources, group }),
        1 => prop::collection::vec(pick(), 1..3).prop_map(|sources| What::SaveAgain { sources }),
        2 => (group(), group()).prop_map(|(from, to)| What::RenameGroup { from, to }),
        1 => (pick(), any::<bool>())
            .prop_map(|(source, leave_password)| What::Remove { source, leave_password }),
        1 => pick().prop_map(|source| What::CatalogChanged { source }),
    ]
}

/// Two columns in each of two tables. Any of them can have any of the names.
fn a_column() -> impl Strategy<Value = ColumnRef> {
    let name = one_of(&["email", "phone", "note", "contact"]);
    (1..3_u32, 1..3_u32, name).prop_map(|(table, number, name)| column(table, number, name))
}

fn about_agents() -> impl Strategy<Value = What> {
    let storage = one_of(&[
        StorageState::Works,
        StorageState::Works,
        StorageState::NotSaved(StoreError::DiskFull),
    ]);
    let mode = one_of(&[
        AgentMode::Off,
        AgentMode::Draft,
        AgentMode::Draft,
        AgentMode::Draft,
        AgentMode::Read,
    ]);
    let wish = || one_of(&[MaskWish::Mask, MaskWish::Show]);
    let wishes = prop::collection::vec((a_column(), wish()), 0..3);
    let there = prop::option::weighted(0.8, prop::collection::vec(a_column(), 0..4));
    prop_oneof![
        3 => (0..4_u8).prop_map(|token| What::AddClient { token }),
        2 => (pick(), prop::option::of(0..4_u8))
            .prop_map(|(client, token)| What::ChangeClient { client, token }),
        1 => pick().prop_map(|client| What::Revoke { client }),
        2 => (prop::option::of(pick()), any::<bool>())
            .prop_map(|(client, old)| What::Seen { client, old }),
        2 => Just(What::AgentsSaved),
        3 => Just(What::AgentsNotSaved),
        3 => Just(What::StartOver),
        2 => prop::bool::weighted(0.3).prop_map(What::Pause),
        1 => storage.prop_map(What::AgentStorage),
        8 => (pick(), mode, any::<bool>())
            .prop_map(|(source, mode, asked)| What::Mode { source, mode, asked }),
        4 => (pick(), any::<bool>())
            .prop_map(|(source, shares_work)| What::Share { source, shares_work }),
        4 => (pick(), wishes, prop::collection::vec(1..4_u32, 0..2))
            .prop_map(|(source, columns, seen)| What::Mask { source, columns, seen }),
        5 => (pick(), any::<bool>())
            .prop_map(|(source, by_itself)| What::FindMasked { source, by_itself }),
        12 => (pick(), old(), there)
            .prop_map(|(source, late, there)| What::Found { source, late, there }),
        1 => pick().prop_map(|run| What::CheckAgain { run }),
        12 => (pick(), old(), prop::bool::weighted(0.6))
            .prop_map(|(run, late, found)| What::Checked { run, late, found }),
        2 => (pick(), old(), (0..8_usize, 0..8_usize))
            .prop_map(|(tab, old, range)| What::Select { tab, old, range }),
        3 => (pick(), prop::option::weighted(0.2, pick()), any::<bool>())
            .prop_map(|(tab, run, rows)| What::Look { tab, run, rows }),
    ]
}

fn about_a_tab() -> impl Strategy<Value = What> {
    let edits = prop::collection::vec((any::<Index>(), any::<Index>(), words()), 0..3);
    let folded = prop::collection::vec(group(), 0..3);
    let on_top = || prop::option::weighted(0.3, pick());
    prop_oneof![
        8 => (pick(), title(), words())
            .prop_map(|(source, title, text)| What::Open { source, title, text }),
        1 => (pick(), title()).prop_map(|(tab, title)| What::Rename { tab, title }),
        4 => (pick(), side(), 0..4_usize)
            .prop_map(|(tab, side, index)| What::Move { tab, side, index }),
        1 => pick().prop_map(|tab| What::Duplicate { tab }),
        3 => pick().prop_map(|tab| What::Close { tab }),
        2 => pick().prop_map(|tab| What::Reopen { tab }),
        2 => (pick(), pick()).prop_map(|(tab, source)| What::SetTabSource { tab, source }),
        1 => pick().prop_map(|tab| What::EndSession { tab }),
        3 => (pick(), prop::bool::weighted(0.8))
            .prop_map(|(tab, open)| What::Session { tab, open }),
        2 => (on_top(), on_top(), side(), folded).prop_map(|(left, right, focused, folded)| {
            What::Layout { left, right, focused, folded }
        }),
        5 => (pick(), old(), edits).prop_map(|(tab, old, edits)| What::Edit { tab, old, edits }),
    ]
}

fn about_a_run() -> impl Strategy<Value = What> {
    prop_oneof![
        8 => (pick(), old(), target()).prop_map(|(tab, old, target)| What::Run { tab, old, target }),
        3 => pick().prop_map(|run| What::Cancel { run }),
        4 => pick().prop_map(|run| What::LoadMore { run }),
        10 => (pick(), progress()).prop_map(|(run, progress)| What::Report { run, progress }),
        4 => (pick(), end(), 0..50_u64).prop_map(|(run, end, rows)| What::Finish { run, end, rows }),
        2 => pick().prop_map(|run| What::Evict { run }),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    let storage = one_of(&[
        StorageState::Works,
        StorageState::NotSaved(StoreError::DiskFull),
    ]);
    let what = prop_oneof![
        30 => about_a_source(),
        30 => about_a_tab(),
        40 => about_a_run(),
        50 => about_agents(),
        1 => storage.prop_map(What::Storage),
        1 => (prop::bool::weighted(0.3), prop::bool::weighted(0.95))
            .prop_map(|(clean, readable)| What::Restart { clean, readable }),
    ];
    let part = one_of(&[Part::Sources, Part::Tabs, Part::Agents, Part::Agents]);
    let disk = prop::collection::vec((part, prop::bool::weighted(0.9)), 0..4);
    (
        prop::option::weighted(0.05, any::<Index>()),
        prop::option::weighted(
            0.2,
            one_of(&[Actor::Human, agent(), agent(), agent(), Actor::System]),
        ),
        prop_oneof![10 => 0..3_000_i64, 1 => 60_000..200_000_i64, 1 => -5_000..0_i64],
        disk,
        what,
    )
        .prop_map(|(used_id, actor, wait, disk, what)| Step {
            used_id,
            actor,
            wait,
            disk,
            what,
        })
}

pub fn steps() -> impl Strategy<Value = Vec<Step>> {
    prop::collection::vec(step(), 1..200)
}
