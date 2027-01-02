//! The two sides of the window, each with its own bar and its own tab on top.
//!
//! Which tab is on which side and which side has the focus is in the workspace. There is a split as long as there is a
//! tab on the right, and without one the left side is all there is.

use super::{
    Place, Tabs,
    bar::{self, Bar},
};
use crate::{
    parts::edge,
    shell::fit::Fit,
    strings::window as text,
    theme::{self, tokens::Palette},
};
use gpui_kit::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, DragMoveEvent, Entity, FocusHandle,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    Stateful, StatefulInteractiveElement, StyleRefinement, Styled, Subscription, TestSupportExt,
    Window,
    base::ObservedElement,
    component::{WindowExt, h_flex, menu::ShowContextMenu, v_flex},
    deferred, div, px,
};
use tandem_core::{Command, Layout, Reply, Side, SourceId, TabId, TabText, Within};

/// What one side has for itself.
pub(super) struct Half {
    pub(super) bar: Entity<Bar>,
    around: FocusHandle,
    /// Around what is on top, without the question that can cover it.
    pub(super) below: FocusHandle,
    _events: [Subscription; 4],
}

/// The line between the two.
#[derive(Clone, Copy)]
struct Divider;

impl edge::Moves for Divider {
    const ID: &'static str = "divider";
}

impl Half {
    pub(super) fn new(side: Side, window: &mut Window, cx: &mut Context<Tabs>) -> Self {
        let tabs = cx.entity();
        let bar = cx.new(|cx| Bar::new(&tabs, side, cx));
        let around = cx.focus_handle();
        let below = cx.focus_handle();
        let events = [
            cx.subscribe_in(&bar, window, move |tabs, _, event, window, cx| {
                tabs.on_bar(side, event, window, cx);
            }),
            cx.on_focus_in(&around, window, move |tabs, window, cx| {
                tabs.look_at(side, cx);
                // The press was for something that takes no focus.
                if tabs.half(side).around.is_focused(window) {
                    tabs.take_focus(window, cx);
                }
            }),
            cx.on_focus_in(&below, window, move |tabs, window, cx| {
                tabs.entered(side, window, cx);
            }),
            cx.on_focus_out(&below, window, move |tabs, event, window, cx| {
                // It can also have gone with a tab that is not on top any more.
                let there = event.blurred.upgrade();
                if there.is_some_and(|field| field.is_rendered(window)) {
                    tabs.left(side, event.blurred, cx);
                }
            }),
        ];
        Self {
            bar,
            around,
            below,
            _events: events,
        }
    }
}

impl Tabs {
    pub(super) fn half(&self, side: Side) -> &Half {
        &self.halves[side as usize]
    }

