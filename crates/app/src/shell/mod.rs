//! The window: title bar, sidebar, tabs and status bar. Each of them has a folder of its own and draws itself.
//!
//! | File | |
//! | --- | --- |
//! | `fit` | what has room beside what |
//! | `place` | where the window opens, and where it was |
//! | `storage` | the line that says that nothing is being saved |
//! | `leaving` | the questions before quitting |
//! | `agents` | what the disk does not have of the decisions about agents, in words |
//! | `opening` | what stands in the window until the data is there, and if it never comes |

mod agents;
pub mod fit;
mod leaving;
mod opening;
mod place;
mod storage;

use crate::{
    agents::Title,
    commands::window as commands,
    desk::{Desk, NoWiring, Wiring},
    parts::edge,
    sidebar::Sidebar,
    status::Status,
    strings::window as text,
    tabs::Tabs,
    theme,
};
use fit::Fit;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, DragMoveEvent, Entity, FocusHandle,
    FocusOutEvent, Focusable, FontWeight, Global, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Pixels, Render, Size, StatefulInteractiveElement, Styled, Subscription, Task,
    TestSupportExt, WeakEntity, Window, WindowDecorations, WindowOptions,
    base::ResizeHandle,
    component::{TitleBar, h_flex, tooltip::Tooltip, v_flex},
    div, point,
    prelude::FluentBuilder,
    px, relative, size,
};
use leaving::{Leaving, Next};
use std::{
    pin::Pin,
    task::{self, Poll, Waker},
    time::Duration,
};
use storage::Storage;
use tandem_core::{Event, Layout, WindowPlace};
use theme::tokens;

pub use opening::SAYS_SO_AFTER;

/// Everything still fits at this size, see `design/DESIGN.md`.
pub const SMALLEST: Size<Pixels> = size(px(1240.), px(680.));
const FIRST: Size<Pixels> = size(px(1440.), px(900.));
const TITLE_BAR: Pixels = px(40.);

/// While a window is moved, or fills the screen, several things are told one after the other, and only together they are
/// right.
const IS_THERE_AFTER: Duration = Duration::from_millis(250);

/// `place` is where the window was. Without one it opens in the middle of the screen.
pub fn window_options(place: Option<&WindowPlace>, cx: &App) -> WindowOptions {
    let mut options = TitleBar::window_options();
    if let Some(titlebar) = &mut options.titlebar {
        titlebar.title = Some(text::TITLE.into());
        // Centres the three buttons of macOS in our bar, which is higher than the kit's.
        titlebar.traffic_light_position = Some(point(px(12.), px(13.)));
    }
    (options.display_id, options.window_bounds) = place::open_at(place, cx);
    options.window_min_size = Some(SMALLEST);
    options.app_id = Some("tandem".into());
    // Without this, Linux puts its own title bar above ours. Where that cannot be had, GPUI takes the system's.
    options.window_decorations = Some(WindowDecorations::Client);
    options
}

/// The content of the one window.
pub struct Shell {
    focus: FocusHandle,
    inside: Inside,
    place: WindowPlace,
    moves: Option<Moves>,
    _changes: [Subscription; 3],
}

/// The window is being moved.
struct Moves {
    to: WindowPlace,
    _until: Task<()>,
}

/// What stands below the title bar.
enum Inside {
    Waiting {
        slow: bool,
        _for: Option<[Task<()>; 2]>,
    },
    Refused {
        why: NoWiring,
        /// Of the button that has the focus.
        quit: FocusHandle,
    },
    Work(Box<Parts>),
}

struct Parts {
    desk: Entity<Desk>,
    storage: Entity<Storage>,
    sidebar: Entity<Sidebar>,
    tabs: Entity<Tabs>,
    status: Entity<Status>,
    /// How agents are, in the title bar.
    agents: Entity<Title>,
    /// Somebody wants to quit, and something of theirs would be lost.
    leaving: Option<Leaving>,
    /// The person wants to see the sidebar although there is no room for it. Then it lies over the left side.
    called: bool,
    /// Around the tabs.
    centre: FocusHandle,
    /// What lay around that which has just lost the focus, and is still there.
    near: Option<FocusHandle>,
    /// Of the edge of the sidebar.
    edge: FocusHandle,
    _events: [Subscription; 7],
}

