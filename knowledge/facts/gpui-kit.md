# GPUI Kit facts

Checked on 2027-01-01 against `gpui-kit` 1.2.0 and `gpui` 0.3.0. **tested** means on Linux, with X11. Nothing here has been run on macOS yet.

**Versions.** GPUI Kit 1.0.0 came out on 2026-12-14 and 1.2.0 two weeks later. It pins `gpui = "=0.3.0"` and `ropey = "=2.0.0-beta.1"`. Pin exact versions and upgrade only at a phase gate. (source)

**Skill.** The repository ships coding-agent skills in `skills/gpui-kit` and `skills/gpui-kit-design-guides`. Read them before writing UI code. (source)

**Licences.** Apache-2.0. The dependency tree holds permissive licences and some MPL-2.0, which is file-level copyleft and must be on the allow list. (source, `cargo metadata`)

## Editor

- The editor owns its text. Typing changes its rope first, then it emits `InputEditsEvent` with the edits and the text after each one. (source)
- Events are queued and delivered when the outermost `update` ends, before any other update starts. Nothing can slip between a keystroke and its event. (source)
- While an input method is composing, **no edit event is emitted**. When it ends, one arrives that replaces the **whole document**, whatever changed. A cancelled composition sends none. Until then the editor's text differs from ours. (source)
- `replace_ranges` applies several edits as one undo step, but it **ends a composition in progress**. Check `is_composing()` first. (source)
- It ignores an empty batch or one with overlapping ranges, and then sends no event. Validate before calling. (source)
- It also puts the cursor behind what it has replaced, **drops the selection** and scrolls there. Set the selection again, or the next Run sends another statement. (tested)
- `state.text()` holds the letters that are being composed, and every one of them notifies, also when a composition is cancelled. So an observer, `cx.observe_in(&state, …)`, sees everything that the events leave out. (tested)
- **An app cannot reset the input method.** `unmark_text` ends the composition in the editor only, and the input method would send its letters once more. A key such as `⌘↩` may come while letters are still composed: take `text()` as it is and leave the composition alone. (source; tested with Unikey through IBus, where nothing was lost or doubled)
- The defaults of `EditorState::new` are soft wrap, folding, closing brackets and quotes, and a find bar of its own on `⌘F`. (source)
- Its line height is 1.5 and its font that of the theme, unless the style on `Editor` says otherwise. The padding around the text cannot be set: 10 px stay free at the right, also behind the line of the cursor. (source, seen)
- `FontFeatures::disable_ligatures` turns off `calt` only. (source)
- Undo is one linear stack. There is no way to undo an older edit on its own. (source)
- Decorations exist for text, ranges, whole lines, gutter and overview ruler. (source)
- **A box between two lines works.** `set_spacer_provider` reserves empty rows below a line (`Spacer::below(line, rows)`). An element of ours, a sibling after the editor inside a `relative` container, reads `row_bounds(line)` in its own `prepaint` and draws the box there. The editor sets its layout in `prepaint` too, so both move in the same frame. Scrolling, typing above it and clicking its buttons were tried. The provider counts in line numbers, so call `refresh_spacers` when lines above change. (tested)
- Stated limit: about 50,000 lines. (source)
- **Its keys hide ours.** The deeper context wins, and a text field binds `ctrl-.`, `cmd-.`, `ctrl-k` and many more in `Input`. `app/src/commands` therefore binds a command of the window a second time in `Root > Input`. `Root` is around everything in a window, dialogs too. (tested)
- Without the kit's feature `tree-sitter`, as we build it, the colours for errors and warnings in the text are compiled out and **transparent**, so a marked error cannot be seen. (source, `highlighter/wasm_stub.rs`)
- The Markdown and HTML view writes text it cannot show into the log as a warning. Our log leaves `gpui_base::text` out. (source)

- **`set_selected_range` scrolls to the side only if the line was on the screen before.** A cursor far below comes into view with its line but not with its column, and of a word at the right edge 10 px are shown. Look at `range_to_bounds` in the prepaint of a later sibling and call `set_scroll_offset` after the frame, as `app/src/editor/mark.rs` does. (source, tested)
- `range_to_bounds` is `None` for a line that is not laid out, and right for one that is scrolled to the side. It is then outside the text, so what is drawn there needs a mask, or it goes over the line numbers. (source, tested)

