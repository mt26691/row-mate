//! Groups of sources in the tree (SRC-8): the row of one, its menu, its name, and what was done to them last.

use super::{
    Tree,
    draw::Look,
    foot::Foot,
    key::Key,
    message::{Act, Button},
    place::HEADING,
    rows::{Group, Need, Row, What},
};
use crate::{
    commands::tabs::RENAME,
    errors::foreign,
    groups::{self, Choose, ChooseEvent},
    parts::{
        self, Tone,
        menu::{OpenMenu, entry, with_end},
        note,
    },
    strings::{form::Words, groups as text},
    theme::{
        self,
        tokens::{self, Palette},
    },
};
use gpui_kit::{
    AnyElement, AppContext, ClickEvent, Context, Entity, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Role, SharedString, StatefulInteractiveElement,
    Styled, Subscription, TestSupportExt, Window, anchored,
    assets::IconName,
    base::ElementExt,
    component::{
        h_flex,
        input::{Escape, InputEvent, InputState},
        menu::PopupMenu,
        v_flex,
    },
    deferred, div, point,
    prelude::FluentBuilder,
    px,
};
use tandem_core::{
    BadGroupName, Command, GroupName, Rejection, Removal, Source, SourceId, Workspace,
};

const MENU: Pixels = px(216.);

/// The field in which a group gets another name, in the place of its name.
pub(super) struct Rename {
    pub group: GroupName,
    field: Entity<InputState>,
    typed: SharedString,
    _events: [Subscription; 2],
}

/// The field that gives a source its group, over the tree.
pub(super) struct Choosing {
    source: SourceId,
    choose: Entity<Choose>,
    at: Point<Pixels>,
    _events: Subscription,
}

/// What was done to the groups last, or what was refused. Stands at the foot until they change once more.
pub(super) struct Done {
    words: (SharedString, Option<SharedString>),
    undo: Option<Undo>,
    /// How everything stood right after it.
    stood: Vec<Stands>,
}

struct Undo {
    command: Command,
    sources: Vec<SourceId>,
    /// It was unfolded only to show what came into it.
    folds: Option<GroupName>,
    select: Key,
}

#[derive(PartialEq, Eq)]
struct Stands {
    source: SourceId,
    group: Option<GroupName>,
    is_going: bool,
}

fn standing(workspace: &Workspace) -> Vec<Stands> {
    let readable = workspace.sources().map(|one| (one.id, one.group.clone()));
    let others = workspace.unreadable_sources().iter();
    let all = readable.chain(others.map(|one| (one.id, None)));
    all.map(|(source, group)| Stands {
        source,
        group,
        is_going: workspace.removal(source) == Some(Removal::UnderWay),
    })
    .collect()
}

impl Tree {
    /// The group of the selected row, if the row is that of a group.
    pub(super) fn selected_group(&self) -> Option<GroupName> {
        match &self.rows.get(self.selected?)?.what {
            What::Group(group) => Some(group.name.clone()),
            _ => None,
        }
    }

    /// The row of a source, or that of its group if it is folded.
    pub(super) fn row_for(&self, source: SourceId) -> Option<usize> {
        self.at(&Key::Source(source)).or_else(|| {
            let group = self.branch(source)?.source.group.as_ref()?;
            self.at(&Key::group(group))
        })
    }

    pub(super) fn has_groups(&self) -> bool {
        self.branches.iter().any(|one| one.source.group.is_some())
    }

    /// Whether the keys belong to a field that stands in or over the rows.
    pub(super) fn is_naming(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        let rename = self.rename.as_ref().map(|one| one.field.focus_handle(cx));
        let choose = self.choosing.as_ref();
        let choose = choose.map(|one| one.choose.focus_handle(cx));
        let mut fields = rename.into_iter().chain(choose);
        fields.any(|field| field.is_focused(window))
    }