/// Where the sidebar is, and how wide.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Beside(f32),
    Over(f32),
    Hidden,
}

#[derive(Clone, Copy)]
struct SidebarEdge;

impl edge::Moves for SidebarEdge {
    const ID: &'static str = "sidebar-edge";
}

impl Parts {
    fn shown(&self, window: &Window, cx: &App) -> Shown {
        let layout = self.layout(cx);
        match Fit::now(window, layout).sidebar {
            Some(width) => Shown::Beside(width),
            None if self.called => Shown::Over(fit::wide(layout.sidebar)),
            None => Shown::Hidden,
        }
    }

    fn layout<'a>(&self, cx: &'a App) -> &'a Layout {
        self.desk.read(cx).workspace().layout()
    }
}

/// For what comes from outside of the window, such as the menu.
struct Open(AnyWindowHandle, WeakEntity<Shell>);

impl Global for Open {}

/// Somebody wants to quit, wherever they said so. Asks them first if something would be lost.
pub(crate) fn quit(cx: &mut App) {
    // With a key it is the window that says so, and nothing else gets at it until it is done.
    cx.defer(|cx| {
        let open = cx.try_global::<Open>();
        let Some((window, shell)) = open.map(|Open(window, shell)| (*window, shell.clone())) else {
            return cx.quit();
        };
        let closes = window.update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.close(window, cx))
        });
        if !matches!(closes, Ok(Ok(()))) {
            cx.quit();
        }
    });
}

/// What is left to do when the window is there.
pub(crate) fn opened(place: Option<&WindowPlace>, window: &Window, cx: &App) {
    place::fill(place, window, cx);
}

