use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use dpi::PhysicalSize;
use eframe::egui::CursorIcon;
use eframe::egui::vise;
use servo::{
    CreateNewWebViewRequest, Cursor, EventLoopWaker, InputEvent, KeyState, KeyboardEvent, LoadStatus, MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent, RenderingContext, Servo,
    ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate, WebViewId, WebViewPoint, WheelDelta, WheelEvent, WheelMode,
};
use servo::{Code, DeviceIntRect, DevicePoint, Key, Location, Modifiers};
use url::Url;

#[derive(Clone)]
struct Waker(Arc<AtomicBool>);

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        self.0.store(true, Ordering::Release);
    }
}

/// What pages asked for since the last [`Engine::pump`].
#[derive(Default)]
struct Delegate {
    frame: Cell<bool>,
    changed: Cell<bool>,
    popups: RefCell<Vec<(WebViewId, CreateNewWebViewRequest)>>,
    closed: RefCell<Vec<WebViewId>>,
    loaded: RefCell<Vec<WebView>>,
}

impl WebViewDelegate for Delegate {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.frame.set(true);
    }

    fn notify_url_changed(&self, _: WebView, _: Url) {
        self.changed.set(true);
    }

    fn notify_page_title_changed(&self, _: WebView, _: Option<String>) {
        self.changed.set(true);
    }

    fn notify_load_status_changed(&self, webview: WebView, status: LoadStatus) {
        self.changed.set(true);
        if status == LoadStatus::Complete {
            self.loaded.borrow_mut().push(webview);
        }
    }

    fn notify_cursor_changed(&self, _: WebView, _: Cursor) {
        self.changed.set(true);
    }

    fn notify_closed(&self, webview: WebView) {
        self.closed.borrow_mut().push(webview.id());
    }

    fn request_create_new(&self, parent: WebView, request: CreateNewWebViewRequest) {
        self.popups.borrow_mut().push((parent.id(), request));
    }
}

/// News from the engine for the browser window.
#[derive(Default)]
pub struct Events {
    pub frame: bool,
    pub changed: bool,
    /// New views opened by pages (`target=_blank`, `window.open`), with the opener.
    pub opened: Vec<(WebViewId, WebView)>,
    pub closed: Vec<WebViewId>,
    /// Pages that finished loading: (url, title).
    pub visited: Vec<(String, String)>,
}

pub fn title_of(view: &WebView) -> String {
    view.page_title().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| url_of(view))
}

pub fn url_of(view: &WebView) -> String {
    view.url().map(|u| u.to_string()).unwrap_or_default()
}

pub fn is_loading(view: &WebView) -> bool {
    view.load_status() != LoadStatus::Complete
}

pub struct Engine {
    servo: Servo,
    context: Rc<SoftwareRenderingContext>,
    delegate: Rc<Delegate>,
    woken: Arc<AtomicBool>,
    size: (u32, u32),
}

pub enum Pointer {
    Move(f32, f32),
    Down(f32, f32, MouseButton),
    Up(f32, f32, MouseButton),
    /// x, y, horizontal and vertical delta in pixels
    Scroll(f32, f32, f64, f64),
}

impl Engine {
    pub fn new(width: u32, height: u32) -> Result<Engine, String> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let size = PhysicalSize::new(width.max(1), height.max(1));
        let context = SoftwareRenderingContext::new(size).map_err(|e| format!("programowy kontekst GL: {e:?}"))?;
        let woken = Arc::new(AtomicBool::new(true));
        let servo = ServoBuilder::default().event_loop_waker(Box::new(Waker(woken.clone()))).build();
        Ok(Engine { servo, context: Rc::new(context), delegate: Rc::new(Delegate::default()), woken, size: (size.width, size.height) })
    }

    pub fn open(&self, url: &str) -> Option<WebView> {
        let url = Url::parse(url).ok()?;
        let view = WebViewBuilder::new(&self.servo, self.context.clone()).url(url).delegate(self.delegate.clone()).build();
        view.resize(PhysicalSize::new(self.size.0, self.size.1));
        Some(view)
    }

    /// Runs Servo's work queue and collects what happened since the last call.
    pub fn pump(&self) -> Events {
        if self.woken.swap(false, Ordering::AcqRel) {
            self.servo.spin_event_loop();
        }
        let d = &self.delegate;
        let context: Rc<dyn RenderingContext> = self.context.clone();
        let opened = d.popups.borrow_mut().drain(..).map(|(opener, request)| (opener, request.builder(context.clone()).delegate(d.clone()).build())).collect();
        let visited = d.loaded.borrow_mut().drain(..).map(|v| (url_of(&v), title_of(&v))).filter(|(url, _)| url.starts_with("http")).collect();
        Events { frame: d.frame.replace(false), changed: d.changed.replace(false), opened, closed: d.closed.borrow_mut().drain(..).collect(), visited }
    }

    /// Shows `active` and hides the other views: they share one rendering context.
    pub fn activate<'a>(&self, views: impl Iterator<Item = &'a WebView>, active: Option<WebViewId>) {
        for view in views {
            let on = Some(view.id()) == active;
            view.set_focused(on);
            if on { view.show() } else { view.hide() }
        }
    }

    pub fn resize<'a>(&mut self, views: impl Iterator<Item = &'a WebView>, width: u32, height: u32) {
        let size = (width.max(1), height.max(1));
        if size == self.size {
            return;
        }
        self.size = size;
        let physical = PhysicalSize::new(size.0, size.1);
        self.context.resize(physical);
        for view in views {
            view.resize(physical);
        }
    }

    /// Paints `view` and returns it as a vise image.
    pub fn capture(&self, view: &WebView) -> Option<vise::Image> {
        view.paint();
        let (w, h) = self.size;
        let rect = DeviceIntRect::from_size(servo::DeviceIntSize::new(w as i32, h as i32));
        let image = self.context.read_to_image(rect)?;
        let pixels = image.as_raw().chunks_exact(4).map(|p| 0xFF00_0000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect();
        Some(vise::Image { width: image.width() as i32, height: image.height() as i32, pixels })
    }

    pub fn pointer(&self, view: &WebView, event: Pointer) {
        let point = |x: f32, y: f32| WebViewPoint::Device(DevicePoint::new(x, y));
        let event = match event {
            Pointer::Move(x, y) => InputEvent::MouseMove(MouseMoveEvent::new(point(x, y))),
            Pointer::Down(x, y, b) => InputEvent::MouseButton(MouseButtonEvent::new(MouseButtonAction::Down, b, point(x, y))),
            Pointer::Up(x, y, b) => InputEvent::MouseButton(MouseButtonEvent::new(MouseButtonAction::Up, b, point(x, y))),
            Pointer::Scroll(x, y, dx, dy) => InputEvent::Wheel(WheelEvent::new(WheelDelta { x: dx, y: dy, z: 0.0, mode: WheelMode::DeltaPixel }, point(x, y), Modifiers::empty())),
        };
        view.notify_input_event(event);
    }

    pub fn key(&self, view: &WebView, key: Key, state: KeyState, modifiers: Modifiers, repeat: bool) {
        let event = KeyboardEvent::new_without_event(state, key, Code::Unidentified, Location::Standard, modifiers, repeat, false);
        view.notify_input_event(InputEvent::Keyboard(event));
    }

    pub fn cursor(view: &WebView) -> CursorIcon {
        match view.cursor() {
            Cursor::Pointer => CursorIcon::PointingHand,
            Cursor::Text | Cursor::VerticalText => CursorIcon::Text,
            _ => CursorIcon::Default,
        }
    }
}