- **Our own colours need no `tree-sitter`.** `EditorState::set_highlighter_factory` takes an `InputHighlighter`. The kit's `Editor` offers its own factory in every frame and installs it only if there is none. (source, seen)
- Every change of the text, also undo, `replace_ranges` and each letter of a composition, calls `update` or `update_batch` before the frame. The first call comes with the first frame, as an empty edit at 0, so a highlighter that knows no text has to read all of it. `set_value` throws the highlighter away, and the next frame asks the factory again. (source, tested)
- `styles` is asked in every frame for the lines on the screen and has to cover the whole range. Lines of more than 10,000 bytes are never asked for. (source)
- Without `syntax_contexts`, closing brackets and quotes work as they do without colours. (source)

**What a key press costs** the kit's editor in 50,000 lines, 2.6 MB, without colours and wrapping: 0.4 ms, 95 of 100 under 0.6 ms. In 100 lines it is 0.3 ms. The frame after it is built in 1.5 ms. (tested, release build, 4 cores, without a GPU)

## Table

`DataTable` virtualises rows and columns, pins and moves columns, and sets table roles and row counts for screen readers. (source)

The time to build a frame does not depend on the number of rows. 50 columns, window 1440 × 900, release build, 4 cores, near the last row, median / 95th percentile (tested, without a GPU):

| Rows | Still | Scrolling down | Scrolling sideways |
| --- | --- | --- | --- |
| 10,000 | 3.8 / 4.2 ms | 4.5 / 4.9 ms | 5.8 / 7.0 ms |
| 1,000,000 | 4.1 / 4.6 ms | 4.9 / 5.3 ms | 5.8 / 6.9 ms |

That leaves about 10 ms of a 60 fps frame for our cells and for drawing. What the GPU adds is not measured.

With our cells and the whole window, 100,000 rows of 50 columns take 4 to 7 / 5 to 13 ms in either direction, and 1.1 to 1.3 / 1.3 to 2.0 ms when nothing moves, because the grid is `cached`. (tested with `crates/app/examples/measure.rs`, while others used the same 4 cores)

The scroll position is an `f32`. Beyond 16,777,216 pixels, which is row 645,000 at 26 pixels a row, it moves in steps of 2 pixels, so slow trackpad movement can be swallowed there. Row positions themselves are computed in `f64`. (source)

What is lost there can be collected: a `canvas` before the table with its own listener for `ScrollEvent` in the capture phase gets the event first, adds up what is less than a step and moves the `ScrollHandle` itself. Half a pixel is lost from row 150,000 at 28 pixels a row. `app/src/grid/scroll.rs` does it. (tested: 40 movements of 0.3 px at row 1,000,000 move 12 px)

- **After a key, the kit puts the row of the active cell into the middle** (`ScrollStrategy::Center`), so each step down moves the whole page. Ask again with `ScrollStrategy::Nearest` on `TableEvent::SelectCell`; the last request before the frame wins. (source, tested)
- **Escape takes the active cell away, and then no arrow key does anything.** `ClearSelection` comes, and only a new `set_selected_cell` helps. (source, tested)
- `render_th` leaves 8 px free on the right for the arrow of a sorted column, also if nothing can be sorted. (source, seen)
- `row_label` joins the labels of all cells unless you answer it yourself. With 1,600 columns or long texts that is done for every row that can be seen. (source)
- The right mouse button marks the row that its menu is for, also if the menu is empty and does not open. (source)
- **A `TableEvent` comes after the kit has asked for the new frame.** Whoever keeps the active cell or the widths for drawing and changes them in the handler has to call `notify` itself, or the border stays on the cell before. (source, seen in a picture)
- **Tests do not see a missing `notify`.** `render_frame` calls `refresh`, which draws views in `cached` too. Only the app on a display shows that something stands still. (source)

## Text that is not drawn

**On Linux a line can lose its first number, and nothing says so.** `100 درهم`, `2027-01-01 א` and `7א` are drawn as `درهم` and `א`, and the line is as narrow as if nothing were missing. It happens when the first letter of the line is Hebrew or Arabic, or a sign of those scripts such as `﷼` or `؟`, and a number stands in front of it: digits of any kind, with what belongs to them such as `#`, `€`, `,` and `-` between digits. Only what stands before the first change of direction is lost, so `200 100 א` loses 200. `-5 א`, `+84 912 א` and every line whose first letter is Latin are whole. (tested, seen)