impl Shell {
    /// The window can be seen at once, and its content follows when `wiring` is there.
    pub fn open(
        wiring: impl Future<Output = Result<Wiring, NoWiring>> + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let appearance = theme::follow_system(window, cx);
        let place = place::opened(window, cx);
        let shell = cx.new(|cx| Self {
            focus: cx.focus_handle(),
            inside: Inside::Waiting {
                slow: false,
                _for: None,
            },
            place,
            moves: None,
            _changes: [
                appearance,
                cx.observe_window_bounds(window, |shell: &mut Self, window, cx| {
                    shell.follow(window, cx);
                    shell.moved(window, cx);
                }),
                cx.on_release(|shell: &mut Self, cx| {
                    if let Some(moves) = shell.moves.take() {
                        shell.keep(moves.to, cx);
                    }
                }),
            ],
        });
        let this = shell.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let may_go = this.update(cx, |shell, cx| shell.may_go(window, cx));
            may_go.unwrap_or(true)
        });
        cx.set_global(Open(window.window_handle(), shell.downgrade()));
        shell.focus_handle(cx).focus(window, cx);
        shell.update(cx, |shell, cx| shell.wait(Box::pin(wiring), window, cx));
        shell
    }

    /// `None` while the data is not there.
    pub fn desk(&self) -> Option<&Entity<Desk>> {
        match &self.inside {
            Inside::Work(parts) => Some(&parts.desk),
            Inside::Waiting { .. } | Inside::Refused { .. } => None,
        }
    }

    fn wait(
        &mut self,
        mut wiring: Pin<Box<dyn Future<Output = Result<Wiring, NoWiring>>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Usually it is there by now, and then nobody sees an empty window first.
        let now = wiring
            .as_mut()
            .poll(&mut task::Context::from_waker(Waker::noop()));
        if let Poll::Ready(wiring) = now {
            return self.fill(wiring, window, cx);
        }
        let waiting = cx.spawn_in(window, async move |shell, cx| {
            let wiring = wiring.await;
            // Otherwise the window is gone.
            let _ = shell.update_in(cx, |shell, window, cx| shell.fill(wiring, window, cx));
        });
        let patience = cx.background_executor().timer(SAYS_SO_AFTER);
        let clock = cx.spawn(async move |shell, cx| {
            patience.await;
            let _ = shell.update(cx, |shell, cx| {
                if let Inside::Waiting { slow, .. } = &mut shell.inside {
                    *slow = true;
                    cx.notify();
                }
            });
        });
        self.inside = Inside::Waiting {
            slow: false,
            _for: Some([waiting, clock]),
        };
    }

    fn fill(
        &mut self,
        wiring: Result<Wiring, NoWiring>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.inside = match wiring {
            Ok(wiring) => Inside::Work(self.parts(wiring, window, cx).into()),
            Err(why) => Inside::Refused {
                why,
                quit: cx.focus_handle(),
            },
        };
        self.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn parts(&self, wiring: Wiring, window: &mut Window, cx: &mut Context<Self>) -> Parts {
        let desk = Desk::new(wiring, cx);
        let tabs = cx.new(|cx| Tabs::new(desk.clone(), window, cx));
        let storage = cx.new(|cx| Storage::new(desk.clone(), tabs.clone(), window, cx));
        let sidebar = cx.new(|cx| Sidebar::new(desk.clone(), tabs.clone(), window, cx));
        let (centre, around_sidebar) = (cx.focus_handle(), sidebar.read(cx).around());
        let events = [
            cx.subscribe_in(&desk, window, |shell, _, event, window, cx| {
                if matches!(event, Event::LayoutChanged) {
                    shell.follow(window, cx);
                }
            }),
            cx.on_focus_in(&centre, window, |shell, window, cx| {
                let Inside::Work(parts) = &mut shell.inside else {
                    return;
                };
                if let Some(leaving) = parts.leaving.as_ref().filter(|leaving| leaving.asks()) {
                    return leaving.take_focus(window, cx);
                }
                parts.called = false;
                // The press was for something that takes no focus.
                if parts.centre.is_focused(window) {
                    parts.tabs.read(cx).focus_handle(cx).focus(window, cx);
                }
                cx.notify();
            }),
            cx.observe_in(&storage, window, |shell, _, window, cx| {
                shell.follow_leaving(window, cx);
            }),
            cx.on_focus_lost(window, |shell, window, cx| {
                if let Inside::Work(parts) = &mut shell.inside {
                    parts.near = window.focus_lost_restore_target(cx);
                }
            }),
            cx.on_focus_out(&centre, window, Self::lost),
            cx.on_focus_out(&around_sidebar, window, Self::lost),
            // What goes while the window is in the background tells nobody.
            cx.observe_window_activation(window, |shell, window, cx| {
                if window.is_window_active() {
                    shell.catch_focus(window, cx);
                }
            }),
        ];
        Parts {
            storage,
            sidebar,
            status: cx.new(|cx| Status::new(desk.clone(), tabs.clone(), cx)),
            agents: cx.new(|cx| Title::new(desk.clone(), tabs.clone(), cx)),
            tabs,
            desk,
            leaving: None,
            called: false,
            centre,
            near: None,
            edge: cx.focus_handle().tab_stop(true).tab_index(2),
            _events: events,
        }
    }

    /// Called for everything that loses the focus, also if somebody has moved it.
    fn lost(&mut self, event: FocusOutEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Whoever takes something away gives its focus to a neighbour, which can be drawn a moment later.
        cx.defer_in(window, move |shell, window, cx| {
            if window.focused(cx).is_none_or(|now| event.blurred == now) {
                shell.catch_focus(window, cx);
            }
        });
    }

    /// For what nobody has thought of: what had the focus is not drawn any more, and nobody has it now. No shortcut works
    /// then, and no key says anything. The nearest thing around it gets the focus and not the text, because the next key may
    /// be a second Enter for a button that has just gone.
    fn catch_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Inside::Work(parts) = &mut self.inside else {
            return;
        };
        let near = parts.near.take();
        if window
            .focused(cx)
            .is_some_and(|now| now.is_rendered(window))
        {
            return;
        }
        if let Some(leaving) = parts.leaving.as_ref().filter(|leaving| leaving.asks()) {
            return leaving.take_focus(window, cx);
        }
        let (sidebar, tabs) = (parts.sidebar.read(cx), parts.tabs.read(cx));
        match near.filter(|near| near.is_rendered(window)) {
            Some(near) if near == sidebar.around() => {
                let sidebar = parts.sidebar.clone();
                sidebar.update(cx, |sidebar, cx| sidebar.rest(window, cx));
            }
            // These pass it on to the text.
            Some(near) if near != parts.centre && !tabs.passes_on(&near) => near.focus(window, cx),
            _ => {
                let tabs = parts.tabs.clone();
                tabs.update(cx, |tabs, cx| tabs.rest(window, cx));
            }
        }
    }

    // ------------------------------------------------------------ the sidebar

    /// After the width of the window or the layout has changed.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Inside::Work(parts) = &mut self.inside else {
            return;
        };
        match parts.shown(window, cx) {
            // Called once is not called for the next time that there is no room.
            Shown::Beside(_) => parts.called = false,
            Shown::Over(_) => {}
            Shown::Hidden => {
                let edge = parts.edge.is_focused(window);
                if edge || parts.sidebar.read(cx).has_focus(window, cx) {
                    parts
                        .tabs
                        .update(cx, |tabs, cx| tabs.take_focus(window, cx));
                }
            }
        }
        cx.notify();
    }

    /// Goes to the sidebar, or hides it if the focus is there.
    fn turn_sidebar(&mut self, _: &commands::Sidebar, window: &mut Window, cx: &mut Context<Self>) {
        let Inside::Work(parts) = &self.inside else {
            return;
        };
        let seen = parts.shown(window, cx) != Shown::Hidden;
        match seen && parts.sidebar.read(cx).has_focus(window, cx) {
            true => self.show_sidebar(false, window, cx),
            false => {
                self.show_sidebar(true, window, cx);
                if let Inside::Work(parts) = &self.inside {
                    parts
                        .sidebar
                        .update(cx, |sidebar, cx| sidebar.take_focus(window, cx));
                }
            }
        }
    }

    fn show_sidebar(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Inside::Work(parts) = &mut self.inside else {
            return;
        };
        let over = matches!(parts.shown(window, cx), Shown::Over(_));
        parts.called = shown;
        // Who sends away what lies over the left side still wants it beside the tabs when there is room.
        if shown || !over {
            parts.desk.update(cx, |desk, cx| {
                desk.change_layout(|layout| layout.sidebar.shown = shown, cx);
            });
        }
        // The event about it comes only if the layout has changed.
        self.follow(window, cx);
    }

    /// The mouse holds the edge of the sidebar here, counted from the left end of the window.
    fn edge_to(&mut self, x: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Inside::Work(parts) = &self.inside else {
            return;
        };
        let layout = parts.layout(cx);
        let now = layout.sidebar;
        let fit = Fit::now(window, layout);
        let Some(panel) = fit.sidebar_at(x, now, fit::is_split(layout)) else {
            return self.show_sidebar(false, window, cx);
        };
        if parts.shown(window, cx) == Shown::Hidden {
            self.show_sidebar(true, window, cx);
        }
        if let Inside::Work(parts) = &self.inside {
            parts.desk.update(cx, |desk, cx| {
                desk.change_layout(|layout| layout.sidebar.width = panel.width, cx);
            });
        }
    }

    fn step_edge(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Inside::Work(parts) = &self.inside else {
            return;
        };
        let (Shown::Beside(width) | Shown::Over(width)) = parts.shown(window, cx) else {
            return;
        };
        if let Some(by) = edge::step(event) {
            self.edge_to(width + by, window, cx);
            cx.stop_propagation();
        }
    }

    // ------------------------------------------------------------ quitting

    /// Whether the window may go now. If not, everything is being saved, and then it goes by itself or the human is asked.
    /// What ends the app from outside, such as a signal, asks nobody.
    fn may_go(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Inside::Work(parts) = &mut self.inside else {
            return true;
        };
        if parts.leaving.is_none() {
            parts.leaving = Leaving::of(&parts.desk, &parts.storage, &parts.tabs, window, cx);
        }
        let may_go = parts.leaving.is_none();
        // About a form there is nothing to wait for.
        self.follow_leaving(window, cx);
        may_go
    }

    /// The app ends with its window.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_go(window, cx) {
            window.remove_window();
        }
    }

    fn stay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Inside::Work(parts) = &mut self.inside else {
            return;
        };
        if let Some(leaving) = parts.leaving.take() {
            leaving.give_back(window, cx);
        }
        cx.notify();
    }

    /// What was typed into the forms of sources may be lost.
    fn let_forms_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Inside::Work(parts) = &mut self.inside
            && let Some(leaving) = &mut parts.leaving
        {
            leaving.let_forms_go(window, cx);
        }
        self.follow_leaving(window, cx);
    }

    fn follow_leaving(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Inside::Work(parts) = &mut self.inside else {
            return;
        };
        let Some(leaving) = &mut parts.leaving else {
            return;
        };
        match leaving.next(cx) {
            Next::Wait => {}
            Next::Save => leaving.save(window, cx),
            Next::WaitForKeychain => leaving.wait_for_keychain(cx),
            Next::Ask => leaving.ask(window, cx),
            Next::Go => window.remove_window(),
        }
        cx.notify();
    }

    // ------------------------------------------------------------ the place of the window

    fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let until = cx.spawn_in(window, async move |shell, cx| {
            cx.background_executor().timer(IS_THERE_AFTER).await;
            // Otherwise the window is gone, and has kept it.
            let _ = shell.update(cx, |shell, cx| {
                if let Some(moves) = shell.moves.take() {
                    shell.keep(moves.to, cx);
                }
            });
        });
        self.moves = Some(Moves {
            to: place::now(window, &self.place, cx),
            _until: until,
        });
    }

    fn keep(&mut self, place: WindowPlace, cx: &mut App) {
        // A window that opened elsewhere because its display is gone goes back there when the display does, unless
        // somebody has moved it.
        if place == self.place {
            return;
        }
        self.place = place.clone();
        if let Inside::Work(parts) = &self.inside {
            parts.desk.update(cx, |desk, cx| {
                desk.change_layout(|layout| layout.window = Some(place), cx);
            });
        }
    }

    // ------------------------------------------------------------ drawing

    /// Everything between the title and the status bar.
    fn work(&self, parts: &Parts, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let side = parts.shown(window, cx);
        // The edge comes between them for the keyboard, and is drawn over both.
        let wide = |width| {
            let sidebar = div().flex_none().h_full().w(px(width));
            sidebar.tab_group().tab_index(1)
        };
        let (beside, over) = match side {
            Shown::Beside(width) => (Some(wide(width).child(parts.sidebar.clone())), None),
            Shown::Over(width) => {
                let over = wide(width)
                    .absolute()
                    .left_0()
                    .top_0()
                    .occlude()
                    .shadow(theme::over())
                    .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            shell.show_sidebar(false, window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(parts.sidebar.clone());
                // Or its shadow falls on the line above, too.
                let inside = div().absolute().inset_0().overflow_hidden();
                (None, Some(inside.child(over)))
            }
            Shown::Hidden => (None, None),
        };
        h_flex()
            .id("work")
            .tab_group()
            .relative()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .on_drag_move(
                cx.listener(|shell, event: &DragMoveEvent<SidebarEdge>, window, cx| {
                    let x = event.event.position.x - event.bounds.left();
                    shell.edge_to(f32::from(x), window, cx);
                }),
            )
            .children(beside)
            .child(
                div()
                    .track_focus(&parts.centre)
                    .tab_group()
                    .tab_index(3)
                    .tab_stop(false)
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .child(parts.tabs.clone()),
            )
            .children(over)
            .child(sidebar_edge(parts, side, palette, window, cx))
            .into_any_element()
    }
}