    fn layout<'a>(&self, cx: &'a App) -> &'a Layout {
        self.desk.read(cx).workspace().layout()
    }

    /// The sides that are there.
    pub(super) fn sides(&self, cx: &App) -> &'static [Side] {
        match self.layout(cx).right {
            Some(_) => &[Side::Left, Side::Right],
            None => &[Side::Left],
        }
    }

    /// The side that the person works on.
    pub(super) fn side(&self, cx: &App) -> Side {
        self.layout(cx).focused
    }

    /// Where something stands that was put on this side, which may be gone since.
    pub(super) fn still(&self, side: Side, cx: &App) -> Side {
        match self.sides(cx).contains(&side) {
            true => side,
            false => Side::Left,
        }
    }

    /// Whether the list of all tabs is open on this side.
    pub(super) fn lists(&self, side: Side, cx: &App) -> bool {
        let list = self.list.as_ref();
        list.is_some_and(|open| self.still(open.side, cx) == side)
    }

    /// The side and the tab that has the focus in a bar.
    pub(super) fn in_bar(&self, window: &Window, cx: &App) -> Option<(Side, Place)> {
        let mut sides = [Side::Left, Side::Right].into_iter();
        sides.find_map(|side| Some((side, self.half(side).bar.read(cx).focused(window)?)))
    }

    /// Whether the focus is on something that is not drawn any more, apart from the tabs themselves.
    pub(super) fn focus_went_with_a_side(&self, window: &Window, cx: &App) -> bool {
        if let Some((side, place)) = self.in_bar(window, cx) {
            return self.still(side, cx) != side || !self.places(side, cx).contains(&place);
        }
        let split = self.sides(cx).contains(&Side::Right);
        let right = self.half(Side::Right);
        let beside = self.panes.values();
        let mut beside = beside.filter(|pane| pane.read(cx).has_focus(window, cx));
        let on_the_right = right.around.contains_focused(window, cx) && beside.next().is_none();
        !split && (self.divider.is_focused(window) || on_the_right)
    }

    /// Whether this is the frame around a side or below its bar. Only what is in there can use the focus.
    pub(crate) fn passes_on(&self, frame: &FocusHandle) -> bool {
        let mut halves = self.halves.iter();
        halves.any(|half| half.around == *frame || half.below == *frame)
    }

    pub(super) fn focus_is_on_the_other_side(&self, window: &Window, cx: &App) -> bool {
        let other = self.half(self.side(cx).other());
        other.around.contains_focused(window, cx)
    }

    /// Makes this the side that the person works on. The focus is not moved.
    pub(super) fn look_at(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.sides(cx).contains(&side) {
            self.desk.update(cx, |desk, cx| {
                desk.change_layout(|layout| layout.focused = side, cx);
            });
        }
    }

    pub(super) fn go_to_other_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let other = self.side(cx).other();
        if self.sides(cx).contains(&other) {
            self.list = None;
            self.look_at(other, cx);
            self.take_focus(window, cx);
        }
    }

    /// The source of the empty tab that comes on the other side, because this tab is the only one. `None` if there is
    /// no source at all.
    pub(super) fn beside(&self, only: TabId, cx: &App) -> Option<SourceId> {
        let workspace = self.desk.read(cx).workspace();
        let own = workspace.tab(only)?.source;
        let own = workspace.source(own).map(|source| source.id);
        own.or_else(|| self.next_source(cx))
    }

    pub(super) fn move_over(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let in_bar = self.in_bar(window, cx).is_some();
        let workspace = self.desk.read(cx).workspace();
        let Some(side) = workspace.tab(tab).map(|tab| tab.side.other()) else {
            return;
        };
        let moved = match workspace.tabs().len() {
            // Moved itself, it would leave nothing behind, and there would be no split.
            1 => {
                let Some(source) = self.beside(tab, cx) else {
                    return;
                };
                let open = Command::OpenTab {
                    source,
                    title: None,
                    text: TabText::from(""),
                };
                let reply = self.desk.update(cx, |desk, cx| desk.send(open, cx));
                let Ok(Reply::TabOpened { tab, .. }) = reply else {
                    return;
                };
                tab
            }
            _ => tab,
        };
        self.put(moved, side, usize::MAX, cx);
        self.turn_to(Place::Tab(moved), window, cx);
        if in_bar {
            let bar = self.half(self.side(cx)).bar.clone();
            bar.update(cx, |bar, cx| {
                bar.take_focus(Place::Tab(moved), window, cx);
            });
        }
    }

    // ------------------------------------------------------------ the divider

    /// So wide becomes the left side, as far as both sides have room.
    fn divide(&mut self, left: f32, window: &Window, cx: &mut Context<Self>) {
        if let Some(divider) = Fit::now(window, self.layout(cx)).divider_at(left) {
            self.share(divider, cx);
        }
    }

    fn share(&mut self, divider: Within<200, 800>, cx: &mut Context<Self>) {
        self.desk.update(cx, |desk, cx| {
            desk.change_layout(|layout| layout.divider = divider, cx);
        });
    }

    fn share_equally(&mut self, cx: &mut Context<Self>) {
        self.share(Layout::default().divider, cx);
    }

    fn step_divider(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let left = Fit::now(window, self.layout(cx)).side(Side::Left);
        match edge::step(event) {
            Some(by) => self.divide(left + by, window, cx),
            None if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() => {
                self.share_equally(cx);
            }
            None => return,
        }
        cx.stop_propagation();
    }

    fn draw_divider(
        &self,
        fit: &Fit,
        palette: &Palette,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (least, most) = fit.divider_within();
        let left = fit.side(Side::Left);
        let says = edge::Says {
            name: text::DIVIDER,
            now: left,
            least,
            most,
        };
        let click = cx.listener(|tabs, event: &ClickEvent, _, cx| {
            if event.click_count() == 2 {
                tabs.share_equally(cx);
            }
        });
        let line = Some(palette.line_strong);
        let focus = Some(&self.divider);
        edge::edge(Divider, &says, line, focus, window, palette, |edge| {
            edge.on_click(click)
        })
        .left(px(left))
        .on_key_down(cx.listener(Self::step_divider))
    }

    // ------------------------------------------------------------ drawing

    /// Everything but what lies over it.
    pub(super) fn draw(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let fit = Fit::now(window, self.layout(cx));
        let row = h_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .tab_group();
        // The divider comes between them for the keyboard, and is drawn over both.
        match fit.left {
            None => row.child(self.draw_side(Side::Left, cx).flex_1()),
            Some(left) => {
                let sides = [
                    self.draw_side(Side::Left, cx).w(px(left)),
                    // The line is on its first pixel.
                    self.draw_side(Side::Right, cx).flex_1().pl(px(1.)),
                ];
                row.on_drag_move(
                    cx.listener(|tabs, event: &DragMoveEvent<Divider>, window, cx| {
                        let x = event.event.position.x - event.bounds.left();
                        tabs.divide(f32::from(x), window, cx);
                    }),
                )
                .children(sides)
                .child(self.draw_divider(&fit, palette, window, cx))
            }
        }
        .into_any_element()
    }

    fn draw_side(&self, side: Side, cx: &Context<Self>) -> ObservedElement<Stateful<Div>> {
        // Drawn only when it changes itself. A key in the editor does not have to lay out sixty tabs.
        let bar = self.half(side).bar.clone().cached(
            StyleRefinement::default()
                .w_full()
                .h(bar::HEIGHT)
                .flex_none(),
        );
        let list = self
            .list
            .as_ref()
            .filter(|open| self.still(open.side, cx) == side);
        let list = list.map(|open| {
            let place = div().absolute().top(px(36.)).right(px(6.));
            deferred(place.child(open.list.clone()))
        });
        v_flex()
            // Both sides have the same parts, and a program that looks for one begins here.
            .id(match side {
                Side::Left => "side-left",
                Side::Right => "side-right",
            })
            .test_support()
            .track_focus(&self.half(side).around)
            .tab_group()
            .tab_index(match side {
                Side::Left => 1,
                Side::Right => 3,
            })
            .tab_stop(false)
            .relative()
            .flex_none()
            .min_w_0()
            .child(Self::handle_menu_key(div().flex_none(), cx).child(bar))
            .child(self.draw_top(side, cx))
            .children(list)
    }

    /// What is on top of this side.
    fn draw_top(&self, side: Side, cx: &Context<Self>) -> Div {
        let top = self.top_of(side, cx);
        let below: AnyElement = match top {
            Place::Tab(top) => match self.panes.get(&top) {
                Some(pane) => pane.clone().into_any_element(),
                // `follow` makes one for every tab that comes to the top.
                None => div().into_any_element(),
            },
            Place::Form(form) => match self.page(form) {
                Some(form) => form.view().into_any_element(),
                None => div().into_any_element(),
            },
            Place::Nothing => self.nothing.clone().into_any_element(),
            Place::Start => self.start.clone().into_any_element(),
        };
        let mut below = v_flex().flex_1().min_h_0().child(below);
        if matches!(top, Place::Tab(_)) {
            // The text has a menu too, and it gets the key first. All of it has keys of its own.
            below = Self::handle_menu_key(below, cx).capture_action(cx.listener(
                |tabs, _: &ShowContextMenu, window, cx| {
                    if window.focused_input(cx).is_some() && tabs.menu_by_key(window, cx) {
                        cx.stop_propagation();
                    }
                },
            ));
        }
        // Much in there takes no focus, and a person who presses it works there all the same.
        self.covered(side, top, below, cx)
            .capture_any_mouse_down(
                cx.listener(move |tabs, event: &MouseDownEvent, window, cx| {
                    if event.button == MouseButton::Left && tabs.side(cx) != side {
                        tabs.look_at(side, cx);
                        tabs.take_focus(window, cx);
                    }
                }),
            )
    }
}
