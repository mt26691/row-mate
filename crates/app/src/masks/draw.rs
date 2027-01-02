//! How the page of one source looks: "Masked columns" in `first-agent`.

use super::{
    known::{Known, Row, Which},
    page::{Page, PageEvent, Progress, SLOWLY},
    words,
};
use crate::{
    agents::marked,
    errors::foreign,
    parts::{
        self, Tone, bold,
        find::{self, Findable},
        hidden::written_out,
        note, quiet,
        rest::Keys,
        said,
    },
    sources::Choices,
    strings::{masks as text, sources::environment_label},
    tabs::ago,
    theme::{self, tokens},
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, Focusable, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    TestSupportExt, Window,
    assets::IconName,
    component::{
        ActiveTheme, Disableable, button::ButtonVariants, h_flex, input::MoveDown,
        live_region::LiveRegion, scroll::ScrollableElement, v_flex,
    },
    div,
    prelude::FluentBuilder,
    px, relative, uniform_list,
};
use std::ops::Range;
use tandem_core::{AgentMode, AgentsState, Environment, Source, StoreError};

/// Two lines: a long name and a long reason need them.
const ROW: f32 = 42.;
/// Of the first column. The reason has the rest.
const NAMES: f32 = 0.42;
const ACT: f32 = 92.;
/// Every kind of columns, and last the one that is not always there.
const WHICH: [(Which, &str); 4] = [
    (Which::Masked, text::MASKED),
    (Which::Shown, text::SHOWN),
    (Which::All, text::ALL),
    (Which::New, text::NEW),
];

impl Page {
    /// On which source, and when its columns were read.
    fn draw_bar(&self, source: &Source, known: &Known, cx: &Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let name = SharedString::from(foreign::name(&source.name));
        let workspace = self.desk.read(cx).workspace();
        let masked = workspace.masked_columns(source.id);
        let reads = masked.is_some_and(|masked| masked.is_being_read());
        let checked = match &known.list {
            _ if reads => text::CHECKING.to_owned(),
            Some(list) => text::checked(ago(list.at)),
            None => text::NEVER_CHECKED.to_owned(),
        };
        h_flex()
            .flex_none()
            .h(px(36.))
            .px(px(10.))
            .gap(px(8.))
            .border_b_1()
            .border_color(palette.line)
            .bg(palette.chrome)
            .child(
                h_flex()
                    .min_w_0()
                    .gap(px(6.))
                    .child(parts::small(IconName::Database).text_color(palette.text_3))
                    .child(
                        said("masks-source", Role::Label, name.clone())
                            .min_w_0()
                            .truncate()
                            .child(name),
                    )
                    .child(parts::environment(
                        "masks-environment".into(),
                        source.environment,
                        environment_label(source.environment),
                        palette,
                    )),
            )
            .child(div().flex_1())
            .child(quiet("masks-checked", checked, palette).flex_none())
            .child(
                parts::button("masks-check", text::CHECK_AGAIN)
                    .disabled(reads)
                    .on_click(cx.listener(|page, _, _, cx| page.check_again(cx))),
            )
    }