/// The right edge of the sidebar. While that is hidden, the edge is at the left end of the window, where the mouse can
/// take it back.
fn sidebar_edge(
    parts: &Parts,
    side: Shown,
    palette: &tokens::Palette,
    window: &Window,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let layout = parts.layout(cx);
    let (width, line, focus) = match side {
        Shown::Beside(width) | Shown::Over(width) => (width, Some(palette.line), Some(&parts.edge)),
        Shown::Hidden => (0., None, None),
    };
    let most = Fit::now(window, layout).sidebar_at(f32::INFINITY, layout.sidebar, false);
    let says = edge::Says {
        name: text::SIDEBAR_EDGE,
        now: width,
        least: 0.,
        most: most.map_or(width, fit::wide),
    };
    let click = cx.listener(|shell, _, window, cx| {
        shell.turn_sidebar(&commands::Sidebar, window, cx);
    });
    let hidden = side == Shown::Hidden;
    let more = |edge: ResizeHandle<_, _>| {
        edge.when(hidden, |edge| {
            edge.on_click(click).tooltip(|window, cx| {
                Tooltip::new(text::SHOW_SIDEBAR)
                    .action(&commands::Sidebar, None)
                    .build(window, cx)
            })
        })
    };
    edge::edge(SidebarEdge, &says, line, focus, window, palette, more)
        .left(px((width - 1.).max(0.)))
        .on_key_down(cx.listener(Shell::step_edge))
}