    /// What was about a group or a source that is no longer there, or no longer as it was.
    pub(super) fn follow_groups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.desk.read(cx).workspace();
        let exists = |group: &GroupName| {
            let mut all = workspace.sources().filter_map(|one| one.group.as_ref());
            all.any(|one| one.is_same(group))
        };
        let is_old = |done: &Done| done.stood != standing(workspace);
        let is_old = self.done.as_ref().is_some_and(is_old);
        let menu = match &self.menu_of {
            Some(Key::Group(key)) => {
                let mut all = workspace.sources().filter_map(|one| one.group.as_ref());
                all.all(|one| one.key() != *key)
            }
            Some(Key::Source(source)) => workspace.source(*source).is_none(),
            _ => false,
        };
        let rename = self.rename.as_ref().is_some_and(|it| !exists(&it.group));
        let choosing = self.choosing.as_ref().is_some_and(|it| {
            workspace.source(it.source).is_none()
                || workspace.removal(it.source) == Some(Removal::UnderWay)
        });
        if is_old {
            self.done = None;
        }
        if menu && self.menu.take().is_some() {
            // It would only take the focus along.
            self.rest(window, cx);
        }
        if rename {
            self.end_rename(window, cx);
            self.be_still(window);
        }
        if choosing {
            self.end_choosing(window, cx);
            self.be_still(window);
        }
    }

    // ------------------------------------------------------------ another group for a source

    pub(crate) fn choose_group(
        &mut self,
        source: SourceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.at(&Key::Source(source)) else {
            return;
        };
        let Some(of) = self.branch(source).map(|branch| branch.source.clone()) else {
            return;
        };
        let below = self.below(at);
        let (desk, name) = (self.desk.clone(), foreign::name(&of.name));
        let choose = cx.new(|cx| Choose::alone(desk, &name, of.group.clone(), window, cx));
        let events = cx.subscribe_in(&choose, window, move |tree, _, event, window, cx| {
            match event {
                ChooseEvent::Chosen(group) => {
                    tree.end_choosing(window, cx);
                    tree.be_still(window);
                    tree.move_source(source, group.clone(), cx);
                }
                ChooseEvent::Leave => tree.end_choosing(window, cx),
                // Only in a form.
                ChooseEvent::Changed | ChooseEvent::Enter => {}
            }
        });
        self.choosing = Some(Choosing {
            source,
            choose,
            at: point(below.x - px(16.), below.y),
            _events: events,
        });
        cx.notify();
    }

    fn end_choosing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(choosing) = self.choosing.take() else {
            return;
        };
        // A press somewhere else has taken it along.
        let has_it = choosing.choose.focus_handle(cx).is_focused(window);
        if has_it || window.focused(cx).is_none() {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn draw_choosing(&self) -> Option<AnyElement> {
        let choosing = self.choosing.as_ref()?;
        let field = anchored()
            .position(choosing.at)
            .snap_to_window_with_margin(px(8.))
            .child(choosing.choose.clone());
        Some(deferred(field).with_priority(1).into_any_element())
    }

    pub(super) fn move_source(
        &mut self,
        source: SourceId,
        to: Option<GroupName>,
        cx: &mut Context<Self>,
    ) {
        let desk = self.desk.read(cx);
        let (workspace, layout) = (desk.workspace(), desk.workspace().layout());
        let Some(of) = workspace.source(source).cloned() else {
            return;
        };
        let was_folded = to.clone().filter(|group| layout.is_folded(group));
        let sent = self
            .desk
            .update(cx, |desk, cx| groups::put(desk, source, to, cx));
        if let Err(why) = sent {
            return self.refuse(why, &[source], cx);
        }
        let workspace = self.desk.read(cx).workspace();
        let Some(now) = workspace.source(source).map(|now| now.group.clone()) else {
            return;
        };
        if now == of.group {
            return;
        }
        let name = foreign::name(&of.name);
        let words = text::is_in(&name, now.as_ref().map(GroupName::as_str));
        self.tell(words.clone(), false, cx);
        let undo = Undo {
            command: Command::SetGroup {
                sources: vec![source],
                group: of.group.clone(),
            },
            sources: vec![source],
            folds: was_folded,
            select: Key::Source(source),
        };
        self.done((words, String::new()), Some(undo), cx);
        self.look_at_all(cx);
        let at = self.row_for(source);
        self.select(at, cx);
    }

    // ------------------------------------------------------------ a whole group

    pub(super) fn open_group_menu(
        &mut self,
        group: &Group,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (name, sources) = (group.name.clone(), group.sources);
        let others = self.groups().filter(|one| !one.is_same(&name)).count();
        // While something is filtered they are open and not as the person left them.
        let can_fold = others > 0 && !self.is_filtering();
        let tree = cx.weak_entity();
        let item = |act: fn(&mut Self, &GroupName, &mut Window, &mut Context<Self>)| {
            let (tree, name) = (tree.clone(), name.clone());
            move |_: &ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
                // Otherwise the window is going.
                let _ = tree.update(cx, |tree, cx| act(tree, &name, window, cx));
            }
        };
        let rename = entry(text::RENAME, &RENAME).on_click(item(Self::rename_group));
        let fold = with_end(text::FOLD_OTHERS, None)
            .on_click(item(|tree, group, _, cx| tree.fold_others(group, cx)));
        let ungroup = with_end(text::UNGROUP, Some(text::keeps(sources))).on_click(item(
            |tree, group, window, cx| {
                tree.ungroup(group, cx);
                // Its row has gone.
                tree.rest(window, cx);
            },
        ));
        let label = text::menu_of(&foreign::name(name.as_str()));
        self.menu = Some(OpenMenu::open(
            Some(at),
            |tree: &mut Self| &mut tree.menu,
            |menu: PopupMenu| {
                menu.min_w(MENU)
                    .max_w(px(360.))
                    .accessibility_label(label)
                    .item(rename)
                    .when(can_fold, |menu| menu.item(fold))
                    .separator()
                    .item(ungroup)
            },
            window,
            cx,
        ));
        self.menu_of = Some(Key::group(&group.name));
        cx.notify();
    }

    fn groups(&self) -> impl Iterator<Item = &GroupName> {
        let all = self
            .branches
            .chunk_by(|one, other| groups::are_together(&one.source, &other.source));
        all.filter_map(|group| group[0].source.group.as_ref())
    }

    fn fold_others(&mut self, group: &GroupName, cx: &mut Context<Self>) {
        let others = self.groups().filter(|one| !one.is_same(group));
        let others: Vec<_> = others.cloned().collect();
        self.change_folds(
            |folded| {
                folded.retain(|one| !others.iter().any(|other| other.is_same(one)));
                folded.extend(others);
            },
            cx,
        );
    }

    /// Of the groups without a filter, which stay as they are after a restart.
    pub(super) fn change_folds(
        &mut self,
        change: impl FnOnce(&mut Vec<GroupName>),
        cx: &mut Context<Self>,
    ) {
        self.desk.update(cx, |desk, cx| {
            desk.change_layout(|layout| change(&mut layout.folded), cx);
        });
        self.follow_folds(cx);
    }

    pub(super) fn follow_folds(&mut self, cx: &mut Context<Self>) {
        let folded = &self.desk.read(cx).workspace().layout().folded;
        if self.turned.fold(folded) {
            self.rebuild(cx);
        }
    }

    fn ungroup(&mut self, group: &GroupName, cx: &mut Context<Self>) {
        let sources = self.desk.read(cx).workspace().in_group(group);
        let mut seen = self.branches.iter().map(|one| one.source.id);
        let first = seen.find(|one| sources.contains(one));
        let count = self.count(&sources);
        let command = Command::SetGroup {
            sources: sources.clone(),
            group: None,
        };
        if let Err(why) = self.desk.update(cx, |desk, cx| desk.send(command, cx)) {
            return self.refuse(why, &sources, cx);
        }
        let name = foreign::name(group.as_str());
        self.tell(text::says::ungrouped(&name, count), false, cx);
        let undo = Undo {
            command: Command::SetGroup {
                sources: sources.clone(),
                group: Some(group.clone()),
            },
            sources,
            folds: None,
            select: Key::group(group),
        };
        self.done(text::ungrouped(&name, count), Some(undo), cx);
        self.look_at_all(cx);
        self.select_key(first.map(Key::Source).as_ref(), cx);
    }

    /// Those that the person sees, without the ones that this version cannot read.
    fn count(&self, sources: &[SourceId]) -> usize {
        let seen = self.branches.iter().map(|one| one.source.id);
        seen.filter(|one| sources.contains(one)).count()
    }

    // ------------------------------------------------------------ its name

    pub(super) fn rename_group(
        &mut self,
        group: &GroupName,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_open = |rename: &Rename| rename.group.is_same(group);
        if self.rename.as_ref().is_some_and(is_open) {
            return;
        }
        let name = SharedString::from(group.as_str().to_owned());
        let field = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(name.clone())
                .default_value(name.clone())
        });
        let events = [
            cx.subscribe_in(&field, window, |tree, field, event, window, cx| {
                match event {
                    // The input method takes this one, and the next one is for us.
                    InputEvent::PressEnter { .. } if field.read(cx).is_composing() => {}
                    InputEvent::PressEnter { .. } => tree.keep_name(true, window, cx),
                    // The window of another program does not end it.
                    InputEvent::Blur if !field.focus_handle(cx).is_focused(window) => {
                        tree.keep_name(false, window, cx);
                    }
                    InputEvent::Blur | InputEvent::Focus | InputEvent::Change => {}
                }
            }),
            // The field tells of no change while a word is being composed, and Unikey composes until the word ends.
            cx.observe(&field, |tree: &mut Self, field, cx| {
                let typed = field.read(cx).value();
                if let Some(rename) = &mut tree.rename
                    && rename.typed != typed
                {
                    rename.typed = typed;
                    if let Some(there) = tree.joins(cx) {
                        let there = foreign::name(there.as_str());
                        tree.tell(text::says::exists(&there), false, cx);
                    }
                    cx.notify();
                }
            }),
        ];
        field.update(cx, |field, cx| {
            field.select_all(window, cx);
            field.focus(window, cx);
        });
        self.rename = Some(Rename {
            group: group.clone(),
            field,
            typed: name,
            _events: events,
        });
        self.select_key(Some(&Key::group(group)), cx);
    }

    /// The other group that has the typed name already.
    fn joins(&self, cx: &gpui_kit::App) -> Option<GroupName> {
        let rename = self.rename.as_ref()?;
        let typed = GroupName::new(&rename.typed).ok()?;
        if typed.is_same(&rename.group) {
            return None;
        }
        groups::there(self.desk.read(cx).workspace(), &typed)
    }

    /// Two groups become one only if the person says so, and not because the mouse went elsewhere.
    fn keep_name(&mut self, by_enter: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = &self.rename else {
            return;
        };
        let from = rename.group.clone();
        let there = self.joins(cx);
        let to = match GroupName::new(&rename.typed) {
            Ok(to) if there.is_none() || by_enter => to,
            Err(why) if by_enter && why != BadGroupName::Empty => {
                if let Some((what, then)) = text::wrong(why) {
                    self.tell(format!("{what} {then}"), true, cx);
                }
                return;
            }
            _ => return self.end_rename(window, cx),
        };
        self.end_rename(window, cx);
        if by_enter {
            self.be_still(window);
        }
        if to == from {
            return;
        }
        let sources = self.desk.read(cx).workspace().in_group(&from);
        let to = there.clone().unwrap_or(to);
        let command = Command::RenameGroup {
            from: from.clone(),
            to: to.clone(),
        };
        if let Err(why) = self.desk.update(cx, |desk, cx| desk.send(command, cx)) {
            return self.refuse(why, &sources, cx);
        }
        let names = [&from, &to].map(|one| foreign::name(one.as_str()));
        let (words, command) = match there {
            Some(_) => (
                text::joined(&names[0], &names[1]),
                Command::SetGroup {
                    sources: sources.clone(),
                    group: Some(from.clone()),
                },
            ),
            None => (
                text::renamed(&names[0], &names[1]),
                // Unlike the other command it takes along whether the group is folded.
                Command::RenameGroup {
                    from: to.clone(),
                    to: from.clone(),
                },
            ),
        };
        self.tell(words.clone(), false, cx);
        let undo = Undo {
            command,
            sources,
            folds: None,
            select: Key::group(&from),
        };
        self.done((words, String::new()), Some(undo), cx);
        self.look_at_all(cx);
        self.select_key(Some(&Key::group(&to)), cx);
    }

    pub(super) fn end_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.take() else {
            return;
        };
        let key = Key::group(&rename.group);
        self.place.heights.borrow_mut().remove(&key);
        if rename.field.focus_handle(cx).is_focused(window) {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Nothing draws the row any more, because it was scrolled away.
    pub(super) fn lost_the_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.rename.as_ref().map(|one| one.field.focus_handle(cx));
        if field.is_some_and(|field| field.is_focused(window)) {
            self.keep_name(false, window, cx);
        }
    }

    // ------------------------------------------------------------ what was done

    fn done(&mut self, (what, then): Words, undo: Option<Undo>, cx: &mut Context<Self>) {
        self.done = Some(Done {
            words: (what.into(), (!then.is_empty()).then(|| then.into())),
            undo,
            stood: standing(self.desk.read(cx).workspace()),
        });
        cx.notify();
    }

    /// Nothing has changed, and the person has to know why.
    fn refuse(&mut self, why: Rejection, sources: &[SourceId], cx: &mut Context<Self>) {
        // Anything else means that what was to change is no longer there.
        if why != Rejection::TooLate {
            return;
        }
        let workspace = self.desk.read(cx).workspace();
        let mut going = sources
            .iter()
            .filter(|one| workspace.removal(**one) == Some(Removal::UnderWay));
        let name = going.find_map(|one| workspace.source(*one));
        let name = name.map(|source: &std::sync::Arc<Source>| foreign::name(&source.name));
        let (what, then) = text::refused(name.as_deref());
        self.tell(format!("{what}. {then}"), true, cx);
        self.done((what, then), None, cx);
    }

    /// Answers whether there was something.
    pub(super) fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(undo) = self.done.as_mut().and_then(|done| done.undo.take()) else {
            return false;
        };
        self.done = None;
        let sent = self.desk.update(cx, |desk, cx| desk.send(undo.command, cx));
        if let Err(why) = sent {
            self.refuse(why, &undo.sources, cx);
            return true;
        }
        if let Some(folds) = undo.folds {
            self.change_folds(|folded| folded.push(folds), cx);
        }
        self.tell(text::says::UNDONE.to_owned(), false, cx);
        self.look_at_all(cx);
        let at = match undo.select {
            Key::Source(source) => self.row_for(source),
            key => self.at(&key),
        };
        self.select(at, cx);
        true
    }

    /// Takes the words away. Answers whether there were any.
    pub(super) fn forget_done(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.done.take().is_some()
    }

    pub(super) fn foot_of_groups(&self) -> Option<Foot> {
        let done = self.done.as_ref()?;
        let undo = done.undo.as_ref();
        Some(Foot {
            title: Some(done.words.0.clone()),
            text: done.words.1.clone().into_iter().collect(),
            code: None,
            buttons: undo
                .map(|_| Button::new(text::UNDO, Act::Undo))
                .into_iter()
                .collect(),
        })
    }

    // ------------------------------------------------------------ drawing

    /// The row of the group whose name is being written.
    pub(super) fn draw_rename(
        &self,
        row: &Row,
        rename: &Rename,
        look: Look,
        cx: &Context<Self>,
    ) -> AnyElement {
        let palette = theme::palette(cx);
        let key = row.key();
        let wrong = GroupName::new(&rename.typed).err().and_then(text::wrong);
        let is_wrong = wrong.is_some();
        let joins = self.joins(cx).map(|there| {
            let [there, old] = [&there, &rename.group].map(|one| foreign::name(one.as_str()));
            (Tone::Plain, text::exists(&there, &old))
        });
        let hint = wrong.map(|words| (Tone::Error, words)).or(joins);
        let (heights, measured) = (self.place.heights.clone(), key.clone());
        let field = parts::field(&rename.field, cx)
            .id("group-name")
            .aria_label(text::NAME)
            .px(px(6.))
            .when(is_wrong, |field| field.border_color(palette.error));
        let icon = match row.open {
            Some(true) => IconName::ChevronDown,
            _ => IconName::ChevronRight,
        };
        let row = v_flex()
            .id(key.id())
            .map(|element| self.accessible(element, row, look))
            .test_support()
            .w_full()
            .border_t_1()
            .border_color(palette.line)
            .on_prepaint(move |bounds, _, _| {
                let mut heights = heights.borrow_mut();
                heights.insert(measured.clone(), bounds.size.height);
            });
        let line = h_flex()
            .h(HEADING - px(1.))
            .px(px(12.))
            .gap(px(6.))
            .child(parts::small(icon).text_color(palette.text_3))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    // Before the kit's field, which ends a composition with it and lets it go on to us.
                    .capture_action(cx.listener(|tree, _: &Escape, window, cx| {
                        let rename = tree.rename.as_ref();
                        if rename.is_some_and(|it| !it.field.read(cx).is_composing()) {
                            cx.stop_propagation();
                            tree.end_rename(window, cx);
                        }
                    }))
                    .child(Styled::h(field, px(22.))),
            );
        row.child(line)
            .children(hint.map(|(tone, words)| {
                div()
                    .pt(px(5.))
                    .pr(px(12.))
                    .pb(px(8.))
                    .pl(px(32.))
                    .text_size(tokens::size::BODY)
                    .child(note("group-name-note", tone, &words, palette))
            }))
            .into_any_element()
    }
}

