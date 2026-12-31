//! A one-line text field: GPUI's own `examples/input.rs` (gpui 0.3.0, Apache-2.0, Zed Industries),
//! restyled to the theme, telling its owner when the text changes, and with Ctrl where macOS
//! has Cmd. The editing (selection, clipboard, input methods, grapheme boundaries) is the
//! example's. `with_rows` makes it a field of several lines, wrapped and scrolled to the cursor.

use std::ops::Range;

use gpui::{
    actions, div, fill, point, prelude::*, px, relative, size, App, Bounds, ClipboardItem, Context, CursorStyle,
    ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad,
    Pixels, Point, ShapedLine, SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window,
};
use unicode_segmentation::*;

use crate::theme::{faint, primary, primary_dim};

actions!(
    text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        ShowCharacterPalette,
        Paste,
        Cut,
        Copy,
        Clear,
        NewLine,
        Up,
        Down,
        BackspaceWord,
        DeleteWord,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
    ]
);

/// A text field, of one line unless `with_rows` asks for more.
pub struct TextInput {
    pub focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    /// the Russian of it, for the language can change while the field is there
    source: Option<String>,
    size: f32,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    /// how many lines the field shows; one is the plain field
    rows: usize,
    /// the drawn lines of a field of several
    area: Vec<Row>,
    /// how far the field is scrolled: down one of several lines, to the right a plain one
    scroll: Pixels,
    /// the cursor moved: scroll to it when drawing next
    follow: bool,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
}

/// One drawn line of a wrapped field: its part of the text, the whole line it is a part of, where
/// that one starts in the text, and where this part starts across it and down the field.
struct Row {
    range: Range<usize>,
    line: std::sync::Arc<gpui::LineLayout>,
    line_start: usize,
    x0: Pixels,
    top: Pixels,
}

impl Row {
    fn x(&self, index: usize) -> Pixels {
        self.line.x_for_index(index.clamp(self.range.start, self.range.end) - self.line_start) - self.x0
    }

    fn index(&self, x: Pixels) -> usize {
        let at = self.line.closest_index_for_x(x.max(px(0.)) + self.x0) + self.line_start;
        at.clamp(self.range.start, self.range.end)
    }
}

/// The row the cursor at `index` stands in: the later one where a line is wrapped.
fn row_at(rows: &[Row], index: usize) -> Option<usize> {
    rows.iter().rposition(|r| r.range.start <= index)
}

/// The cursor's own width, which has to fit after the last letter.
const CURSOR: Pixels = px(2.);

/// How far a field of one line is scrolled to the right: no further than its text goes, and with
/// `cursor`, where that one has moved to, as little as brings it into view.
fn across(scroll: Pixels, cursor: Option<Pixels>, text: Pixels, field: Pixels) -> Pixels {
    let most = (text + CURSOR - field).max(px(0.));
    let to = cursor.map_or(scroll, |x| scroll.min(x).max(x + CURSOR - field));
    to.clamp(px(0.), most)
}

/// The text changed: by typing, pasting, cutting or clearing.
pub struct Changed;

impl EventEmitter<Changed> for TextInput {}