- **Cause:** `cosmic-text` 0.19.0, `src/shape.rs`, `layout_spans`. Without a place to start from it takes word 0 of span 0. For a span that runs against the direction of its line, the words up to the start are the ones to draw, so that is none of them. GPUI asks for `Wrap::None` in `cosmic_text_system.rs`, which takes this path; with `Wrap::Word` all is there. (source, tested with the library alone)
- **It is in the whole app,** because GPUI lays out every text with the same function. Seen in the editor, where `100, -- א` at the start of a line stands there as `, -- א`, in the message of an error, and in the name of a source in the sidebar, in its tab and beside Run. The fields of a form and the words on buttons go through it too. (source) **Only the grid is repaired.** macOS uses Core Text and not this library. (source, not run)
- **Repair in the library:** let `start` in `layout_spans` begin behind the last word of span 0 if that span runs against the line. Three lines, and all the texts above are whole, with the right width. (tested with the library alone, without its own tests) 0.19.0 is the newest release, so that needs a copy of the library in `[patch.crates-io]` and an ADR.
- **What the grid does:** an invisible U+200F in front. The line goes from right to left already, so nothing else moves. Then `grid/draw.rs` compares the glyphs of each line with its characters, whatever the cause of a hole may be, and draws "cannot be drawn" in place of the value if one is missing. The comparison takes 0.16 µs for a line of 18 characters, so below 0.1 ms of a frame. With and without all of this, six runs each of `examples/measure.rs` in turn, middle of the medians: scrolling down 5.5 and 5.7 ms with 50 columns, 5.7 and 5.6 ms with 20; sideways 6.5 and 5.2 ms with 50, 5.2 and 5.4 ms with 20. Equal runs differ by up to 3 ms, so less than about 1 ms would not show. (tested on 4 shared cores)
- A glyph whose font cannot be found is left out as well, with a warning in the log. (source) A character without a font is a box and not a hole. (source)
- **`ShapedLine::paint` ends at the first glyph that it cannot paint** and leaves out all behind it. The error says nothing of that. (source, tested)
- **Three more things in GPUI are wrong where text goes from right to left:** `index_for_x` and `x_for_index` answer for another letter, and `paint_background` paints nothing. `grid/draw.rs` reads the places of the glyphs itself. (tested, seen)
- Several characters can be one glyph, which has the index of the first: accents, `لا`, syllables of Hindi, flags. So fewer glyphs than characters is no fault by itself. (tested)
- **The text system of GPUI's tests has a glyph for every character**, so no test of a screen sees any of this. `TestAppContext::build_with_text_system` takes the real one, `gpui_renderer_wgpu::CosmicTextSystem`. (tested)

## Theme and window

- A colour that is not set, or that the kit cannot read, is replaced by one of its own **without a word**. The tests in `app/src/theme/kit.rs` go through every name it knows. The `base.*` colours can only be set from JSON. (tested)
- **The ground of a field cannot be set in a theme.** In dark `Theme::input_background` mixes 30 % of `input.border` into nothing, so an edge in our `line-strong` has 2.7:1 on it at most. `Input` takes a `.bg(…)`, and `parts::field` gives it ours. `Theme::transparent` would change the mix too, but buttons without an edge take their ground from it. (source, seen)
- **A button tells its content nothing but the colour of its text.** `parts::button` makes the words of a blue one bold by that colour, `button_primary_foreground`, also in the shade for a button that is off. A test holds both. (source, tested)
- `popover_style` of menus has no border: the edge is a shadow of 1 px outside of the menu, in 10 % of the text colour. `parts/menu.rs` lays a line over it. (source, seen)
- `muted.foreground` colours what stands in an empty field and what cannot be chosen in a menu. (source, seen)
- GPUI asks for a tooltip after the mouse has stood still, and takes no for an answer only as an empty view. What was cut in a row is known by then: `StyledText::layout().text()` has the dots in it. (tested)
- `Theme::light_theme` and `dark_theme` are ours, so `Theme::change`, the system and the driver's `appearance` all switch between our two. (tested)
- `font.size` is the unit of all controls, not our text size. At 16, buttons are 24 and 32 px high. Controls set their own text size: 14 px in inputs and small buttons, 16 px in list items. The design has 12 and 13, so a control needs its own text size. (tested)
- Only the default and the primary button have an edge. (tested)
- **A view under `cached` is drawn again only when it notifies itself.** A state that it shows is not enough, so observe that and call `cx.notify()`. The kit's editor then costs nothing while something beside it changes. (source, tested)
- `TitleBar` has a gradient and 34 px unless `.bg` and `.h` say otherwise. On Linux it draws buttons for the window only if the desktop lets the app do that; on X11 without a compositor it does not. (source, second half tested)
- On Linux, light or dark comes from the desktop portal over D-Bus, just after the window opens. Without a portal it is light. (tested with a stand-in for the portal, at the start and on a change)
- **Without a display, GPUI opens a window nobody can see and runs forever.** `app::open` looks at `cx.displays()` first. A display that does not answer ends the program with a readable panic. (tested)
- **Where a window is means something else on each system.** On macOS `bounds()` counts from the corner of the window's own display, and opening needs `display_id` beside it. On X11 all monitors are one display, the position counts from its corner, and `PlatformDisplay::uuid` is always zero. A Wayland window never learns its position. On macOS and Wayland `uuid` is the name of a display that stays over restarts, and it is an error if Wayland gives the display no name. `WindowBounds::Maximized` and `Fullscreen` hold the size to go back to. (source: `window.rs` and `display.rs` of `gpui_platform_macos` and `gpui_platform_linux` 0.3.0; not tried)
- **Opening a window where it was, on X11.** (tested with real windows on Xvfb, openbox 3.6.1 and no window manager; `shell/place.rs`)
  - It opens 2 px further right than asked, so we ask for 2 px less.
  - GPUI gives the window no position hint. A window manager that places windows itself, as openbox does, then puts it in the middle. The size comes back.
  - `WindowBounds::Maximized` and `Fullscreen` are asked for before the window is there, and a window manager ignores that. Open it `Windowed` and call `zoom` or `toggle_fullscreen` afterwards.
  - `window_bounds()` is never `Fullscreen`. Ask `is_fullscreen()`.
