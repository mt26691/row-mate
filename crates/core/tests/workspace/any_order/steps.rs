//! What is sent: commands in which everything that depends on the workspace is still open, because ids and revisions are
//! known only when it is their turn.

use std::time::Duration;

use proptest::prelude::*;
use proptest::sample::Index;
use tandem_core::*;

use crate::desk::{agent, tally};

#[derive(Clone, Debug)]
pub struct Step {
    /// One that was used before, or a new one.
    pub used_id: Option<Index>,
    /// Anyone, or whoever may send it.
    pub actor: Option<Actor>,
    /// In milliseconds. A clock can be set back.
    pub wait: i64,
    pub what: What,
}

#[derive(Clone, Debug)]
pub enum What {
    /// The app ends and starts again.
    Restart,
    AddSource {
        password: bool,
        group: Option<&'static str>,
    },
    ChangeSource {
        source: Pick,
        host: &'static str,
        password: PasswordChange,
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
    IsSaved {
        source: Pick,
        saved: bool,
    },
    SetGroup {
        sources: Vec<Pick>,
        group: Option<&'static str>,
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
    let agrees = || prop::bool::weighted(0.7);
    prop_oneof![
        2 => (any::<bool>(), prop::option::of(group()))
            .prop_map(|(password, group)| What::AddSource { password, group }),
        4 => (pick(), one_of(&["localhost", "db.example.com", "other.example.com"]), password)
            .prop_map(|(source, host, password)| What::ChangeSource { source, host, password }),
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
        2 => (pick(), any::<bool>()).prop_map(|(source, saved)| What::IsSaved { source, saved }),
        3 => (prop::collection::vec(pick(), 0..3), prop::option::of(group()))
            .prop_map(|(sources, group)| What::SetGroup { sources, group }),
        2 => (group(), group()).prop_map(|(from, to)| What::RenameGroup { from, to }),
        1 => (pick(), any::<bool>())
            .prop_map(|(source, leave_password)| What::Remove { source, leave_password }),
        1 => pick().prop_map(|source| What::CatalogChanged { source }),
    ]
}

fn about_a_tab() -> impl Strategy<Value = What> {
    let edits = prop::collection::vec((any::<Index>(), any::<Index>(), words()), 0..3);
    let folded = prop::collection::vec(group(), 0..3);
    let on_top = || prop::option::weighted(0.3, pick());
    prop_oneof![
        5 => (pick(), title(), words())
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
        35 => about_a_source(),
        30 => about_a_tab(),
        40 => about_a_run(),
        1 => storage.prop_map(What::Storage),
        1 => Just(What::Restart),
    ];
    (
        prop::option::weighted(0.05, any::<Index>()),
        prop::option::weighted(0.1, one_of(&[Actor::Human, agent(), Actor::System])),
        prop_oneof![10 => 0..3_000_i64, 1 => 60_000..200_000_i64, 1 => -5_000..0_i64],
        what,
    )
        .prop_map(|(used_id, actor, wait, what)| Step {
            used_id,
            actor,
            wait,
            what,
        })
}

pub fn steps() -> impl Strategy<Value = Vec<Step>> {
    prop::collection::vec(step(), 1..100)
}
