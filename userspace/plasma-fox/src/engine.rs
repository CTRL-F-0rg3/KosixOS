use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use dpi::PhysicalSize;
use servo::{
    Cursor, EventLoopWaker, InputEvent, KeyState, KeyboardEvent, LoadStatus, MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent, RenderingContext, Servo, ServoBuilder,
    SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate, WebViewPoint, WheelDelta, WheelEvent, WheelMode,
};
use servo::{DeviceIntRect, DevicePoint, Key, Modifiers};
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

#[derive(Default)]
struct Delegate {
    frame: Cell<bool>,
}

impl WebViewDelegate for Delegate {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.frame.set(true);
    }
}

pub struct Tab {
    pub view: WebView,
}

impl Tab {
    pub fn title(&self) -> String {
        self.view.page_title().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| self.url())
    }

    pub fn url(&self) -> String {
        self.view.url().map(|u| u.to_string()).unwrap_or_default()
    }

    pub fn loading(&self) -> bool {
        self.view.load_status() != LoadStatus::Complete
    }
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
    Down(f32, f32, u8),
    Up(f32, f32, u8),
    Scroll(f32, f32, f64),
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

    pub fn open(&self, url: &str) -> Option<Tab> {
        let url = Url::parse(url).ok()?;
        let view = WebViewBuilder::new(&self.servo, self.context.clone()).url(url).delegate(self.delegate.clone()).build();
        Some(Tab { view })
    }

    /// Runs Servo's work queue; true when a new frame should be shown.
    pub fn pump(&self) -> bool {
        if self.woken.swap(false, Ordering::AcqRel) {
            self.servo.spin_event_loop();
        }
        self.delegate.frame.replace(false)
    }

    pub fn resize(&mut self, tabs: &[Tab], width: u32, height: u32) {
        let size = (width.max(1), height.max(1));
        if size == self.size {
            return;
        }
        self.size = size;
        let physical = PhysicalSize::new(size.0, size.1);
        self.context.resize(physical);
        for tab in tabs {
            tab.view.resize(physical);
        }
    }

    /// Paints `tab` and copies the result as 0xAARRGGBB pixels.
    pub fn capture(&self, tab: &Tab, out: &mut Vec<u32>) -> (u32, u32) {
        tab.view.paint();
        let (w, h) = self.size;
        let rect = DeviceIntRect::from_size(servo::DeviceIntSize::new(w as i32, h as i32));
        let Some(image) = self.context.read_to_image(rect) else { return (0, 0) };
        out.clear();
        out.extend(image.as_raw().chunks_exact(4).map(|p| 0xFF00_0000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32));
        (image.width(), image.height())
    }

    pub fn pointer(&self, tab: &Tab, event: Pointer) {
        let point = |x: f32, y: f32| WebViewPoint::Device(DevicePoint::new(x, y));
        let button = |b: u8| match b {
            1 => MouseButton::Secondary,
            2 => MouseButton::Auxiliary,
            _ => MouseButton::Primary,
        };
        let event = match event {
            Pointer::Move(x, y) => InputEvent::MouseMove(MouseMoveEvent::new(point(x, y))),
            Pointer::Down(x, y, b) => InputEvent::MouseButton(MouseButtonEvent::new(MouseButtonAction::Down, button(b), point(x, y))),
            Pointer::Up(x, y, b) => InputEvent::MouseButton(MouseButtonEvent::new(MouseButtonAction::Up, button(b), point(x, y))),
            Pointer::Scroll(x, y, dy) => InputEvent::Wheel(WheelEvent::new(WheelDelta { x: 0.0, y: dy, z: 0.0, mode: WheelMode::DeltaPixel }, point(x, y), Modifiers::empty())),
        };
        tab.view.notify_input_event(event);
    }

    pub fn key(&self, tab: &Tab, key: Key) {
        tab.view.notify_input_event(InputEvent::Keyboard(KeyboardEvent::from_state_and_key(KeyState::Down, key.clone())));
        tab.view.notify_input_event(InputEvent::Keyboard(KeyboardEvent::from_state_and_key(KeyState::Up, key)));
    }

    pub fn cursor(tab: &Tab) -> u64 {
        match tab.view.cursor() {
            Cursor::Pointer => sys_app::wire::CURSOR_HAND,
            Cursor::Text | Cursor::VerticalText => sys_app::wire::CURSOR_TEXT,
            _ => sys_app::wire::CURSOR_ARROW,
        }
    }
}