- `Window` can be resized and not moved by us. (source)
- When the app quits, views are released before the observer of the end runs. What a view still has to say, it says in `on_release`. (tested)
- **`App::reveal_path`** on Linux asks the desktop portal over D-Bus and, without one, starts `xdg-open` with the folder, not with the file. Nobody hears if that fails. (source, second half tested) The platform for tests panics there.
- `cx.quit()` is forgotten if it is called before the event loop runs. Call it from a spawned task. (tested on Linux) On the platform for tests it does nothing at all, so a test that the program ends has to look for the window: close it with `remove_window`. (source, tested)
- **The × of the kit's `TitleBar` does not ask `on_window_should_close`.** It removes the window itself, unless the title bar has an `on_close_window`. Whoever asks before closing needs both. (source, not clicked: on X11 without a compositor the × is not drawn)
- **Bringing a window forward is `Window::activate_window`.** `App::activate` does nothing on Linux, and on macOS it brings forward the program, so call both. (source)
  - **X11:** it sends `_NET_ACTIVE_WINDOW` as an application and without a time, and the window manager decides. With openbox 3.6.1 a covered and a minimised window come to the front with the keyboard. One on another workspace stays there and gets `_NET_WM_STATE_DEMANDS_ATTENTION`. (tested) Other window managers were not tried.
  - If the window is active already, no `FocusOut` comes, which would delete what an input method is composing. (tested with `xev`, openbox)
  - **Wayland:** it asks the compositor for a token with the last key or click in our window, and activates with that. Without a recent one, KWin and Mutter only mark the window, says its comment. The token that the desktop gives to a second start, in `XDG_ACTIVATION_TOKEN`, would be a good one, but GPUI takes it only for the first window of that process itself. (source, not run)
  - **macOS:** `activateIgnoringOtherApps(true)`, which Apple calls deprecated, and `makeKeyAndOrderFront`. GPUI never calls `deminiaturize`. (source) Whether a window comes back from the Dock that way, and whether a newer macOS lets a program in the background come forward, has to be seen on a Mac. (unverified)
- On macOS an app stays open without windows unless it asks for `QuitMode::LastWindowClosed`, and nothing after `run` is reached. (source)
- **On macOS nothing can hold up the end that comes from the system.** GPUI has `applicationWillTerminate:` and no `applicationShouldTerminate:`, so Quit in the menu of the Dock, logging out and shutting down end the app without asking. `⌘Q` and Quit in our own menu are actions and reach us. (source of 0.1.25, not tried on a Mac)
- An action from the menu goes to the active window, and without one only to the listeners of `App::on_action`. What the menu can do must work there. (source, tested)
- An open menu is drawn above everything else in the window, so a question that comes later lies below it. `FocusHandle::dispatch_action` with the kit's `Cancel` closes the menu that has the focus and gives the focus back at once. (tested)
- **`App::shutdown`** calls the observers of `on_app_quit`, then closes the windows, then waits 200 ms for the futures that the observers returned. Work that blocks belongs into that future: inside the observer it would hold the window on the screen. It is not cut off, because the limit only counts between two polls. (source; the window was gone after 31 ms and the process after 2 s)
- On Linux, dragging a link over the window writes its whole address into `log`, at error level, from `gpui_platform_linux::linux::x11::client` and `…::wayland::client`. An address can hold a password. (source)