impl Focusable for Shell {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.inside {
            Inside::Waiting { .. } => self.focus.clone(),
            Inside::Refused { quit, .. } => quit.clone(),
            Inside::Work(parts) => parts.tabs.focus_handle(cx),
        }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        v_flex()
            .id("shell")
            .test_support()
            .size_full()
            .bg(palette.canvas)
            .text_color(palette.text)
            .text_size(tokens::size::UI)
            .line_height(relative(tokens::line::UI))
            .child(
                TitleBar::new()
                    // Its own button asks nobody.
                    .on_close_window(cx.listener(|shell, _, window, cx| shell.close(window, cx)))
                    .h(TITLE_BAR)
                    .bg(palette.chrome)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(text::TITLE))
                    .children(match &self.inside {
                        Inside::Work(parts) => Some(div().pr(px(8.)).child(parts.agents.clone())),
                        Inside::Waiting { .. } | Inside::Refused { .. } => None,
                    }),
            )
            .map(|shell| match &self.inside {
                Inside::Waiting { slow, .. } => {
                    shell.child(opening::waiting(*slow, &self.focus, palette))
                }
                Inside::Refused { why, quit } => {
                    shell.child(opening::refused(why, &self.focus, quit, palette, cx))
                }
                Inside::Work(parts) => {
                    let leaving = parts.leaving.as_ref().filter(|leaving| leaving.asks());
                    let this = cx.weak_entity();
                    let leaving = leaving.and_then(|leaving| leaving.draw(&this, palette, cx));
                    let shell = match leaving.is_some() {
                        // No key does anything to what lies below.
                        true => shell,
                        false => Tabs::handle_commands(&parts.tabs, shell)
                            .on_action(cx.listener(Self::turn_sidebar)),
                    };
                    shell.child(
                        v_flex()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(parts.storage.clone())
                            .child(self.work(parts, window, cx))
                            .child(parts.status.clone())
                            .children(leaving),
                    )
                }
            })
    }
}
