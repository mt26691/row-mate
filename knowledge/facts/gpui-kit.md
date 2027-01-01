# GPUI Kit facts

Checked on 2027-01-01 against `gpui-kit` 1.2.0 and `gpui` 0.3.0. Nothing here has been run on macOS yet.

**Versions.** GPUI Kit 1.0.0 came out on 2026-12-14 and 1.2.0 two weeks later. It pins `gpui = "=0.3.0"` and `ropey = "=2.0.0-beta.1"`. Pin exact versions and upgrade only at a phase gate. (source)

**Skill.** The repository ships coding-agent skills in `skills/gpui-kit` and `skills/gpui-kit-design-guides`. Read them before writing UI code. (source)

**Licences.** Apache-2.0. The dependency tree holds permissive licences and some MPL-2.0, which is file-level copyleft and must be on the allow list. (source, `cargo metadata`)

## Editor

- The editor owns its text. Typing changes its rope first, then it emits `InputEditsEvent` with the edits and the text after each one. (source)
- Events are queued and delivered when the outermost `update` ends, before any other update starts. Nothing can slip between a keystroke and its event. (source)
- While an input method is composing, **no edit event is emitted**. One arrives when the composition ends, covering the whole change. Until then the editor's text differs from ours. (source)
- `replace_ranges` applies several edits as one undo step, but it **ends a composition in progress**. Check `is_composing()` first. (source)
- It ignores a batch with overlapping ranges, without reporting it. Validate before calling. (source)
- Undo is one linear stack. There is no way to undo an older edit on its own. (source)
- Decorations exist for text, ranges, whole lines, gutter and overview ruler. No public API was found for interface elements between lines. (source)
- Stated limit: about 50,000 lines. (source)

## Table

`DataTable` virtualises rows and columns, pins and moves columns, and sets table roles and row counts for screen readers. Its speed at 1,000,000 × 50 is not measured. (source)

## Input methods and accessibility

- The kit's tests call the input handler directly and do not run a system input method, as its own test guide says. (source)
- On macOS, tools such as OpenKey, EVKey and Unikey are believed to send backspaces and characters instead of composing. `is_composing()` would then stay false and only the 1.5 second rule protects the human. Test both kinds. (unverified)
- GPUI builds an AccessKit tree, used by VoiceOver, Narrator and Orca. Not tried here. (source)