## Fields, buttons and menus

- **The table says which cells can be seen, with two traps.** `TableDelegate::visible_rows_changed` is called while the window is drawn, so whatever asks for the next frame there needs `cx.defer`. `visible_range().cols` leaves out the fixed columns and has one more at the end than can be seen; the offset and the width of `horizontal_scroll_handle` are exact. (source and tested)
- `resize_handle` can be grabbed on 9 px, whatever is drawn. `.inside(HandleEdge::Leading)` puts all of them on one side of the line, for example so that they do not cover a scrollbar on the other. (source, tested)
- What is drawn `deferred`, such as a menu, is not cut by `overflow_hidden` of what it stands in. A shadow is, if it is not deferred. (tested)
- **A mouse press on a kit `Button` does not focus it,** so the focus stays in the last field and that field never hears that it was left. Look at what a button needs when it is pressed. (source and tested)
- Text that appears when a field is left can move a button away between press and release, and the click is lost. A field keeps the release for itself, so a container needs `capture_any_mouse_up`. (tested)
- `InputState::set_value` empties the undo history and sends no `Change`. Text that is still being composed sends none either, and losing the focus commits it. (tested)
- `Blur` is also sent when another application comes to the front and when the field is no longer drawn. Only if its focus handle is not focused any more, the human has left it. (tested)
- Every way of pasting into a field goes through `Input::on_paste`, before the text is in the field. A masked field can be neither copied nor cut from. A pasted line break becomes a space. (source and tested)
- `Radio::on_change` is not called for the one that is already chosen. (source and tested)
- A menu gives the focus back to what had it before, which after a click is the last field and not the button. With a checked item the arrow keys start there, otherwise the first `down` takes the first item. (tested)
- **A menu with an item `.checked(true)` opens with that item highlighted,** as if somebody had gone there, and it moves every other item to the right. Where more than one thing in a menu can be on, draw the sign in front of the words yourself, as `sidebar/agents.rs` does. (source and seen)
- A click on a button in a row reaches the `on_click` of the row as well, unless the button calls `cx.stop_propagation()`. (tested)
- `base::Button` and `base::Tab` have a line height of 1, which cuts the marks of `ỵ` and `Ấ`. Set `.line_height(relative(1.5))`. (tested)
- **`shift-f10` is bound by the kit without a context,** as `ShowContextMenu` from `component::menu`. Such a binding counts as the deepest one, so none of ours in `Root` comes before it. Use that action for a menu of our own. A text field takes it for its menu, unless something around it has `capture_action`. (source and tested)
- `PopupMenu::build` opens a menu from anywhere, if its owner draws it in `deferred(anchored())`, focuses it and drops it on `DismissEvent`. It runs what was chosen first and then gives the focus back to `action_context`, unless that has moved it. `app/src/parts/menu.rs` does this. (source and tested)
- A `base::Tab` outside of `base::Tabs` keeps the focus handle that it gets. A left press does not focus it, but a right or a middle one does, unless its `on_mouse_down` calls `window.prevent_default()`. (source and tested)
- **A filter that only hears `Change` stands still while Unikey composes,** and that is the whole last word. Use `cx.observe` on the field and compare its value. (tested with Unikey, Telex)
- A drag that ends outside of every `on_drop` tells nobody. Ask `cx.has_active_drag()` from time to time. `on_drag_move` is called wherever the mouse is. What is drawn at the mouse does not get the font of the window and needs its own `.font_family`. (source and tested)
- **`capture_action` hears an action from the outside to the inside,** so a view around a field takes `Escape` before the field does, also one that is meant for a field deeper in it. Ask which field has the focus. (source and tested)
- `aria_active_descendant` counts only if an element around the list has the focus. A field that keeps the focus while a list below it is chosen from says the chosen line in a live region instead. (source)
- The driver drags with `drag <from> to <target>`. Without `to` two selectors in a row are read as one. (tested)
- A row of a `uniform_list` is as wide as its content, unless it has `.w_full()`. (seen)
- **A tooltip comes over a menu of ours that opens with the right button,** if the button was pressed before the tooltip had come: GPUI takes back only one that can be seen. Give the element no tooltip while the menu is open, as `schema/draw.rs` and `tabs/bar.rs` do. (source, seen and tested)
- **Something that gives way "first" still takes the rest along.** With `flex_shrink(1000.)` on one of two texts, the other loses a thousandth of what is missing, which is less than a pixel and enough for dots in a name that nearly fits. `1e8` leaves it whole. (seen in a picture at 200 px, gone after the change)
- **`cx.notify()` in an `on_focus_in` or `on_blur` listener is lost,** because these run while the window is being drawn, and nothing asks for the next frame. `cx.defer` and change the view there. (source, seen in the app; tests draw again at every look and do not show it)
- An element with `.track_focus(&handle)` takes its place in the order of Tab from the handle: `cx.focus_handle().tab_stop(true)`. (source and tested)
- **`cx.on_focus_lost` is called when what had the focus is no longer drawn,** at the end of that frame. `window.focused()` still gives the lost handle then, and `window.focus_lost_restore_target` the nearest element around it that is still there. It is also called when somebody has moved the focus on purpose to something that is drawn only a moment later. To tell the two apart, compare `window.focused()` with `FocusOutEvent::blurred` of `cx.on_focus_out`, in `cx.defer_in`, when all other listeners are done. `on_focus_out` says nothing while the window is in the background, so look again in `observe_window_activation`. A listener that gives the focus to something that is not drawn either, and does so in `cx.defer`, comes again with each frame and burns a core: three tests of the question before quitting ran for ever. (source and tested)
- **The focus stays in a view that is no longer drawn,** and the keys are lost. So whoever changes what is on top has to move it, also when another way than a click did it. (tested)
- `Svg::with_transformation` can turn by time, and then the view is not drawn again for each step. With reduced motion GPUI leaves such a turn out. (source, the first half seen)
- `StyledText::with_font_family_overrides` changes only whole runs and does nothing otherwise, **without a word**. Give the same range to `with_highlights` too, even with an empty style. (tested)
- **A question over a part of the window:** `FocusTrapElement::focus_trap(id, &handle)` of `gpui_kit::base` keeps Tab inside an element. There is no `aria_modal`, and what lies under the question stays in the order of Tab and can take the focus: send it back with `cx.on_focus_in`. The colour of the veil is `cx.theme().overlay`. (source and tested)
- **An element with a focus handle of its own takes the focus on the press, before its parents hear of it.** `window.prevent_default()` in an `on_mouse_down` stops that only on the same element or deeper. (source and tested)
- `Escape` in a field first ends a composition, and the next one goes on to what is around the field. So one handler around a form is enough. (source and tested)
- **The kit's `Button` that becomes disabled while it has the focus keeps it.** Enter and Space do nothing then, and Tab goes on from there in both directions, because it keeps its focus binding until the focus has left. So a button that comes back needs nothing but `.disabled(true)`. (gpui-base 1.2.0, `button.rs`, "Keep the current focus", and tested)
- `FocusHandle::is_rendered(window)` says whether what has the handle was in the last frame. Ask it before the focus goes back to where it was. (source and tested)
- The `Blur` of a field comes only with the next frame. Something that is changed in the same moment, such as a question that opens, comes first. (tested)
- The ring around the focus is drawn only if the last input was a key. After a click it is not there, and nothing is wrong. (source, seen)
- `role` and `aria_label` need an `id` on the element, or it is not in the tree for screen readers. The value of a masked field is never in there. (source and tested)
- An action can carry data: `#[derive(Clone, Debug, PartialEq, Action)] #[action(namespace = …, no_json)]`, sent with `window.dispatch_action`. So a button deep in a view needs no way back to whoever acts. (source and tested)
- An icon that is not among the kit's default ones has to be listed in `app/src/assets.rs`. Without that the place stays empty, and nothing says why. (tested)
- **A copy cannot be marked as secret for clipboard managers.** `ClipboardItem` takes text and a `metadata` text of our own. macOS writes that one as `zed-metadata` and not as `org.nspasteboard.ConcealedType`, and Linux offers fixed types of text, without `x-kde-passwordManagerHint`. So a manager keeps a copied token in its history. Marking it needs our own code for each system or a change in GPUI. `ClipboardItem` is `Debug` and shows its text, so never log one. (source, `gpui` 0.3.0, `gpui_platform_macos` `pasteboard.rs`)