/// The keys a text field takes; Ctrl on Linux and Windows where macOS has Cmd.
pub fn bind_keys(cx: &mut App) {
    // a binding's keys are static text, so the platform's pick is made at compile time
    macro_rules! primary {
        ($key:literal) => {
            if cfg!(target_os = "macos") { concat!("cmd-", $key) } else { concat!("ctrl-", $key) }
        };
    }
    // by whole words: Alt on macOS
    macro_rules! word {
        ($key:literal) => {
            if cfg!(target_os = "macos") { concat!("alt-", $key) } else { concat!("ctrl-", $key) }
        };
    }
    cx.bind_keys([
        KeyBinding::new(word!("backspace"), BackspaceWord, Some("TextInput")),
        KeyBinding::new(word!("delete"), DeleteWord, Some("TextInput")),
        KeyBinding::new(word!("left"), WordLeft, Some("TextInput")),
        KeyBinding::new(word!("right"), WordRight, Some("TextInput")),
        KeyBinding::new(word!("shift-left"), SelectWordLeft, Some("TextInput")),
        KeyBinding::new(word!("shift-right"), SelectWordRight, Some("TextInput")),
        KeyBinding::new("backspace", Backspace, Some("TextInput")),
        KeyBinding::new("delete", Delete, Some("TextInput")),
        KeyBinding::new("left", Left, Some("TextInput")),
        KeyBinding::new("right", Right, Some("TextInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("TextInput")),
        KeyBinding::new("shift-right", SelectRight, Some("TextInput")),
        KeyBinding::new(primary!("a"), SelectAll, Some("TextInput")),
        KeyBinding::new(primary!("v"), Paste, Some("TextInput")),
        KeyBinding::new(primary!("c"), Copy, Some("TextInput")),
        KeyBinding::new(primary!("x"), Cut, Some("TextInput")),
        KeyBinding::new("home", Home, Some("TextInput")),
        KeyBinding::new("end", End, Some("TextInput")),
        KeyBinding::new("escape", Clear, Some("TextInput")),
        KeyBinding::new("enter", NewLine, Some("TextArea")),
        KeyBinding::new("up", Up, Some("TextArea")),
        KeyBinding::new("down", Down, Some("TextArea")),
        KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, Some("TextInput")),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-left", Home, Some("TextInput")),
        KeyBinding::new("cmd-right", End, Some("TextInput")),
    ]);
}

impl TextInput {
    /// The grey line shown while it is empty, again in a language just picked.
    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = placeholder.into();
        self.source = crate::i18n::source(&self.placeholder);
        cx.notify();
    }

    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let placeholder = placeholder.into();
        TextInput {
            focus_handle: cx.focus_handle(),
            content: "".into(),
            source: crate::i18n::source(&placeholder),
            placeholder,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            rows: 1,
            area: vec![],
            scroll: px(0.),
            follow: true,
            last_bounds: None,
            is_selecting: false,
            size: 14.,
        }
    }

    /// the field's text size, 14px unless a page's CSS says otherwise
    pub fn with_size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// A field of `rows` lines: Enter starts a new one, long ones wrap.
    pub fn with_rows(mut self, rows: usize) -> Self {
        self.rows = rows.max(1);
        self
    }

    fn many(&self) -> bool {
        self.rows > 1
    }

    /// Whether the field has the keyboard: the title bar's search widens while it does.
    pub fn is_focused(&self, window: &gpui::Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    /// The text set from outside, the cursor after it, as if it had been typed.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.content = text.to_string().into();
        self.selected_range = text.len()..text.len();
        self.selection_reversed = false;
        self.follow = true;
        self.marked_range = None;
        cx.emit(Changed);
        cx.notify();
    }

    /// The cursor before the first letter: a long text put in opens at its beginning, not its end.
    pub fn at_start(&mut self) {
        self.selected_range = 0..0;
        self.follow = true;
    }

    /// Escape: the field emptied, as a search box is.
    fn clear(&mut self, _: &Clear, _: &mut Window, cx: &mut Context<Self>) {
        if self.content.is_empty() || self.many() {
            // nothing to empty, or words too long to lose to a key: it is the window's
            cx.propagate();
            return;
        }
        self.content = "".into();
        self.selected_range = 0..0;
        self.marked_range = None;
        cx.emit(Changed);
        cx.notify();
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        let to = row_at(&self.area, self.cursor_offset()).map_or(0, |r| self.area[r].range.start);
        self.move_to(to, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        let to = match row_at(&self.area, self.cursor_offset()) {
            // the end of a wrapped row is the start of the next: stop a letter before it
            Some(r) if self.area.get(r + 1).is_some_and(|n| n.range.start == self.area[r].range.end) => self.previous_boundary(self.area[r].range.end),
            Some(r) => self.area[r].range.end,
            None => self.content.len(),
        };
        self.move_to(to, window, cx);
    }

    fn new_line(&mut self, _: &NewLine, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(None, "\n", window, cx);
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        self.row_step(-1, window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        self.row_step(1, window, cx);
    }

    /// The cursor a row up or down, under where it was.
    fn row_step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.cursor_offset();
        let Some(row) = row_at(&self.area, at) else { return };
        let to = match row.checked_add_signed(by).and_then(|n| self.area.get(n)) {
            Some(next) => next.index(self.area[row].x(at)),
            None if by < 0 => 0,
            None => self.content.len(),
        };
        self.move_to(to.min(self.content.len()), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn backspace_word(&mut self, _: &BackspaceWord, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(word_before(&self.content, self.cursor_offset()), window, cx);
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete_word(&mut self, _: &DeleteWord, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(word_after(&self.content, self.cursor_offset()), window, cx);
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(word_before(&self.content, self.cursor_offset()), window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(word_after(&self.content, self.cursor_offset()), window, cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(word_before(&self.content, self.cursor_offset()), window, cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(word_after(&self.content, self.cursor_offset()), window, cx);
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_selecting = true;
        window.request_virtual_keyboard();

        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else {
            self.move_to(self.index_for_mouse_position(event.position), window, cx)
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        match cx.read_from_clipboard().and_then(|item| item.text()) {
            Some(text) if self.many() => self.replace_text_in_range(None, &text.replace("\r\n", "\n").replace('\r', "\n"), window, cx),
            Some(text) => {
                let flat = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
                self.replace_text_in_range(None, &flat, window, cx);
            }
            // no words in it: a picture may be the window's to take
            None => cx.propagate(),
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }
    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.follow = true;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        if self.many() {
            let Some(b) = self.last_bounds else { return 0 };
            return self.area_index(position - b.origin);
        }

        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        line.closest_index_for_x(position.x - bounds.left() + self.scroll)
    }

    /// The text under a point of a field of several lines, counted from its corner.
    fn area_index(&self, at: Point<Pixels>) -> usize {
        let y = at.y + self.scroll;
        let row = self.area.iter().rfind(|r| r.top <= y).or(self.area.first());
        row.map_or(0, |r| r.index(at.x)).min(self.content.len())
    }

    fn wheel(&mut self, e: &gpui::ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let by = e.delta.pixel_delta(px(LINE));
        let to = if self.many() {
            let most = (px(LINE) * self.area.len() as f32 - px(LINE) * self.rows as f32).max(px(0.));
            (self.scroll - by.y).clamp(px(0.), most)
        } else {
            let (Some(line), Some(b)) = (&self.last_layout, &self.last_bounds) else { return };
            if self.content.is_empty() {
                return;
            }
            // a plain wheel goes along the line too: there is nothing above or below it
            let by = if by.x == px(0.) { by.y } else { by.x };
            across(self.scroll - by, None, line.width, b.size.width)
        };
        if to != self.scroll {
            self.scroll = to;
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.follow = true;
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;

        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }

        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;

        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }

        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

}

/// Where the word before `at` starts, the spaces after it being part of it.
fn word_before(text: &str, at: usize) -> usize {
    text.split_word_bound_indices().rev().find(|(i, w)| *i < at && !w.trim().is_empty()).map_or(0, |(i, _)| i)
}

/// Where the word after the one at `at` starts.
fn word_after(text: &str, at: usize) -> usize {
    text.split_word_bound_indices().find(|(i, w)| *i > at && !w.trim().is_empty()).map_or(text.len(), |(i, _)| i)
}

/// The part of a range that is still in the text, on whole letters: an input method can answer about
/// words the field no longer holds.
fn inside(text: &str, range: Range<usize>) -> Range<usize> {
    let on_letter = |at: usize| (0..=at.min(text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
    let start = on_letter(range.start);
    start..on_letter(range.end).max(start)
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let range = inside(&self.content, range);

        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.follow = true;
        self.marked_range.take();
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(Changed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        let range = inside(&self.content, range);

        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        self.follow = true;

        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if self.many() {
            let range = self.range_from_utf16(&range_utf16);
            let r = &self.area[row_at(&self.area, range.start)?];
            let top = bounds.top() + r.top - self.scroll;
            // the system puts an input method's list here, in its own px
            return Some(crate::zoom::more(Bounds::from_corners(point(bounds.left() + r.x(range.start), top), point(bounds.left() + r.x(range.end), top + px(LINE)))));
        }
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.content {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        Some(crate::zoom::more(Bounds::from_corners(
            point(
                bounds.left() + last_layout.x_for_index(range.start) - self.scroll,
                bounds.top(),
            ),
            point(
                bounds.left() + last_layout.x_for_index(range.end) - self.scroll,
                bounds.bottom(),
            ),
        )))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&crate::zoom::asked_at(point))?;
        if self.many() {
            return Some(self.offset_to_utf16(self.area_index(line_point)));
        }
        let last_layout = self.last_layout.as_ref()?;

        if last_layout.text != self.content {
            return None;
        }
        let utf8_index = last_layout.closest_index_for_x(line_point.x + self.scroll);
        Some(self.offset_to_utf16(utf8_index))
    }
}

/// The height of a line of any field.
const LINE: f32 = 20.;

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
    /// a field of several lines: its words, and how far each lies from the top
    words: Vec<(gpui::WrappedLine, Pixels)>,
    area: Vec<Row>,
    scroll: Pixels,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = (window.line_height() * self.input.read(cx).rows as f32).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.content.clone();
        let selected_range = input.selected_range.clone();
        let cursor = input.cursor_offset();
        let style = window.text_style();

        let (display_text, text_color) = if content.is_empty() {
            (input.source.as_deref().map_or_else(|| input.placeholder.clone(), |ru| crate::i18n::tr(ru).into()), faint().into())
        } else {
            (content, style.color)
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked_range) = input.marked_range.as_ref() {
            vec![
                TextRun {
                    len: marked_range.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display_text.len() - marked_range.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            vec![run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        if input.many() {
            let (shown, empty) = (input.rows as f32, input.content.is_empty());
            let (scroll, follow) = (input.scroll, input.follow);
            let lh = window.line_height();
            let lines = window.text_system().shape_text(display_text, font_size, &runs, Some(bounds.size.width), None).unwrap_or_default();
            let (mut words, mut area) = (vec![], vec![]);
            let (mut start, mut top) = (0, px(0.));
            for line in lines {
                let first = top;
                let whole = line.unwrapped_layout.clone();
                let cuts: Vec<usize> = line.wrap_boundaries.iter().map(|b| whole.runs[b.run_ix].glyphs[b.glyph_ix].index).chain([line.len()]).collect();
                let mut from = 0;
                for to in cuts {
                    area.push(Row { range: start + from..start + to, line: whole.clone(), line_start: start, x0: whole.x_for_index(from), top });
                    from = to;
                    top += lh;
                }
                start += line.len() + 1;
                words.push((line, first));
            }
            // the greyed example is not text: the cursor stands before it
            let here = if empty { 0 } else { cursor };
            let row = row_at(&area, here).unwrap_or(0);
            let most = (top - lh * shown).max(px(0.));
            let mut scroll = scroll.min(most);
            if follow {
                let y = lh * row as f32;
                scroll = scroll.min(y).max(y + lh - lh * shown).clamp(px(0.), most);
            }
            let at = |r: &Row, i: usize| point(bounds.left() + r.x(i), bounds.top() + r.top - scroll);
            let picked = |r: &&Row| !empty && selected_range.start < r.range.end && selected_range.end > r.range.start;
            let selection = area
                .iter()
                .filter(picked)
                .map(|r| fill(Bounds::from_corners(at(r, selected_range.start), at(r, selected_range.end) + point(px(0.), lh)), primary_dim()))
                .collect();
            let cursor = area.get(row).filter(|_| selected_range.is_empty()).map(|r| fill(Bounds::new(at(r, here), size(px(2.), lh)), primary()));
            return PrepaintState { line: None, cursor, selection, words, area, scroll };
        }
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &runs, None);

        // the greyed example is not text: the cursor stands before it
        let cursor_pos = line.x_for_index(if input.content.is_empty() { 0 } else { cursor });
        let whole = if input.content.is_empty() { px(0.) } else { line.width };
        let scroll = across(input.scroll, input.follow.then_some(cursor_pos), whole, bounds.size.width);
        let left = bounds.left() - scroll;
        let (selection, cursor) = if selected_range.is_empty() {
            (
                vec![],
                Some(fill(
                    Bounds::new(
                        point(left + cursor_pos, bounds.top()),
                        size(px(2.), bounds.bottom() - bounds.top()),
                    ),
                    primary(),
                )),
            )
        } else {
            (
                vec![fill(
                    Bounds::from_corners(
                        point(
                            left + line.x_for_index(selected_range.start),
                            bounds.top(),
                        ),
                        point(
                            left + line.x_for_index(selected_range.end),
                            bounds.bottom(),
                        ),
                    ),
                    primary_dim(),
                )],
                None,
            )
        };
        PrepaintState {
            line: Some(line),
            cursor,
            selection,
            words: vec![],
            area: vec![],
            scroll,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        for selection in prepaint.selection.drain(..) {
            window.paint_quad(selection)
        }
        let lh = window.line_height();
        for (line, top) in &prepaint.words {
            let _ = line.paint(bounds.origin + point(px(0.), *top - prepaint.scroll), lh, gpui::TextAlign::Left, None, window, cx);
        }
        let line = prepaint.line.take();
        if let Some(line) = &line {
            let _ = line.paint(bounds.origin - point(prepaint.scroll, px(0.)), lh, gpui::TextAlign::Left, None, window, cx);
        }

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        self.input.update(cx, |input, _cx| {
            input.last_layout = line;
            input.area = std::mem::take(&mut prepaint.area);
            input.scroll = prepaint.scroll;
            input.follow = false;
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .key_context(if self.many() { "TextInput TextArea" } else { "TextInput" })
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::show_character_palette))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::clear))
            .on_action(cx.listener(Self::new_line))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::backspace_word))
            .on_action(cx.listener(Self::delete_word))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_scroll(cx.listener(Self::wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            // a press anywhere else is the end of typing here
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                if this.focus_handle.is_focused(window) {
                    window.blur(cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .line_height(px(LINE))
            .text_size(px(self.size))
            .child(div().h(px(LINE * self.rows as f32)).w_full().child(TextElement { input: cx.entity() }))
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::{across, inside, word_after, word_before};

    /// Reported 2026-12-28: the end of a preset's long name could not be seen while renaming it.
    #[test]
    fn a_long_line_follows_the_cursor() {
        let at = |scroll: f32, cursor: Option<f32>, text: f32| across(px(scroll), cursor.map(px), px(text), px(100.));
        assert_eq!(at(0., Some(300.), 300.), px(202.), "the end of it, the cursor too");
        assert_eq!(at(202., Some(250.), 300.), px(202.), "a cursor in view moves nothing");
        assert_eq!(at(202., Some(40.), 300.), px(40.));
        assert_eq!(at(202., None, 300.), px(202.), "stays where it was");
        assert_eq!(at(202., None, 150.), px(52.), "the text got shorter");
        assert_eq!(at(202., Some(50.), 50.), px(0.), "a short one is not scrolled");
    }

    #[test]
    fn ctrl_goes_by_words() {
        let text = "две лапы  кот";
        let (paws, cat) = (text.find("лапы").unwrap(), text.find("кот").unwrap());
        assert_eq!([text.len(), cat, paws + 2, paws, 0].map(|i| word_before(text, i)), [cat, paws, paws, 0, 0]);
        assert_eq!([0, paws, cat, text.len()].map(|i| word_after(text, i)), [paws, cat, text.len(), text.len()]);
    }

    #[test]
    fn a_range_of_words_gone_from_the_field_is_what_is_left_of_it() {
        // an input method answered about 24 letters when one was left, and the app closed
        assert_eq!(inside("ы", 0..24), 0..2);
        assert_eq!(inside("a", 24..30), 1..1);
        assert_eq!(inside("ыы", 1..3), 0..2);
        assert_eq!(inside("abc", 1..2), 1..2);
    }
}
