# 2. The editor owns the screen, `Workspace` owns the revisions

Proposed, 2027-01-01.

**Situation.** `Workspace::apply` should be the only thing that changes state, but the kit's editor owns its text and reports changes afterwards. During composition it reports nothing at all.

**Decision.** Human typing changes the editor first and reaches `Workspace` as `EditTab` in the same frame. Agent edits go through `apply` first and then into the editor. While composing, or within 1.5 seconds of typing, agent edits become proposals.

**Rejected.**
- *`Workspace` first, editor draws the result.* Clean, but every key press would pass through code the input method does not know about, and composition breaks.
- *A CRDT.* Solves many writers on many machines. We have two writers and one thread. It would also merge overlapping edits silently, and the brief asks for a conflict the agent must resolve.
- *Locking the tab while someone writes.* Breaks the idea of one shared workspace.

**Cost.** Two copies of the text that must stay equal. Debug builds compare them after every change. Undo of one old agent edit needs our own code.

**Changes our mind.** An editor that lets the host own the text.