/// At the end of the row of a folded group, in the place of the number.
pub(super) fn needs(group: &Group, palette: &Palette) -> Option<AnyElement> {
    let (_, strongest) = group.needs.first()?;
    let asks = group
        .needs
        .iter()
        .filter(|(_, need)| need.is_for_a_person());
    let words: SharedString = match (asks.count(), strongest) {
        (asks @ 2.., _) => text::need_you(asks).into(),
        (_, Need::Lost) => text::ONE_LOST.into(),
        (_, Need::NotRead) => text::ONE_NOT_READ.into(),
        (_, Need::Password) => text::PASSWORD.into(),
        (_, Need::Removing) => text::REMOVING.into(),
        (_, Need::Reading) => text::READING.into(),
    };
    let mark = match strongest {
        Need::Lost | Need::NotRead => parts::small(IconName::CircleAlert)
            .text_color(palette.error)
            .into_any_element(),
        // As dark as the name, because there is something to do.
        Need::Password => parts::small(IconName::Key)
            .text_color(palette.text)
            .into_any_element(),
        Need::Removing | Need::Reading => div()
            .id("reading")
            .test_support()
            .flex_none()
            .child(parts::ring("ring"))
            .into_any_element(),
    };
    Some(
        h_flex()
            .id("group-needs")
            .role(Role::Label)
            .aria_label(words.clone())
            .test_support()
            .flex_none()
            .ml_auto()
            .gap(px(5.))
            .text_size(tokens::size::META)
            .font_weight(FontWeight::NORMAL)
            .text_color(palette.text_2)
            .child(mark)
            .child(words)
            .into_any_element(),
    )
}

/// What the tooltip and a screen reader say about one source in a folded group.
pub(super) fn what(need: Need) -> &'static str {
    match need {
        Need::Lost => text::LOST,
        Need::NotRead => text::NOT_READ,
        Need::Password => text::WAITS,
        Need::Removing => text::REMOVING,
        Need::Reading => text::READING,
    }
}
