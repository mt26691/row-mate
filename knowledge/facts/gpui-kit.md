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
- Undo is one linear stack. There is no way to undo an older edit on its own. (source)
- Decorations exist for text, ranges, whole lines, gutter and overview ruler. No public API was found for interface elements between lines. (source)
- Stated limit: about 50,000 lines. (source)

## Table

`DataTable` virtualises rows and columns, pins and moves columns, and sets table roles and row counts for screen readers. Its speed at 1,000,000 × 50 is not measured. (source)

## Running on Linux without a screen

- The kit's examples build in about 5 minutes on 4 cores the first time and need `libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, `libxkbcommon-x11-dev`, `libwayland-dev` and `mesa-vulkan-drivers`. Look at cargo's own exit code. (tested)
- With `Xvfb`, `openbox` and the software renderer (llvmpipe) a window opens, takes keys and mouse from `xdotool`, and can be photographed with `import`. Good for behaviour and looks, useless for measuring frame times. (tested)

## Input methods and accessibility

- **Linux, X11:** with Unikey through IBus, letters after ế, ệ, ấ, ờ and similar were lost: `Tiếng Việt có dấu` became `TiếViệcó dấ`, at any typing speed. The cause is `zed-xim-ctext` 0.3.0, function `compound_text_to_utf8`: text after the end mark of a UTF-8 section is dropped. Adding that text in the branch `(0x25, 0x40)` made the sentence exact. macOS and Wayland do not use this code. (tested)
- To test on Linux, patch it without copying it into this repository: keep the corrected copy in `/opt/tandem-dev/xim-ctext` and build with `--config 'patch.crates-io.zed-xim-ctext.path="/opt/tandem-dev/xim-ctext"'`. Shipping the fix needs the user's decision, see question 8 in `../README.md`.
- The kit's tests call the input handler directly and do not run a system input method, as its own test guide says. (source)
- On macOS, tools such as OpenKey, EVKey and Unikey are believed to send backspaces and characters instead of composing. `is_composing()` would then stay false and only the 1.5 second rule protects the human. Test both kinds. (unverified)
- GPUI builds an AccessKit tree, used by VoiceOver, Narrator and Orca. Not tried here. (source)
