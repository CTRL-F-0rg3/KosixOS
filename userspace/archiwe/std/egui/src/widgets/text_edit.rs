use std::sync::Arc;
use std::ops::Range;

use crate::color::Color32;
use crate::context::{Context, CursorIcon};
use crate::emath::{Align, Pos2, Rect, Vec2, pos2, vec2};
use crate::id::Id;
use crate::input::{Event, Key, Modifiers};
use crate::response::{Response, Sense};
use crate::style::{FontId, Margin, Stroke, TextStyle};
use crate::text::{Galley, TextFormat, WidgetText, layout};
use crate::ui::{Ui, Widget};

/// Text a [`TextEdit`] can show and, if mutable, change. Indices are in chars.
pub trait TextBuffer {
    fn is_mutable(&self) -> bool;
    fn as_str(&self) -> &str;
    fn insert_text(&mut self, text: &str, char_index: usize) -> usize;
    fn delete_char_range(&mut self, range: Range<usize>);

    fn clear(&mut self) {
        let n = self.as_str().chars().count();
        self.delete_char_range(0..n);
    }

    fn replace_with(&mut self, text: &str) {
        self.clear();
        self.insert_text(text, 0);
    }

    fn take(&mut self) -> String {
        let s = String::from(self.as_str());
        self.clear();
        s
    }
}

fn byte_index(s: &str, char_index: usize) -> usize {
    s.char_indices().nth(char_index).map_or(s.len(), |(i, _)| i)
}

impl TextBuffer for String {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        self
    }

    fn insert_text(&mut self, text: &str, char_index: usize) -> usize {
        let at = byte_index(self, char_index);
        self.insert_str(at, text);
        text.chars().count()
    }

    fn delete_char_range(&mut self, range: Range<usize>) {
        let (a, b) = (byte_index(self, range.start), byte_index(self, range.end));
        self.replace_range(a..b, "");
    }
}

impl TextBuffer for &str {
    fn is_mutable(&self) -> bool {
        false
    }

    fn as_str(&self) -> &str {
        self
    }

    fn insert_text(&mut self, _text: &str, _char_index: usize) -> usize {
        0
    }

