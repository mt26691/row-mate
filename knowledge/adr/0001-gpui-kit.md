# 1. Build the interface with GPUI Kit, behind one module

Proposed, 2027-01-01.

**Situation.** The brief asks for GPUI Kit, with Tauri as the way out. The kit reached 1.0 two weeks ago and changes weekly. Its editor and table cover most of the design, but not boxes between lines and not undo of an older edit.

**Decision.** Use GPUI Kit with exact version pins. Only one module in `app` touches its editor and table. Upgrade at phase gates only.

**Rejected.**
- *Plain GPUI.* We would write our own editor with input method support, the riskiest part of the app.
- *Tauri from the start.* Mature editor and good input methods, but the 16 ms and 60 fps targets become harder, and the user prefers native.
- *Forking the kit.* Weekly upstream changes would have to be merged by hand.

**Cost.** We depend on a young library. If a needed hook is missing, we wait or change the design.

**Changes our mind.** The spikes in `ARCHITECTURE.md` section 14: a lost character with Vietnamese input, or frames over 33 ms. Both must be measured on the user's Mac before Phase 1 builds on this.
