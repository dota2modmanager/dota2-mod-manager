# Accessibility

The window is drawn with GPUI, and no automated check of what it offers someone who does not use a
mouse, or who listens to it rather than looks at it, runs today. So nothing is promised here.

The promises this page used to list (axe-core against WCAG, the accessibility tree a screen reader
reads, the keyboard walk, the measured contrast) were checked against the Electron window by a
simulator that was removed with it. None of them has been checked against the GPUI window, and the
app sets no roles or names for a screen reader of its own.

What the last window's list was, and what was found when it was first checked, is in
`git show v5.1.0:docs/accessibility.md`.

[screen-reader-pass.md](screen-reader-pass.md) is the pass a person can make with NVDA or Narrator.