    /// What somebody has to know before they read the list.
    fn draw_notes(&self, source: &Source, known: &Known, cx: &Context<Self>) -> Vec<AnyElement> {
        let palette = theme::palette(cx);
        let workspace = self.desk.read(cx).workspace();
        let name = foreign::name(&source.name);
        let line = |words: AnyElement| {
            h_flex()
                .flex_none()
                .px(px(10.))
                .py(px(8.))
                .gap(px(12.))
                .rounded(tokens::radius::CONTROL)
                .bg(palette.hover)
                .child(div().flex_1().min_w_0().child(words))
        };
        let mut notes = Vec::new();
        if workspace.agents_state() == AgentsState::Stopped(StoreError::NotReadable) {
            let words = crate::strings::agents::not_readable();
            notes.push(note("masks-stopped", Tone::Warning, &words, palette).into_any_element());
        }
        if workspace.agent_mode(source.id) == AgentMode::Off {
            let words = note("masks-off", Tone::Plain, &text::off(&name), palette);
            let label = match source.environment {
                Environment::Production => crate::strings::agents::LET_IN_ASKS,
                _ => crate::strings::agents::LET_IN,
            };
            let let_in = parts::button("masks-let-in", label)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PageEvent::LetIn)));
            notes.push(
                line(words.into_any_element())
                    .child(let_in)
                    .into_any_element(),
            );
        }
        let masked = workspace.masked_columns(source.id);
        let reads = masked.is_some_and(|masked| masked.is_being_read());
        // Its button stays while that is done, and keeps the keyboard. What came in its place would get a second Enter.
        let tries = reads && self.tries_again;
        if self.error(cx).is_some() || tries {
            let words = match tries {
                true => note("masks-read", Tone::Plain, &text::being_read(), palette),
                false => note(
                    "masks-not-read",
                    Tone::Error,
                    &text::not_read(&name),
                    palette,
                ),
            };
            let last = known
                .list
                .as_ref()
                .map(|list| quiet("masks-last", text::last_list(ago(list.at)), palette).mt(px(2.)));
            let again = parts::button("masks-try-again", text::TRY_AGAIN)
                .disabled(tries)
                .on_click(cx.listener(|page, _, _, cx| page.check_again(cx)));
            let words = v_flex().child(words).children(last);
            notes.push(
                line(words.into_any_element())
                    .child(again)
                    .into_any_element(),
            );
        } else if reads && known.list.is_none() {
            let words = note("masks-read", Tone::Plain, &text::being_read(), palette);
            notes.push(line(words.into_any_element()).into_any_element());
        }
        // Made with the rows, a moment after the list is there.
        let news = self.rows.news.as_ref().filter(|_| known.has_new_tables());
        notes.extend(news.map(|news| {
            let words = note("masks-new", Tone::Plain, news, palette);
            let look = (self.which != Which::New).then(|| {
                parts::button("masks-look-at-new", text::LOOK_AT_NEW).on_click(cx.listener(
                    |page, _, window, cx| {
                        page.choose(Which::New, cx);
                        // The button goes.
                        page.rest(window, cx);
                    },
                ))
            });
            line(words.into_any_element())
                .children(look)
                .into_any_element()
        }));
        notes
    }

    fn draw_filter(&self, known: &Known, window: &Window, cx: &Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let page = cx.weak_entity();
        let all: &'static [(Which, &'static str)] =
            match known.has_new_tables() || self.which == Which::New {
                true => &WHICH,
                false => &WHICH[..3],
            };
        let choices = Choices {
            id: "masks-which",
            name: text::WHICH.into(),
            all,
            on: Some(self.which),
            open: true,
            wrong: false,
        };
        let choices = choices.draw(
            &self.choices,
            move |which, _, cx| {
                // Otherwise the page is gone.
                let _ = page.update(cx, |page, cx| page.choose(which, cx));
            },
            palette,
            window,
            cx,
        );
        // Without a list nobody knows how many are masked.
        let is_known = self.which != Which::Masked || known.list.is_some();
        let is_ready = self.shown == Some(self.which) && is_known;
        let count = is_ready.then(|| text::found(self.found.len(), self.rows.all.len()));
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap(px(10.))
            .child(
                div().w(px(280.)).child(
                    parts::field(&self.field, cx)
                        .h(px(26.))
                        .id("masks-filter")
                        .aria_label(text::FILTER)
                        .prefix(parts::small(IconName::Search).text_color(palette.text_3)),
                ),
            )
            .child(choices)
            .child(div().flex_1())
            .children(count.map(|count| quiet("masks-count", count, palette)))
    }

    /// What is missing in a list of every column.
    fn draw_progress(&self, progress: &Progress, cx: &Context<Self>) -> Option<Div> {
        let palette = theme::palette(cx);
        let reads = progress.is_under_way().then(|| match progress.all {
            Some(all) => text::reading(progress.done, all),
            None => text::READING_LIST.to_owned(),
        });
        let mut missing = Vec::new();
        if progress.list_failed {
            missing.push(text::LIST_NOT_READ.to_owned());
        }
        if !progress.failed.is_empty() {
            missing.push(text::schemas_not_read(&progress.failed.join(", ")));
        }
        // As with the columns, its button stays until that is done.
        let repeats = self.reads_again && progress.is_under_way();
        let can_repeat = !missing.is_empty() || repeats;
        if !progress.no_access.is_empty() {
            missing.push(text::no_access(&progress.no_access.join(", ")));
        }
        if reads.is_none() && missing.is_empty() {
            return None;
        }
        let again = can_repeat.then(|| {
            parts::button("masks-read-again", text::TRY_AGAIN)
                .disabled(repeats)
                .on_click(cx.listener(|page, _, _, cx| page.read_failed_again(cx)))
        });
        let ring = reads.is_some().then(|| parts::ring("masks-ring"));
        Some(
            h_flex()
                .flex_none()
                .gap(px(8.))
                .children(ring)
                .children(reads.map(|words| quiet("masks-reads", words, palette)))
                .child(match missing.is_empty() {
                    true => div().flex_1().into_any_element(),
                    false => quiet("masks-missing", missing.join(" "), palette)
                        .min_w_0()
                        .flex_1()
                        .into_any_element(),
                })
                .children(again),
        )
    }

    fn draw_list(&self, known: &Known, window: &Window, cx: &mut Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let frame = v_flex()
            .flex_1()
            .min_h(px(ROW * 3.))
            .overflow_hidden()
            .rounded(tokens::radius::CARD)
            .border_1()
            .border_color(match self.list.is_focused(window) {
                true => palette.human,
                false => palette.line_strong,
            });
        let Some(shown) = self.shown else {
            return frame;
        };
        if self.found.is_empty() {
            return frame.child(self.draw_none(shown, known, cx));
        }
        let head = |words: &'static str| div().font_weight(FontWeight::SEMIBOLD).child(words);
        let header = h_flex()
            .flex_none()
            .h(px(30.))
            .px(px(10.))
            .gap(px(16.))
            .border_b_1()
            .border_color(palette.line_strong)
            .child(head(text::COLUMN).w(relative(NAMES)))
            .child(head(text::WHY).flex_1());
        let (is_checked, words) = (known.list.is_some(), find::words(&self.typed));
        let draw = cx.processor(move |page: &mut Self, range: Range<usize>, window, cx| {
            let rows = range.filter_map(|at| {
                let row = page.row(at)?;
                Some(page.draw_row(at, row, is_checked, &words, window, cx))
            });
            rows.collect()
        });
        let rows = uniform_list("masks-rows", self.found.len(), draw)
            .track_scroll(&self.scroll)
            .size_full();
        frame.child(header).child(
            div()
                .id("masks-list")
                .role(Role::ListBox)
                .aria_label(text::LIST)
                .test_support()
                .track_focus(&self.list)
                .relative()
                .flex_1()
                .min_h_0()
                .on_key_down(cx.listener(Self::on_key))
                .child(rows)
                .vertical_scrollbar(&self.scroll),
        )
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        // So many are seen at once, and one of them stays when a page is turned.
        let page = (self.scroll.0.borrow().base_handle.bounds().size.height / px(ROW)) as usize;
        let page = page.saturating_sub(1).max(1);
        let key = event.keystroke.key.as_str();
        if self.keys == Keys::Nobody && !matches!(key, "home" | "end") {
            match key {
                "enter" | "space" => {}
                "up" | "down" | "pageup" | "pagedown" => self.step_to(self.at, cx),
                _ => return,
            }
            return cx.stop_propagation();
        }
        match key {
            "up" if self.at == 0 => self.field.update(cx, |field, cx| field.focus(window, cx)),
            "up" => self.step_to(self.at - 1, cx),
            "down" => self.step_to(self.at + 1, cx),
            "pageup" => self.step_to(self.at.saturating_sub(page), cx),
            "pagedown" => self.step_to(self.at + page, cx),
            "home" => self.step_to(0, cx),
            "end" => self.step_to(usize::MAX, cx),
            "enter" | "space" => self.act(self.at, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn draw_row(
        &self,
        at: usize,
        row: &Row,
        is_checked: bool,
        words: &[String],
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let palette = theme::palette(cx);
        let is_on = at == self.at && self.list.is_focused(window) && self.keys != Keys::Nobody;
        let table = words::table(&row.column.relation);
        let name = written_out(&row.column.name);
        let whole = words::column(&row.column);
        // The words were found in the whole name, and what stands on a line is a part of it.
        let found = Findable::new(&whole);
        let hits: Vec<_> = words.iter().filter_map(|word| found.find(word)).collect();
        let part = |from: usize, to: usize| -> Vec<Range<usize>> {
            let inside = hits.iter().map(|hit| hit.start.max(from)..hit.end.min(to));
            let inside = inside.filter(|hit| hit.start < hit.end);
            inside.map(|hit| hit.start - from..hit.end - from).collect()
        };
        let (in_table, in_name) = (part(0, table.len()), part(table.len() + 1, whole.len()));
        let (table, name) = (SharedString::from(table), SharedString::from(name));
        let why = SharedString::from(row.why(is_checked));
        let is_masked = row.is_masked();
        let act = parts::button(("masks-act", at), row.act())
            .ghost()
            .accessibility_label(text::act_on(row.act(), &whole))
            .tab_stop(false)
            .on_click(cx.listener(move |page, _: &ClickEvent, window, cx| {
                // The row would take it too and read itself out, over what became of it.
                cx.stop_propagation();
                page.hold(window, cx);
                page.act(at, cx);
            }));
        h_flex()
            .id(("masks-row", at))
            .role(Role::ListBoxOption)
            .aria_label(row.read_out(is_checked))
            .aria_position_in_set(at + 1)
            .aria_size_of_set(self.found.len())
            .aria_selected(at == self.at)
            .when(is_on, |row| row.aria_active_descendant())
            .test_support()
            .w_full()
            .h(px(ROW))
            .px(px(10.))
            .gap(px(16.))
            .line_height(relative(1.4))
            .when(at > 0, |row| row.border_t_1().border_color(palette.line))
            .map(|row| match is_on {
                true => row.bg(palette.human_tint),
                false => row.hover(|style| style.bg(palette.hover)),
            })
            .child(
                v_flex()
                    .w(relative(NAMES))
                    .min_w_0()
                    .font_family(cx.theme().mono_font_family.clone())
                    .font_features(theme::no_ligatures())
                    .child(
                        div()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis_middle()
                            .child(bold(&name, &in_name)),
                    )
                    .child(
                        div()
                            .text_size(tokens::size::META)
                            .text_color(palette.text_2)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis_middle()
                            .child(bold(&table, &in_table)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .line_clamp(2)
                    .when(!is_masked, |why| why.text_color(palette.text_3))
                    .child(why.clone()),
            )
            .child(div().flex_none().w(px(ACT)).flex().justify_end().child(act))
            // Both can be longer than there is room for.
            .tooltip(move |window, cx| {
                parts::tip(
                    "masks-tip",
                    vec![whole.clone(), why.to_string()],
                    window,
                    cx,
                )
            })
            .on_click(cx.listener(move |page, _, window, cx| {
                page.hold(window, cx);
                page.step_to(at, cx);
            }))
            .into_any_element()
    }

    /// In the place of the rows.
    fn draw_none(&self, shown: Which, known: &Known, cx: &Context<Self>) -> Div {
        let palette = theme::palette(cx);
        let typed = self.typed.trim();
        let progress = self.progress(cx);
        let reads = progress.is_some_and(|progress| progress.is_under_way());
        let words = match shown {
            _ if !self.rows.all.is_empty() => text::none_found(typed),
            // Above it stands why.
            Which::Masked if known.list.is_none() => return div(),
            Which::All | Which::New if reads => return div(),
            Which::Masked => text::NONE_MASKED.to_owned(),
            Which::Shown => text::NONE_SHOWN.to_owned(),
            Which::All => text::NO_COLUMNS.to_owned(),
            Which::New if self.rows.new.is_empty() => text::NOTHING_NEW.to_owned(),
            Which::New => text::NEW_ARE_EMPTY.to_owned(),
        };
        let more = (shown != Which::All).then(|| {
            parts::button("masks-look-in-all", text::LOOK_IN_ALL)
                .on_click(cx.listener(|page, _, window, cx| page.mask_another(window, cx)))
        });
        v_flex()
            .items_center()
            .gap(px(8.))
            .px(px(16.))
            .py(px(24.))
            .child(
                said("masks-none", Role::Label, words.clone())
                    .text_color(palette.text_2)
                    .child(words),
            )
            .children(more)
    }

    /// The end of looking at new tables.
    fn draw_rest(&self, cx: &Context<Self>) -> Option<Div> {
        let palette = theme::palette(cx);
        let has_rows = self.shown == Some(Which::New) && !self.rows.new.is_empty();
        if self.which != Which::New || !has_rows {
            return None;
        }
        Some(
            h_flex()
                .flex_none()
                .gap(px(12.))
                .child(
                    quiet("masks-rest-means", text::LEAVE_REST_MEANS, palette)
                        .flex_1()
                        .min_w_0(),
                )
                .child(
                    parts::button("masks-rest", text::LEAVE_REST)
                        .on_click(cx.listener(|page, _, window, cx| page.leave_rest(window, cx))),
                ),
        )
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let Some(source) = self.its_source(cx) else {
            // The tabs close it in this moment.
            return div().into_any_element();
        };
        self.clock = Some(parts::draw_again_in(SLOWLY, cx));
        let known = self.known(cx);
        let edge = match source.environment {
            Environment::Production => palette.production.into(),
            _ => gpui_kit::transparent_black(),
        };
        let name = foreign::name(&source.name);
        let progress = self.progress(cx);
        let another = parts::plain_button("masks-another", text::MASK_ANOTHER)
            .child(
                h_flex()
                    .gap(px(6.))
                    .text_size(tokens::size::BODY)
                    .child(parts::small(IconName::Plus))
                    .child(text::MASK_ANOTHER),
            )
            .on_click(cx.listener(|page, _, window, cx| page.mask_another(window, cx)));
        let title = h_flex()
            .flex_none()
            .items_start()
            .gap(px(16.))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        said("masks-title", Role::Heading, text::TITLE)
                            .text_size(tokens::size::TITLE)
                            .line_height(relative(1.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text::TITLE),
                    )
                    .child(marked("masks-means", text::MEANS, cx).text_color(palette.text_2)),
            )
            .child(another);
        let problem = self.problem.as_ref();
        let problem = problem.map(|words| note("masks-problem", Tone::Error, words, palette));
        let (number, told) = self.told.clone();
        let content = v_flex()
            .flex_1()
            .min_h_0()
            .p(px(20.))
            .gap(px(12.))
            .child(title)
            .children(self.draw_notes(&source, &known, cx))
            .children(problem)
            .child(self.draw_filter(&known, window, cx))
            .children(progress.and_then(|progress| self.draw_progress(&progress, cx)))
            .child(self.draw_list(&known, window, cx))
            .children(self.draw_rest(cx))
            .child(
                quiet("masks-always", text::ALWAYS, palette)
                    .flex_none()
                    .text_size(tokens::size::META)
                    .line_height(relative(1.5)),
            );
        v_flex()
            .id("masks")
            .role(Role::Form)
            .aria_label(text::page(&name))
            .test_support()
            .track_focus(&self.around)
            .size_full()
            .border_l(px(3.))
            .border_color(edge)
            .text_size(tokens::size::BODY)
            .line_height(relative(tokens::line::UI))
            // From the field into the list, as in every list with a field above it.
            .capture_action(cx.listener(|page, _: &MoveDown, window, cx| {
                let field = page.field.read(cx);
                if field.focus_handle(cx).is_focused(window) && !field.is_composing() {
                    cx.stop_propagation();
                    page.go_to_list(window, cx);
                }
            }))
            .child(self.draw_bar(&source, &known, cx))
            .child(content)
            .when(number > 0, |page| {
                page.child(
                    div()
                        .id("masks-told")
                        .aria_label(told.clone())
                        .test_support()
                        .absolute()
                        .size_0()
                        .overflow_hidden()
                        .child(LiveRegion::new(("masks-news", number), told)),
                )
            })
            .into_any_element()
    }
}