## Testing the interface

- `#[gpui_kit::test]` with `TestAppContext` runs interface tests without a window. Elements are found by role, label or id. (source)
- The feature `driver` with `GPUI_KIT_DRIVER=stdin` or `socket:<path>` runs the real app from a script: `click label:Run`, `type …`, `key secondary-s`, `find role:status`, `screenshot /tmp/a.png`. Windows must be opened with `gpui_kit::open_window`. The guide is `website/docs/driver.md` in the kit's repository. (tested)
- Views and observers hear of a change when the outermost `update` ends. Two keys inside one `update_window` are therefore not what a person does: press each in an update of its own. (tested)
- The same holds for several keys in one line of the driver, `key escape secondary-w`: the second one may find what the first has changed by an event as it was before. Two lines are two moments. (tested, and real keys without a pause do work)
- **What the driver finds is not on the display yet.** It looks at what the app has drawn. On a busy machine the display had it more than 50 ms later in 5 of 25 tries, so two pictures in a row were the same and both old. Nothing in the app knows when the display has it, and `frame` gives up after 100 ms. `App::look` in the proof changes the theme and back and waits for both on the display. (tested: 25 of 25 right)
- **`xclip` ends before the text is in the clipboard.** What ends is the parent, and its child asks the display for the clipboard afterwards (seen with `strace`). Whoever pastes in between gets nothing: 11 of 400 on a busy machine, 50 of 200 pastes in Tandem with `xclip` at the lowest priority. Read the text back before you paste, as `App::paste` does. (tested: 0 of 200)
- Two parts of a window may have the same ids. `window.within("side-right").find("editor")` and the driver's `find id:editor within=side-right` choose. Without that, `find` in a test panics and names both. (tested)
- On Linux its `screenshot` fails with "not implemented for this platform". Photograph the virtual display instead: `import -window root`. (tested)
- Any program of the same user can control an app that has the driver, **including its approval buttons**. It works only in debug builds unless `driver-in-release` is on. Never turn that on. (source)
- Every program that contains the driver contains the text `GPUI_KIT_DRIVER`, also a release, where it refuses to start. `scripts/prove.sh` searches the release for it. (tested)
- It finds the kit's controls. An element of our own needs an id and `.test_support()`, which does nothing in a normal build. Its `windows` shows no title on Linux. (tested)
- **`focused()` of a snapshot says whether the focus is in the element or anywhere inside of it,** so a test of a frame passes too if a button in it has the focus. `has_focus` of our tests looks also whether something in the frame has it. (source: `contains_focused` in `test_support.rs`, and seen)
- A frame that can have the focus needs a role. Without one it is not in the tree of accessibility, and the tree says that nothing has the focus. (tested)
- `focused()` of a snapshot **panics** for a `base::Tab`, because the kit watches it before our focus handle is there. Test what the focus does instead. (tested)
- `value()` of a masked field is `None`, `disabled()` of a button that works is `None` and not `Some(false)`, and `simulate_keystrokes("enter")` writes a line break in a text and sends no key-up. (tested)
- `window.press` and `click` of the kit draw a frame before the app has carried out what the press caused. `Opened::press` and `click` in our tests wait for that. (source and tested)
- `debug_a11y_tree_json` has the role at the node, and label, level and place in the set under its `aria`. (tested)
- It enables `test-support`, which slows drawing. Do not measure speed with it. (source)