    fn delete_char_range(&mut self, _range: Range<usize>) {}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CCursor {
    pub index: usize,
}

impl CCursor {
    pub fn new(index: usize) -> CCursor {
        CCursor { index }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CCursorRange {
    pub primary: CCursor,
    pub secondary: CCursor,
}

impl CCursorRange {
    pub fn one(c: CCursor) -> CCursorRange {
        CCursorRange { primary: c, secondary: c }
    }

    pub fn two(min: CCursor, max: CCursor) -> CCursorRange {
        CCursorRange { primary: max, secondary: min }
    }

    pub fn is_empty(&self) -> bool {
        self.primary == self.secondary
    }

    pub fn sorted(&self) -> Range<usize> {
        let (a, b) = (self.primary.index, self.secondary.index);
        a.min(b)..a.max(b)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextCursorState {
    range: Option<CCursorRange>,
}

impl TextCursorState {
    pub fn char_range(&self) -> Option<CCursorRange> {
        self.range
    }

    pub fn set_char_range(&mut self, range: Option<CCursorRange>) {
        self.range = range;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextEditState {
    pub cursor: TextCursorState,
    scroll: Vec2,
}

impl TextEditState {
    pub fn load(ctx: &Context, id: Id) -> Option<TextEditState> {
        ctx.data(|d| d.get_temp(id))
    }

    pub fn store(self, ctx: &Context, id: Id) {
        ctx.data_mut(|d| d.insert_temp(id, self));
    }
}

pub struct TextEditOutput {
    pub response: Response,
    pub galley: Arc<Galley>,
    pub galley_pos: Pos2,
    pub text_clip_rect: Rect,
    pub state: TextEditState,
    pub cursor_range: Option<CCursorRange>,
}

pub struct TextEdit<'t> {
    text: &'t mut dyn TextBuffer,
    hint: WidgetText,
    id: Option<Id>,
    id_salt: Option<Id>,
    multiline: bool,
    password: bool,
    desired_width: Option<f32>,
    desired_rows: usize,
    frame: bool,
    interactive: bool,
    font: Option<FontId>,
    text_color: Option<Color32>,
    char_limit: usize,
    margin: Margin,
    lock_focus: bool,
    align: Align,
    return_key: bool,
}

impl<'t> TextEdit<'t> {
    pub fn singleline(text: &'t mut dyn TextBuffer) -> TextEdit<'t> {
        TextEdit {
            text,
            hint: WidgetText::default(),
            id: None,
            id_salt: None,
            multiline: false,
            password: false,
            desired_width: None,
            desired_rows: 1,
            frame: true,
            interactive: true,
            font: None,
            text_color: None,
            char_limit: usize::MAX,
            margin: Margin::symmetric(8.0, 4.0),
            lock_focus: false,
            align: Align::Min,
            return_key: true,
        }
    }

    pub fn multiline(text: &'t mut dyn TextBuffer) -> TextEdit<'t> {
        TextEdit { multiline: true, desired_rows: 4, ..TextEdit::singleline(text) }
    }

    pub fn code_editor(mut self) -> Self {
        self.font = Some(FontId::monospace(13.0));
        self.lock_focus = true;
        self
    }

    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    pub fn id_source(self, salt: impl std::hash::Hash) -> Self {
        self.id_salt(salt)
    }

    pub fn id_salt(mut self, salt: impl std::hash::Hash) -> Self {
        self.id_salt = Some(Id::new(salt));
        self
    }

    pub fn hint_text(mut self, hint: impl Into<WidgetText>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn password(mut self, v: bool) -> Self {
        self.password = v;
        self
    }

    pub fn desired_width(mut self, w: f32) -> Self {
        self.desired_width = Some(w);
        self
    }

    pub fn desired_rows(mut self, rows: usize) -> Self {
        self.desired_rows = rows.max(1);
        self
    }

    pub fn frame(mut self, v: bool) -> Self {
        self.frame = v;
        self
    }

    pub fn interactive(mut self, v: bool) -> Self {
        self.interactive = v;
        self
    }

    pub fn font(mut self, font: impl Into<FontId>) -> Self {
        self.font = Some(font.into());
        self
    }

    pub fn text_color(mut self, c: impl Into<Color32>) -> Self {
        self.text_color = Some(c.into());
        self
    }

    pub fn char_limit(mut self, n: usize) -> Self {
        self.char_limit = n;
        self
    }

    pub fn margin(mut self, m: impl Into<Margin>) -> Self {
        self.margin = m.into();
        self
    }

    pub fn lock_focus(mut self, v: bool) -> Self {
        self.lock_focus = v;
        self
    }

    pub fn horizontal_align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }

    pub fn return_key(mut self, v: bool) -> Self {
        self.return_key = v;
        self
    }

    pub fn clip_text(self, _v: bool) -> Self {
        self
    }

    pub fn show(self, ui: &mut Ui) -> TextEditOutput {
        show(self, ui)
    }
}

impl Widget for TextEdit<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        show(self, ui).response
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn word_left(chars: &[char], mut i: usize) -> usize {
    while i > 0 && !is_word(chars[i - 1]) {
        i -= 1;
    }
    while i > 0 && is_word(chars[i - 1]) {
        i -= 1;
    }
    i
}

fn word_right(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && !is_word(chars[i]) {
        i += 1;
    }
    while i < chars.len() && is_word(chars[i]) {
        i += 1;
    }
    i
}

fn line_start(chars: &[char], mut i: usize) -> usize {
    while i > 0 && chars[i - 1] != '\n' {
        i -= 1;
    }
    i
}

fn line_end(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && chars[i] != '\n' {
        i += 1;
    }
    i
}

struct Editor<'a> {
    text: &'a mut dyn TextBuffer,
    range: CCursorRange,
    changed: bool,
    char_limit: usize,
}

impl Editor<'_> {
    fn chars(&self) -> Vec<char> {
        self.text.as_str().chars().collect()
    }

    fn delete_selection(&mut self) -> bool {
        let r = self.range.sorted();
        if r.is_empty() {
            return false;
        }
        self.text.delete_char_range(r.clone());
        self.range = CCursorRange::one(CCursor::new(r.start));
        self.changed = true;
        true
    }

    fn insert(&mut self, s: &str) {
        if !self.text.is_mutable() {
            return;
        }
        self.delete_selection();
        let room = self.char_limit.saturating_sub(self.text.as_str().chars().count());
        let s: String = s.chars().take(room).collect();
        if s.is_empty() {
            return;
        }
        let at = self.range.primary.index;
        let n = self.text.insert_text(&s, at);
        self.range = CCursorRange::one(CCursor::new(at + n));
        self.changed = true;
    }

    fn selected(&self) -> String {
        let r = self.range.sorted();
        self.text.as_str().chars().skip(r.start).take(r.len()).collect()
    }

    fn move_to(&mut self, i: usize, select: bool) {
        self.range.primary = CCursor::new(i);
        if !select {
            self.range.secondary = self.range.primary;
        }
    }
}

fn show(te: TextEdit, ui: &mut Ui) -> TextEditOutput {
    let s = ui.style().clone();
    let v = &s.visuals;
    let font = te.font.unwrap_or_else(|| s.font_id(if te.font.is_some() { TextStyle::Monospace } else { TextStyle::Body }));
    let color = te.text_color.unwrap_or(v.text_color());
    let format = TextFormat::simple(font, color);
    let row_h = crate::text::row_height(font);
    let avail = ui.available_size_before_wrap().x;
    let width = match te.desired_width {
        Some(w) if w.is_finite() => w,
        Some(_) => avail,
        None if te.multiline => if avail.is_finite() { avail } else { s.spacing.text_edit_width },
        None => s.spacing.text_edit_width.min(if avail.is_finite() { avail } else { f32::INFINITY }),
    }
    .max(40.0);
    let margin = te.margin;
    let wrap = te.multiline.then_some(width - margin.left - margin.right);
    let display = |t: &str| if te.password { t.chars().map(|_| '•').collect() } else { String::from(t) };

    let galley = layout(display(te.text.as_str()), format, wrap);
    let rows = if te.multiline { te.desired_rows as f32 } else { 1.0 };
    let height = (galley.size().y.max(row_h * rows) + margin.top + margin.bottom).max(if te.multiline { 0.0 } else { s.spacing.interact_size.y });
    let (auto_id, rect) = ui.allocate_space(vec2(width, height));
    let id = te.id.or(te.id_salt.map(|salt| ui.id().with(salt))).unwrap_or(auto_id);
    let sense = if te.interactive { Sense::click_and_drag() } else { Sense::hover() };
    let mut response = ui.interact(rect, id, sense);
    let ctx = ui.ctx().clone();
    let mut state = TextEditState::load(&ctx, id).unwrap_or_default();
    let n_chars = te.text.as_str().chars().count();
    let mut range = state.cursor.range.unwrap_or(CCursorRange::one(CCursor::new(n_chars)));
    range.primary.index = range.primary.index.min(n_chars);
    range.secondary.index = range.secondary.index.min(n_chars);
    let inner = Rect::from_min_max(rect.min + margin.left_top(), rect.max - margin.right_bottom());
    let text_origin = |scroll: Vec2| pos2(inner.min.x - scroll.x, inner.min.y + if te.multiline { 0.0 } else { (inner.height() - row_h) * 0.5 } - scroll.y);

    if response.hovered() && te.interactive {
        ctx.set_cursor_icon(CursorIcon::Text);
    }
    if te.interactive && let Some(p) = response.interact_pointer_pos() {
        let at = galley.char_at(p - text_origin(state.scroll).to_vec2());
        let pressed = ctx.input(|i| i.pointer.primary_pressed());
        if pressed && response.is_pointer_button_down_on() {
            if !response.has_focus() {
                ctx.memory_mut(|m| m.request_focus(id));
            }
            ctx.claim_focus();
            let shift = ctx.input(|i| i.modifiers.shift);
            range.primary = CCursor::new(at);
            if !shift {
                range.secondary = range.primary;
            }
        } else if response.dragged() {
            range.primary = CCursor::new(at);
        }
        if response.double_clicked() {
            let chars: Vec<char> = te.text.as_str().chars().collect();
            range = CCursorRange::two(CCursor::new(word_left(&chars, at)), CCursor::new(word_right(&chars, at)));
        }
    }

    let focused = ctx.memory(|m| m.has_focus(id));
    let opts = Opts { multiline: te.multiline, password: te.password, lock_focus: te.lock_focus, return_key: te.return_key };
    let mut ed = Editor { text: te.text, range, changed: false, char_limit: te.char_limit };
    if focused && te.interactive {
        let events = ctx.input(|i| i.events.clone());
        let mut handled: Vec<usize> = Vec::new();
        for (ei, e) in events.iter().enumerate() {
            let used = match e {
                Event::Text(t) => {
                    let t: String = if te.multiline { t.clone() } else { t.chars().filter(|&c| c != '\n' && c != '\r').collect() };
                    ed.insert(&t);
                    true
                }
                Event::Paste(t) => {
                    ed.insert(t);
                    true
                }
                Event::Copy => {
                    if !te.password {
                        ctx.copy_text(ed.selected());
                    }
                    true
                }
                Event::Cut => {
                    if !te.password {
                        ctx.copy_text(ed.selected());
                    }
                    ed.delete_selection();
                    true
                }
                Event::Key { key, pressed: true, modifiers, .. } => key_event(&mut ed, &ctx, *key, *modifiers, opts, &galley, id),
                _ => false,
            };
            if used {
                handled.push(ei);
            }
        }
        if !handled.is_empty() {
            ctx.input_mut(|i| {
                let mut k = 0;
                i.events.retain(|_| {
                    let keep = !handled.contains(&k);
                    k += 1;
                    keep
                });
            });
        }
    }
    let changed = ed.changed;
    let range = ed.range;
    let text = String::from(ed.text.as_str());
    let galley = if changed { layout(display(&text), format, wrap) } else { galley };
    if changed {
        response.mark_changed();
    }

    let focused = ctx.memory(|m| m.has_focus(id));
    let caret = galley.pos_from_char(range.primary.index);
    if !te.multiline {
        let visible = inner.width();
        if caret.min.x - state.scroll.x > visible {
            state.scroll.x = caret.min.x - visible + 2.0;
        } else if caret.min.x < state.scroll.x {
            state.scroll.x = caret.min.x;
        }
        if galley.size().x <= visible {
            state.scroll.x = 0.0;
        }
    }
    let origin = text_origin(state.scroll);
    let origin = if !te.multiline && te.align != Align::Min && galley.size().x < inner.width() {
        pos2(te.align.align_size_within_range(galley.size().x, inner.x_range()).min, origin.y)
    } else {
        origin
    };

    let painter = ui.painter().clone();
    if te.frame {
        let w = *v.widgets.style(&response);
        let stroke = if focused { Stroke::new(1.5, v.accent) } else if response.hovered() { v.widgets.hovered.bg_stroke } else { v.widgets.inactive.bg_stroke };
        painter.rect(rect, w.corner_radius, v.extreme_bg_color, stroke);
    }
    let clip = painter.with_clip_rect(inner.expand(1.0));
    if focused && !range.is_empty() {
        let sel = range.sorted();
        for row in &galley.rows {
            let len = row.text.chars().count();
            let (a, b) = (sel.start.max(row.char_start), sel.end.min(row.char_start + len));
            if a > b || (a == b && !(row.ends_with_newline && sel.end > row.char_start + len)) {
                continue;
            }
            let x0 = galley.measure_chars(row, a - row.char_start);
            let mut x1 = galley.measure_chars(row, b - row.char_start);
            if row.ends_with_newline && sel.end > row.char_start + len {
                x1 += 4.0;
            }
            let r = Rect::from_min_max(pos2(origin.x + x0, origin.y + row.rect.min.y), pos2(origin.x + x1, origin.y + row.rect.max.y));
            clip.rect_filled(r, 2.0, v.selection.bg_fill);
        }
    }
    if galley.is_empty() && !te.hint.is_empty() {
        let hint = te.hint.clone().into_galley(&s, wrap, TextStyle::Body, v.weak_text_color());
        clip.galley(origin, hint, v.weak_text_color());
    } else {
        clip.galley(origin, galley.clone(), color);
    }
    if focused && te.interactive {
        let c = caret.translate(origin.to_vec2());
        clip.vline(c.min.x + 0.5, c.min.y..=c.max.y, v.text_cursor);
        if te.multiline && range.primary != state.cursor.range.map_or(range.primary, |r| r.primary) {
            ctx.request_scroll_to(c.expand(4.0));
        }
    }
    state.cursor.range = Some(range);
    state.store(&ctx, id);
    TextEditOutput { response, galley, galley_pos: origin, text_clip_rect: inner, state, cursor_range: Some(range) }
}

#[derive(Clone, Copy)]
struct Opts {
    multiline: bool,
    password: bool,
    lock_focus: bool,
    return_key: bool,
}

fn key_event(ed: &mut Editor, ctx: &Context, key: Key, m: Modifiers, te: Opts, galley: &Galley, id: Id) -> bool {
    let chars = ed.chars();
    let i = ed.range.primary.index;
    let word = m.ctrl || m.command;
    match key {
        Key::ArrowLeft => {
            let to = if !m.shift && !ed.range.is_empty() { ed.range.sorted().start } else if word { word_left(&chars, i) } else { i.saturating_sub(1) };
            ed.move_to(to, m.shift);
        }
        Key::ArrowRight => {
            let to = if !m.shift && !ed.range.is_empty() { ed.range.sorted().end } else if word { word_right(&chars, i) } else { (i + 1).min(chars.len()) };
            ed.move_to(to, m.shift);
        }
        Key::Home => ed.move_to(if word { 0 } else { line_start(&chars, i) }, m.shift),
        Key::End => ed.move_to(if word { chars.len() } else { line_end(&chars, i) }, m.shift),
        Key::ArrowUp | Key::ArrowDown if te.multiline => {
            let pos = galley.pos_from_char(i);
            let dy = if key == Key::ArrowUp { -galley.row_height } else { galley.row_height };
            let target = pos2(pos.min.x, pos.center().y + dy);
            let to = if target.y < 0.0 { 0 } else if target.y > galley.rect.max.y { chars.len() } else { galley.char_at(target) };
            ed.move_to(to, m.shift);
        }
        Key::Backspace => {
            if !ed.delete_selection() && i > 0 && ed.text.is_mutable() {
                let from = if word { word_left(&chars, i) } else { i - 1 };
                ed.text.delete_char_range(from..i);
                ed.move_to(from, false);
                ed.changed = true;
            }
        }
        Key::Delete => {
            if !ed.delete_selection() && i < chars.len() && ed.text.is_mutable() {
                let to = if word { word_right(&chars, i) } else { i + 1 };
                ed.text.delete_char_range(i..to);
                ed.changed = true;
            }
        }
        Key::Enter => {
            if te.multiline && !(m.ctrl || m.command) {
                ed.insert("\n");
            } else if te.return_key {
                ctx.memory_mut(|mem| mem.surrender_focus(id));
                // Left for the app: `lost_focus() && key_pressed(Enter)` means "submit".
                return false;
            }
        }
        Key::Escape => {
            if !te.lock_focus {
                ctx.memory_mut(|mem| mem.surrender_focus(id));
            }
        }
        Key::Tab if te.multiline && te.lock_focus => ed.insert("    "),
        Key::A if word => {
            ed.range = CCursorRange::two(CCursor::new(0), CCursor::new(chars.len()));
        }
        Key::C if word => {
            if !te.password {
                ctx.copy_text(ed.selected());
            }
        }
        Key::X if word => {
            if !te.password {
                ctx.copy_text(ed.selected());
            }
            ed.delete_selection();
        }
        Key::V if word => {
            let clip = ctx.clipboard();
            let clip: String = if te.multiline { clip } else { clip.chars().filter(|&c| c != '\n').collect() };
            ed.insert(&clip);
        }
        _ => return false,
    }
    true
}
