use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::cell::RefCell;
use std::time::Duration;

use crate::emath::{Pos2, Rect, Vec2};
use crate::id::{Id, LayerId, Order};
use crate::input::{Event, InputState, Key, Modifiers, PointerButton, RawInput};
use crate::memory::Memory;
use crate::response::{Response, Sense};
use crate::shape::{ClippedShape, Painter, ShapeIdx};
use crate::style::{Style, Visuals};
use crate::texture::{ColorImage, TextureHandle, TextureId, TextureOptions};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CursorIcon {
    #[default]
    Default,
    None,
    PointingHand,
    Text,
    VerticalText,
    Crosshair,
    Move,
    Grab,
    Grabbing,
    NotAllowed,
    NoDrop,
    Wait,
    Progress,
    Help,
    ContextMenu,
    Copy,
    Alias,
    Cell,
    AllScroll,
    ZoomIn,
    ZoomOut,
    ResizeHorizontal,
    ResizeVertical,
    ResizeNeSw,
    ResizeNwSe,
    ResizeEast,
    ResizeWest,
    ResizeNorth,
    ResizeSouth,
    ResizeNorthEast,
    ResizeNorthWest,
    ResizeSouthEast,
    ResizeSouthWest,
    ResizeColumn,
    ResizeRow,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenUrl {
    pub url: String,
    pub new_tab: bool,
}

impl OpenUrl {
    pub fn same_tab(url: impl Into<String>) -> OpenUrl {
        OpenUrl { url: url.into(), new_tab: false }
    }

    pub fn new_tab(url: impl Into<String>) -> OpenUrl {
        OpenUrl { url: url.into(), new_tab: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformOutput {
    pub cursor_icon: CursorIcon,
    pub copied_text: String,
    pub open_url: Option<OpenUrl>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ViewportCommand {
    Close,
    CancelClose,
    Title(String),
    Minimized(bool),
    Maximized(bool),
    Fullscreen(bool),
    StartDrag,
    InnerSize(Vec2),
    MinInnerSize(Vec2),
    Focus,
}

pub struct FullOutput {
    pub platform_output: PlatformOutput,
    pub shapes: Vec<ClippedShape>,
    /// `None`: nothing will change until new input arrives.
    pub repaint_after: Option<Duration>,
    pub viewport_commands: Vec<ViewportCommand>,
    pub pixels_per_point: f32,
}

#[derive(Clone, Copy)]
struct WidgetRect {
    id: Id,
    layer: LayerId,
    rect: Rect,
    sense: Sense,
}

#[derive(Default)]
struct ContextImpl {
    style: Arc<Style>,
    input: InputState,
    memory: Memory,
    layers: BTreeMap<LayerId, Vec<ClippedShape>>,
    widgets: Vec<WidgetRect>,
    prev_widgets: Vec<WidgetRect>,
    area_rects: Vec<(LayerId, Rect)>,
    prev_area_rects: Vec<(LayerId, Rect)>,
    available_rect: Rect,
    used_rect: Rect,
    output: PlatformOutput,
    repaint_now: bool,
    repaint_after: Option<f64>,
    commands: Vec<ViewportCommand>,
    textures: BTreeMap<TextureId, (Rc<vise::Image>, usize)>,
    next_texture: u64,
    clipboard: String,
    hit: Option<Id>,
    top_layer: Option<LayerId>,
    focus_claimed: bool,
    close_menus: bool,
    scroll_target: Option<Rect>,
    tooltip_layer_used: bool,
}

/// Shared handle to the GUI state; cheap to clone.
#[derive(Clone, Default)]
pub struct Context(Rc<RefCell<ContextImpl>>);

impl PartialEq for Context {
    fn eq(&self, o: &Context) -> bool {
        Rc::ptr_eq(&self.0, &o.0)
    }
}

fn layer_under(areas: &[(LayerId, Rect)], order: &[LayerId], pos: Pos2) -> Option<LayerId> {
    let mut best: Option<(LayerId, usize)> = None;
    for &(layer, rect) in areas {
        if !rect.contains(pos) {
            continue;
        }
        let rank = order.iter().position(|&l| l == layer).unwrap_or(0);
        let better = match best {
            None => true,
            Some((b, br)) => (layer.order, rank) > (b.order, br),
        };
        if better {
            best = Some((layer, rank));
        }
    }
    best.map(|b| b.0)
}

impl Context {
    pub fn new() -> Context {
        let ctx = Context::default();
        ctx.0.borrow_mut().style = Arc::new(Style::default());
        ctx
    }

    fn read<R>(&self, f: impl FnOnce(&ContextImpl) -> R) -> R {
        f(&self.0.borrow())
    }

    fn write<R>(&self, f: impl FnOnce(&mut ContextImpl) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }

    /// Runs one frame: feeds input, calls `run_ui`, collects what to draw.
    pub fn run(&self, raw: RawInput, run_ui: impl FnOnce(&Context)) -> FullOutput {
        self.begin_pass(raw);
        run_ui(self);
        self.end_pass()
    }

    pub fn begin_frame(&self, raw: RawInput) {
        self.begin_pass(raw);
    }

    pub fn end_frame(&self) -> FullOutput {
        self.end_pass()
    }

    pub fn begin_pass(&self, raw: RawInput) {
        self.write(|c| {
            c.memory.frame_nr += 1;
            c.input.begin(raw);
            c.layers.clear();
            c.prev_widgets = std::mem::take(&mut c.widgets);
            c.prev_area_rects = std::mem::take(&mut c.area_rects);
            c.available_rect = c.input.screen_rect;
            c.used_rect = Rect::NOTHING;
            c.output.cursor_icon = CursorIcon::Default;
            c.output.open_url = None;
            c.repaint_now = false;
            c.repaint_after = None;
            c.focus_claimed = false;
            c.close_menus = false;
            c.tooltip_layer_used = false;
            c.memory.focus_prev = c.memory.focus;
            c.memory.focus_list = std::mem::take(&mut c.memory.focus_list_now);
            let pos = c.input.pointer.latest_pos();
            c.top_layer = pos.map(|p| layer_under(&c.prev_area_rects, &c.memory.order, p).unwrap_or_else(LayerId::background));
            c.hit = match (pos, c.top_layer) {
                (Some(p), Some(layer)) => c.prev_widgets.iter().rev().find(|w| w.layer == layer && w.sense.interactive() && w.rect.contains(p)).map(|w| w.id),
                _ => None,
            };
            if c.input.pointer.primary_pressed() {
                if let Some(layer) = c.top_layer.filter(|l| l.order == Order::Middle) {
                    c.memory.order.retain(|&l| l != layer);
                    c.memory.order.push(layer);
                }
                c.memory.active = None;
            }
            if !c.memory.popups.is_empty() && c.input.consume_key(Modifiers::NONE, Key::Escape) {
                c.memory.popups.pop();
            }
            let shift = c.input.modifiers.shift;
            let list = &c.memory.focus_list;
            let cur = c.memory.focus.and_then(|f| list.iter().position(|&i| i == f));
            if let Some(i) = cur.filter(|_| c.input.key_pressed(Key::Tab)) {
                let n = list.len();
                let next = if shift { (i + n - 1) % n } else { (i + 1) % n };
                c.memory.focus = Some(list[next]);
                c.input.events.retain(|e| !matches!(e, Event::Key { key: Key::Tab, .. }));
            }
        });
    }

    pub fn end_pass(&self) -> FullOutput {
        self.write(|c| {
            let p = &c.input.pointer;
            if p.primary_pressed() && !c.focus_claimed {
                c.memory.focus = None;
            }
            if p.any_released() && !c.memory.popups.is_empty() && c.memory.frame_nr > c.memory.popup_opened_frame {
                let pos = p.interact_pos();
                let inside = pos.is_some_and(|pos| c.area_rects.iter().any(|(l, r)| l.order == Order::Foreground && r.contains(pos)));
                if !inside || c.close_menus {
                    c.memory.popups.clear();
                }
            }
            if c.close_menus {
                c.memory.popups.clear();
            }
            if !c.input.pointer.primary_down() {
                c.memory.active = None;
                c.memory.dragging = None;
            }
            c.input.pointer.end();
            let frame = c.memory.frame_nr;
            c.memory.areas.retain(|_, a| a.last_frame + 1 >= frame);
            let alive: Vec<LayerId> = c.memory.order.iter().copied().filter(|l| c.area_rects.iter().any(|(a, _)| a == l)).collect();
            c.memory.order = alive;
            if c.input.pointer.is_moving() || c.input.pointer.any_down() {
                c.repaint_now |= c.memory.hover_since.is_some();
            }

            let mut keys: Vec<LayerId> = c.layers.keys().copied().collect();
            let order = &c.memory.order;
            keys.sort_by_key(|l| (l.order, order.iter().position(|o| o == l).unwrap_or(usize::MAX)));
            let mut shapes = Vec::new();
            for k in keys {
                if let Some(v) = c.layers.remove(&k) {
                    shapes.extend(v);
                }
            }
            let repaint_after = if std::mem::take(&mut c.repaint_now) {
                Some(Duration::ZERO)
            } else {
                c.repaint_after.map(|t| Duration::from_millis(((t - c.input.time).max(0.0) * 1000.0) as u64))
            };
            FullOutput {
                platform_output: std::mem::take(&mut c.output),
                shapes,
                repaint_after,
                viewport_commands: std::mem::take(&mut c.commands),
                pixels_per_point: 1.0,
            }
        })
    }

    pub fn input<R>(&self, f: impl FnOnce(&InputState) -> R) -> R {
        self.read(|c| f(&c.input))
    }

    pub fn input_mut<R>(&self, f: impl FnOnce(&mut InputState) -> R) -> R {
        self.write(|c| f(&mut c.input))
    }

    pub fn memory<R>(&self, f: impl FnOnce(&Memory) -> R) -> R {
        self.read(|c| f(&c.memory))
    }

    pub fn memory_mut<R>(&self, f: impl FnOnce(&mut Memory) -> R) -> R {
        self.write(|c| f(&mut c.memory))
    }

    pub fn data<R>(&self, f: impl FnOnce(&crate::memory::IdTypeMap) -> R) -> R {
        self.read(|c| f(&c.memory.data))
    }

    pub fn data_mut<R>(&self, f: impl FnOnce(&mut crate::memory::IdTypeMap) -> R) -> R {
        self.write(|c| f(&mut c.memory.data))
    }

    pub fn output<R>(&self, f: impl FnOnce(&PlatformOutput) -> R) -> R {
        self.read(|c| f(&c.output))
    }

    pub fn output_mut<R>(&self, f: impl FnOnce(&mut PlatformOutput) -> R) -> R {
        self.write(|c| f(&mut c.output))
    }

    pub fn style(&self) -> Arc<Style> {
        self.read(|c| c.style.clone())
    }

    pub fn set_style(&self, style: impl Into<Arc<Style>>) {
        self.write(|c| c.style = style.into());
    }

    pub fn style_mut(&self, f: impl FnOnce(&mut Style)) {
        self.write(|c| f(Arc::make_mut(&mut c.style)));
    }

    pub fn set_visuals(&self, visuals: Visuals) {
        self.style_mut(|s| s.visuals = visuals);
    }

    /// Follows a KosixOS theme: colors, spacing, fonts and animations.
    pub fn set_kosix_theme(&self, theme: &sys_theme::Theme) {
        self.set_style(Style::kosix(theme));
    }

    pub fn pixels_per_point(&self) -> f32 {
        1.0
    }

    pub fn set_pixels_per_point(&self, _ppp: f32) {}

    pub fn zoom_factor(&self) -> f32 {
        1.0
    }

    pub fn frame_nr(&self) -> u64 {
        self.read(|c| c.memory.frame_nr)
    }

    pub fn screen_rect(&self) -> Rect {
        self.read(|c| c.input.screen_rect)
    }

    pub fn available_rect(&self) -> Rect {
        self.read(|c| c.available_rect)
    }

    pub(crate) fn set_available_rect(&self, r: Rect) {
        self.write(|c| c.available_rect = r);
    }

    pub fn used_rect(&self) -> Rect {
        self.read(|c| c.used_rect)
    }

    pub(crate) fn expand_used_rect(&self, r: Rect) {
        self.write(|c| c.used_rect = c.used_rect.union(r));
    }

    pub fn request_repaint(&self) {
        self.write(|c| c.repaint_now = true);
    }

    /// Whether [`Context::request_repaint`] was called since the last frame.
    pub fn has_requested_repaint(&self) -> bool {
        self.read(|c| c.repaint_now)
    }

    pub fn request_repaint_after(&self, after: Duration) {
        self.write(|c| {
            let at = c.input.time + after.as_secs_f64();
            c.repaint_after = Some(c.repaint_after.map_or(at, |t| t.min(at)));
        });
    }

    pub fn request_repaint_after_secs(&self, secs: f32) {
        self.request_repaint_after(Duration::from_secs_f32(secs.max(0.0)));
    }

    pub fn send_viewport_cmd(&self, cmd: ViewportCommand) {
        self.write(|c| c.commands.push(cmd));
        self.request_repaint();
    }

    pub fn set_cursor_icon(&self, icon: CursorIcon) {
        self.write(|c| c.output.cursor_icon = icon);
    }

    pub fn copy_text(&self, text: String) {
        self.write(|c| {
            c.clipboard = text.clone();
            c.output.copied_text = text;
        });
    }

    pub(crate) fn clipboard(&self) -> String {
        self.read(|c| c.clipboard.clone())
    }

    pub fn open_url(&self, url: OpenUrl) {
        self.write(|c| c.output.open_url = Some(url));
    }

    pub fn pointer_hover_pos(&self) -> Option<Pos2> {
        self.input(|i| i.pointer.hover_pos())
    }

    pub fn pointer_latest_pos(&self) -> Option<Pos2> {
        self.input(|i| i.pointer.latest_pos())
    }

    pub fn pointer_interact_pos(&self) -> Option<Pos2> {
        self.input(|i| i.pointer.interact_pos())
    }

    pub fn is_pointer_over_area(&self) -> bool {
        self.read(|c| c.top_layer.is_some_and(|l| l.order != Order::Background))
    }

    pub fn wants_pointer_input(&self) -> bool {
        self.read(|c| c.hit.is_some() || c.memory.active.is_some())
    }

    pub fn wants_keyboard_input(&self) -> bool {
        self.read(|c| c.memory.focus.is_some())
    }

    pub fn is_using_pointer(&self) -> bool {
        self.read(|c| c.memory.active.is_some())
    }

    pub fn layer_painter(&self, layer: LayerId) -> Painter {
        Painter::new(self.clone(), layer, self.screen_rect())
    }

    pub fn debug_painter(&self) -> Painter {
        self.layer_painter(LayerId::debug())
    }

    pub fn move_to_top(&self, layer: LayerId) {
        self.write(|c| {
            c.memory.order.retain(|&l| l != layer);
            c.memory.order.push(layer);
        });
    }

    pub fn top_layer_id(&self) -> Option<LayerId> {
        self.read(|c| c.memory.order.last().copied())
    }

    pub fn load_texture(&self, name: impl Into<String>, image: ColorImage, _options: TextureOptions) -> TextureHandle {
        self.load_vise_texture(name, image.to_vise())
    }

    /// KosixOS: takes a vise image (ARGB words) as is, without a per-pixel
    /// conversion; meant for frames that change often (video, web pages).
    pub fn load_vise_texture(&self, name: impl Into<String>, image: vise::Image) -> TextureHandle {
        let size = [image.width as usize, image.height as usize];
        let id = self.write(|c| {
            c.next_texture += 1;
            let id = TextureId(c.next_texture);
            c.textures.insert(id, (Rc::new(image), 1));
            id
        });
        TextureHandle::new(self.clone(), id, size, name.into())
    }

    pub(crate) fn replace_texture(&self, id: TextureId, image: vise::Image) {
        self.write(|c| {
            if let Some(t) = c.textures.get_mut(&id) {
                t.0 = Rc::new(image);
            }
        });
        self.request_repaint();
    }

    pub(crate) fn retain_texture(&self, id: TextureId) {
        self.write(|c| {
            if let Some(t) = c.textures.get_mut(&id) {
                t.1 += 1;
            }
        });
    }

    pub(crate) fn release_texture(&self, id: TextureId) {
        if let Ok(mut c) = self.0.try_borrow_mut()
            && let Some(t) = c.textures.get_mut(&id) {
                t.1 -= 1;
                if t.1 == 0 {
                    c.textures.remove(&id);
                }
            }
    }

    pub fn texture(&self, id: TextureId) -> Option<Rc<vise::Image>> {
        self.read(|c| c.textures.get(&id).map(|t| t.0.clone()))
    }

    pub(crate) fn push_shape(&self, layer: LayerId, shape: ClippedShape) -> ShapeIdx {
        self.write(|c| {
            let v = c.layers.entry(layer).or_default();
            v.push(shape);
            ShapeIdx(layer, v.len() - 1)
        })
    }

    pub(crate) fn set_shape(&self, idx: ShapeIdx, shape: ClippedShape) {
        self.write(|c| {
            if let Some(s) = c.layers.get_mut(&idx.0).and_then(|v| v.get_mut(idx.1)) {
                *s = shape;
            }
        });
    }

    pub(crate) fn register_area(&self, layer: LayerId, rect: Rect) {
        self.write(|c| {
            c.area_rects.push((layer, rect));
            if layer.order != Order::Background && !c.memory.order.contains(&layer) {
                c.memory.order.push(layer);
            }
        });
    }

    pub(crate) fn close_menus(&self) {
        self.write(|c| c.close_menus = true);
    }

    pub(crate) fn request_scroll_to(&self, rect: Rect) {
        self.write(|c| c.scroll_target = Some(rect));
    }

    /// Takes the pending scroll request if it lies inside `content`.
    pub(crate) fn take_scroll_target_in(&self, content: Rect) -> Option<Rect> {
        self.write(|c| match c.scroll_target {
            Some(r) if content.expand(1.0).contains_rect(r) || content.intersects(r) => c.scroll_target.take(),
            _ => None,
        })
    }

    /// Whether a tooltip for `id` should be shown now; schedules a repaint while waiting.
    pub(crate) fn tooltip_due(&self, id: Id, hovered: bool) -> bool {
        const DELAY: f64 = 0.5;
        let (due, wait) = self.write(|c| {
            if !hovered || c.input.pointer.any_down() || c.tooltip_layer_used {
                if c.memory.hover_since.is_some_and(|h| h.0 == id) {
                    c.memory.hover_since = None;
                }
                return (false, None);
            }
            let now = c.input.time;
            let since = match c.memory.hover_since {
                Some((h, t)) if h == id => t,
                _ => {
                    c.memory.hover_since = Some((id, now));
                    now
                }
            };
            if now - since >= DELAY {
                c.tooltip_layer_used = true;
                (true, None)
            } else {
                (false, Some(DELAY - (now - since)))
            }
        });
        if let Some(w) = wait {
            self.request_repaint_after(Duration::from_secs_f64(w + 0.01));
        }
        due
    }

    pub fn animate_bool(&self, id: Id, value: bool) -> f32 {
        let t = self.style().animation_time;
        self.animate_bool_with_time(id, value, t)
    }

    pub fn animate_bool_responsive(&self, id: Id, value: bool) -> f32 {
        self.animate_bool(id, value)
    }

    pub fn animate_bool_with_time(&self, id: Id, target: bool, time: f32) -> f32 {
        let animations = self.style().visuals.animations;
        let goal = if target { 1.0 } else { 0.0 };
        let (v, moving) = self.write(|c| {
            let dt = c.input.stable_dt;
            let entry = c.memory.anims.entry(id).or_insert((goal, target));
            if !animations || time <= 0.0 {
                *entry = (goal, target);
                return (goal, false);
            }
            let step = dt / time;
            let v = if target { (entry.0 + step).min(1.0) } else { (entry.0 - step).max(0.0) };
            *entry = (v, target);
            (v, v != goal)
        });
        if moving {
            self.request_repaint();
        }
        v
    }

    pub fn animate_value_with_time(&self, id: Id, target: f32, time: f32) -> f32 {
        let animations = self.style().visuals.animations;
        let (v, moving) = self.write(|c| {
            let dt = c.input.stable_dt;
            let key = id.with("value");
            let entry = c.memory.anims.entry(key).or_insert((target, false));
            if !animations || time <= 0.0 || (entry.0 - target).abs() < 0.01 {
                *entry = (target, false);
                return (target, false);
            }
            let v = entry.0 + (target - entry.0) * (dt / time).min(1.0);
            entry.0 = v;
            (v, true)
        });
        if moving {
            self.request_repaint();
        }
        v
    }

    pub fn clear_animations(&self) {
        self.write(|c| c.memory.anims.clear());
    }

    pub(crate) fn interact(&self, layer: LayerId, clip: Rect, rect: Rect, id: Id, sense: Sense, enabled: bool, _in_menu: bool) -> Response {
        let interact_rect = rect.intersect(clip);
        self.write(|c| {
            if sense.interactive() || sense.focusable {
                c.widgets.push(WidgetRect { id, layer, rect: interact_rect, sense });
            }
            if sense.focusable && enabled {
                c.memory.focus_list_now.push(id);
            }
            let p = &c.input.pointer;
            let pos = p.latest_pos();
            let contains = pos.is_some_and(|p| interact_rect.contains(p));
            let layer_ok = c.top_layer == Some(layer);
            let blocked = c.memory.active.is_some_and(|a| a != id);
            let hit_ok = !sense.interactive() || c.hit.is_none_or(|h| h == id);
            let hovered = contains && layer_ok && !blocked && hit_ok;

            let mut r = Response {
                ctx: self.clone(),
                layer_id: layer,
                id,
                rect,
                interact_rect,
                sense,
                enabled,
                contains_pointer: contains && layer_ok,
                hovered,
                clicked: false,
                double_clicked: false,
                secondary_clicked: false,
                middle_clicked: false,
                is_pointer_button_down_on: false,
                dragged: false,
                drag_started: false,
                drag_stopped: false,
                interact_pointer_pos: None,
                changed: false,
            };
            if !enabled || !sense.interactive() {
                return r;
            }
            if hovered && p.primary_pressed() && c.memory.active.is_none() {
                c.memory.active = Some(id);
                c.memory.active_double = p.button_double_clicked(PointerButton::Primary);
                if c.memory.focus == Some(id) || sense.focusable {
                    c.focus_claimed |= c.memory.focus == Some(id);
                }
            }
            let active = c.memory.active == Some(id);
            if hovered && p.button_pressed(PointerButton::Secondary) {
                r.secondary_clicked = true;
                r.interact_pointer_pos = pos;
            }
            if hovered && p.button_pressed(PointerButton::Middle) {
                r.middle_clicked = true;
            }
            if active {
                r.interact_pointer_pos = pos;
                r.is_pointer_button_down_on = p.primary_down();
                let dragging = p.primary_down() && sense.drag && (!sense.click || p.moved_since_press());
                if dragging {
                    r.dragged = true;
                    if c.memory.dragging != Some(id) {
                        c.memory.dragging = Some(id);
                        r.drag_started = true;
                    }
                }
                if p.primary_released() {
                    if c.memory.dragging == Some(id) {
                        r.drag_stopped = true;
                    }
                    let moved = sense.drag && p.moved_since_press();
                    if sense.click && contains && !moved {
                        r.clicked = true;
                        r.double_clicked = c.memory.active_double;
                    }
                }
            }
            r
        })
    }

    pub(crate) fn claim_focus(&self) {
        self.write(|c| c.focus_claimed = true);
    }

    pub fn modifiers(&self) -> Modifiers {
        self.input(|i| i.modifiers)
    }
}