## Running on Linux without a screen

- `scripts/dev-env.sh ui` installs what is needed. The kit's examples then build in about 5 minutes on 4 cores the first time. Look at cargo's own exit code. (tested)
- With `Xvfb`, `openbox` and the software renderer (llvmpipe) a window opens, takes keys and mouse from `xdotool`, and can be photographed with `import`. Good for behaviour and looks, useless for measuring frame times. (tested)
- **`xdotool type` loses letters that the keyboard has no key for,** such as `ế`. It gives a key that letter for a moment and takes it away again, and GPUI reads the keyboard as it is when it comes to the event, which is then empty. With 15 ms between keys nearly all were lost, with 80 ms none on a quiet machine. Give the display those keys first with `xkbcomp`, then none is lost at any speed: `learn_letters` in `desktop/tests/proof/typing.rs`. It also needs a UTF-8 locale. (tested; source)
- `openbox` keeps a border of 1 px around windows without decoration, so they are 2 px too small, unless its theme says `<keepBorder>no</keepBorder>`. (tested)

## Input methods and accessibility

- **Linux, X11:** with Unikey through IBus, letters after ế, ệ, ấ, ờ and similar were lost: `Tiếng Việt có dấu` became `TiếViệcó dấ`, at any typing speed. The cause is `zed-xim-ctext` 0.3.0, function `compound_text_to_utf8`: text after the end mark of a UTF-8 section is dropped. Adding that text in the branch `(0x25, 0x40)` made the sentence exact. macOS and Wayland do not use this code. (tested)
- **Linux, X11:** IBus needs a UTF-8 locale, such as `LC_ALL=C.UTF-8`. Without one its own server loses the last letter of a word if that is not in Latin-1, `nợ` becomes `n`, before anything of ours sees it. (tested, by looking at what arrives; `proof/typing.rs` sets it)
- **Linux, X11:** who closes a quote or a bracket with Unikey gets it twice, `'Hằng'` becomes `'Hằng''`. IBus sends the last word and the sign as one text, and the kit types over the sign that it has added itself only if exactly one letter comes: `skip_over_target` in `state.rs` of `gpui-base` 1.2.0. `app/src/editor/typing.rs` takes the text in the place of the kit's handler and passes the sign on alone. (source, tested)
- **The last input handler of a frame counts**, so a later sibling of the kit's editor can take its place with `Window::handle_input` and pass on what it does not change. A test reaches the handler that is in place only with `Window::dispatch_keystroke` and a `key_char`. On macOS `insertText` ends in the same method, `replace_text_in_range`, with the same one text if the input method sends the word and the sign together. (source, tested on Linux)
- **Linux, X11:** a click while Unikey composes writes the syllable twice, `một` becomes `mộtmột`, also in a window with nothing but the kit's editor. GPUI resets the input method there, and IBus answers that by sending what it has. Seen with the corrected copy below. (tested)
- `scripts/dev-env.sh ui` keeps a corrected copy outside this repository, for our own tests. Build with `--config 'paths=["/opt/tandem-dev/xim-ctext"]'`, which goes with `--locked` and leaves `Cargo.lock` alone, unlike `patch`. `scripts/prove.sh` does it for a slice that types. Shipping the fix needs the user's decision, see question 8 in `../README.md`.
- **Linux, X11:** GPUI looks for the input method once, when the app starts. If IBus puts its server on the display later, every letter comes as it is typed until Tandem starts again. `ibus engine` answers up to 0.14 s before that server is there; the property `XIM_SERVERS` of the root window says when it is. (source, measured)
- **A letter typed where no field is can begin a composition.** Who opens a field at that letter and moves the focus there tears the syllable apart. An `EntityInputHandler` of our own takes the first letters, passes each call on to the `InputState` of the field, and gives up the keyboard when nothing is being composed any more. `app/src/schema/typing.rs` does it. (tested with Unikey, Telex and VNI, and the corrected copy below: `proof/s2.rs`)
- The kit's tests call the input handler directly and do not run a system input method, as its own test guide says. (source)
- On macOS, tools such as OpenKey, EVKey and Unikey are believed to send backspaces and characters instead of composing. `is_composing()` would then stay false and only the 1.5 second rule protects the human. Test both kinds. (unverified)
- GPUI builds an AccessKit tree, used by VoiceOver, Narrator and Orca. Not tried here. (source)
- **Only a `LiveRegion` is read out by itself.** `Role::Status` and `Role::Alert` announce nothing: GPUI cannot mark an element as live, and no adapter of AccessKit derives it from the role. Its id and text must stay the same as long as nothing new is to be said; a new id is read again. Tests do not find it, so put an element with a label around it. (source; not heard with a screen reader)
- `App::show_system_notification` and `on_system_notification_response` exist, with code for Linux and macOS. A notification has a tag that replaces an older one, a title, a body and buttons. On macOS it does nothing outside an app bundle. (source, `gpui` 0.3.0; never shown yet)
- `ropey` 2.0.0-beta.1, the text of the kit's editor: `try_slice` and `is_char_boundary` panic behind the end of the text, while `try_remove` and `try_insert` answer `OutOfBounds`. Compare with `len()` first, as `TextRange::fits` does. (tested, the second from the source)
