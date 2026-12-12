//! The window, keyboard, mouse and joystick through winit and gilrs, with no
//! `unsafe`.
//!
//! winit's event loop is driven from the engine's own frame loop:
//! [`pump`] runs `pump_app_events` with a zero timeout, which returns the
//! events waiting and nothing else, and hands back what they mean for
//! Quake as [`Event`]s with Quake's key numbers. The loop can be made once
//! per process, so it stays for good once the first window is wanted;
//! windows come and go with the video mode (vid_restart). A window can only
//! be made from inside a callback of the loop, so [`create_window`] asks
//! for one and pumps until the callback has made it.
//!
//! The key numbers are the ones the X11 code produced: printable keys are
//! their lower-case ASCII code (the key's meaning in the layout, with no
//! modifiers), keypad keys are by position.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::platform::pump_events::EventLoopExtPumpEvents;
use winit::platform::x11::EventLoopExtX11;
use winit::raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowAttributes, WindowId};

use q3types::*;

/// `in_noinput`: the windows made from now on take no input. They are not
/// activated, let pointer events through to what is behind them, and every
/// keyboard, mouse and close event they get is dropped (for a harness run
/// on a desktop somebody is using).
static IGNORE_INPUT: AtomicBool = AtomicBool::new(false);

pub fn set_ignore_input(on: bool) {
    IGNORE_INPUT.store(on, Ordering::Relaxed);
}

fn ignoring_input() -> bool {
    IGNORE_INPUT.load(Ordering::Relaxed)
}

/// What the engine has to hear about
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// a keyboard key, by Quake's key number
    Key {
        key: i32,
        down: bool,
    },
    /// a typed character, as Latin-1 (Quake's character set)
    Char(i32),
    /// a mouse button, by Quake's key number
    MouseButton {
        key: i32,
        down: bool,
    },
    /// relative mouse motion in pixels, while the window has the mouse
    MouseDelta(f32, f32),
    /// up (true) or down by one notch
    Wheel(bool),
    JoyAxis {
        axis: i32,
        value: i16,
    },
    JoyButton {
        index: i32,
        down: bool,
    },
    FocusLost,
    /// the window's close button
    Quit,
}

#[derive(Clone, Copy, Debug)]
pub struct WindowInfo {
    /// the display's refresh rate in Hz when the window is fullscreen at a
    /// mode of its own
    pub refresh_hz: Option<i32>,
}

struct Request {
    title: String,
    width: u32,
    height: u32,
    fullscreen: bool,
}

#[derive(Default)]
struct App {
    window: Option<Arc<Window>>,
    request: Option<Request>,
    created: Option<Result<WindowInfo, String>>,
    events: Vec<Event>,
    focused: bool,
    modifiers: ModifiersState,
}

impl App {
    fn make_window(&mut self, el: &ActiveEventLoop) {
        let Some(r) = self.request.take() else { return };
        let mut attrs = WindowAttributes::default()
            .with_title(r.title)
            .with_inner_size(PhysicalSize::new(r.width, r.height))
            .with_resizable(false)
            .with_active(!ignoring_input());
        let mut refresh_hz = None;
        if r.fullscreen {
            let monitor = el.primary_monitor().or_else(|| el.available_monitors().next());
            // the display mode closest to the video mode, the highest
            // refresh rate of those; an exact size changes the display's mode
            // (X11), else the window covers the desktop
            let mode = monitor.as_ref().and_then(|m| {
                m.video_modes()
                    .filter(|v| v.size() == PhysicalSize::new(r.width, r.height))
                    .max_by_key(|v| v.refresh_rate_millihertz())
            });
            match mode {
                Some(m) => {
                    refresh_hz = Some((m.refresh_rate_millihertz() as f32 / 1000.0) as i32);
                    attrs = attrs.with_fullscreen(Some(Fullscreen::Exclusive(m)));
                }
                None => attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(monitor))),
            }
        }
        self.created = Some(match el.create_window(attrs) {
            Ok(w) => {
                if ignoring_input() {
                    // pointer events fall through to the window behind; a
                    // window system that cannot do that is left with the
                    // events dropped below
                    let _ = w.set_cursor_hittest(false);
                }
                self.window = Some(Arc::new(w));
                self.focused = false;
                Ok(WindowInfo { refresh_hz })
            }
            Err(e) => Err(e.to_string()),
        });
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.make_window(el);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.make_window(el);
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.window.as_ref().map(|w| w.id()) != Some(id) {
            return;
        }
        if ignoring_input() {
            return;
        }
        match event {
            WindowEvent::CloseRequested => self.events.push(Event::Quit),
            WindowEvent::Focused(f) => {
                self.focused = f;
                if !f {
                    self.events.push(Event::FocusLost);
                }
            }
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::KeyboardInput { event, .. } => {
                let down = event.state == ElementState::Pressed;
                let plain = event.key_without_modifiers();
                let key = translate_key(&event.physical_key, &plain);
                if key != 0 {
                    self.events.push(Event::Key { key, down });
                }
                if !down {
                    return;
                }
                // The console's line editing takes some control characters
                // as typed characters, which X11 produced from the key
                // press: backspace and ctrl-letter (ctrl-v pastes, ctrl-a/e
                // move, ctrl-h deletes...).
                if key == K_BACKSPACE as i32 {
                    self.events.push(Event::Char(8));
                } else if self.modifiers.control_key() && (b'a' as i32..=b'z' as i32).contains(&key) {
                    self.events.push(Event::Char(key - b'a' as i32 + 1));
                }
                if let Some(text) = &event.text {
                    for c in text.chars() {
                        // Latin-1 only; no control characters
                        let c = c as u32;
                        if (0x20..0x100).contains(&c) && c != 0x7f {
                            self.events.push(Event::Char(c as i32));
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let key = match button {
                    MouseButton::Left => K_MOUSE1,
                    MouseButton::Right => K_MOUSE2,
                    MouseButton::Middle => K_MOUSE3,
                    MouseButton::Back => K_MOUSE4,
                    MouseButton::Forward => K_MOUSE5,
                    MouseButton::Other(_) => return,
                } as i32;
                self.events.push(Event::MouseButton { key, down: state == ElementState::Pressed });
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if y > 0.0 {
                    self.events.push(Event::Wheel(true));
                } else if y < 0.0 {
                    self.events.push(Event::Wheel(false));
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if self.focused && !ignoring_input() {
                self.events.push(Event::MouseDelta(dx as f32, dy as f32));
            }
        }
    }
}

/// Quake's key number for a key: its meaning in the layout without
/// modifiers, except the keypad's, which are by position. 0: Quake has no
/// such key.
fn translate_key(physical: &PhysicalKey, logical: &Key) -> i32 {
    if let PhysicalKey::Code(code) = physical {
        let k = match code {
            KeyCode::Numpad7 => K_KP_HOME,
            KeyCode::Numpad8 => K_KP_UPARROW,
            KeyCode::Numpad9 => K_KP_PGUP,
            KeyCode::Numpad4 => K_KP_LEFTARROW,
            KeyCode::Numpad5 => K_KP_5,
            KeyCode::Numpad6 => K_KP_RIGHTARROW,
            KeyCode::Numpad1 => K_KP_END,
            KeyCode::Numpad2 => K_KP_DOWNARROW,
            KeyCode::Numpad3 => K_KP_PGDN,
            KeyCode::NumpadEnter => K_KP_ENTER,
            KeyCode::Numpad0 => K_KP_INS,
            KeyCode::NumpadDecimal => K_KP_DEL,
            KeyCode::NumpadDivide => K_KP_SLASH,
            KeyCode::NumpadSubtract => K_KP_MINUS,
            KeyCode::NumpadAdd => K_KP_PLUS,
            KeyCode::NumLock => K_KP_NUMLOCK,
            KeyCode::NumpadMultiply => K_KP_STAR,
            KeyCode::NumpadEqual => K_KP_EQUALS,
            _ => 0,
        };
        if k != 0 {
            return k as i32;
        }
    }
    match logical {
        Key::Character(s) => {
            let mut cs = s.chars();
            match (cs.next(), cs.next()) {
                // printable ASCII, lower case
                (Some(c), None) if (' '..'\u{7f}').contains(&c) => c.to_ascii_lowercase() as i32,
                _ => 0,
            }
        }
        Key::Named(n) => match n {
            NamedKey::Space => ' ' as i32,
            NamedKey::Tab => K_TAB as i32,
            NamedKey::Enter => K_ENTER as i32,
            NamedKey::Escape => K_ESCAPE as i32,
            NamedKey::Backspace => K_BACKSPACE as i32,
            NamedKey::CapsLock => K_CAPSLOCK as i32,
            NamedKey::Power => K_POWER as i32,
            NamedKey::Pause => K_PAUSE as i32,
            NamedKey::ArrowUp => K_UPARROW as i32,
            NamedKey::ArrowDown => K_DOWNARROW as i32,
            NamedKey::ArrowLeft => K_LEFTARROW as i32,
            NamedKey::ArrowRight => K_RIGHTARROW as i32,
            NamedKey::Alt | NamedKey::AltGraph => K_ALT as i32,
            NamedKey::Control => K_CTRL as i32,
            NamedKey::Shift => K_SHIFT as i32,
            NamedKey::Super | NamedKey::Meta => K_COMMAND as i32,
            NamedKey::Insert => K_INS as i32,
            NamedKey::Delete => K_DEL as i32,
            NamedKey::PageDown => K_PGDN as i32,
            NamedKey::PageUp => K_PGUP as i32,
            NamedKey::Home => K_HOME as i32,
            NamedKey::End => K_END as i32,
            NamedKey::F1 => K_F1 as i32,
            NamedKey::F2 => K_F2 as i32,
            NamedKey::F3 => K_F3 as i32,
            NamedKey::F4 => K_F4 as i32,
            NamedKey::F5 => K_F5 as i32,
            NamedKey::F6 => K_F6 as i32,
            NamedKey::F7 => K_F7 as i32,
            NamedKey::F8 => K_F8 as i32,
            NamedKey::F9 => K_F9 as i32,
            NamedKey::F10 => K_F10 as i32,
            NamedKey::F11 => K_F11 as i32,
            NamedKey::F12 => K_F12 as i32,
            NamedKey::F13 => K_F13 as i32,
            NamedKey::F14 => K_F14 as i32,
            NamedKey::F15 => K_F15 as i32,
            _ => 0,
        },
        _ => 0,
    }
}

// ---- the joystick --------------------------------------------------------------

/// gilrs's buttons in the order Quake's K_JOY1.. take them
fn joy_button(b: gilrs::Button) -> Option<i32> {
    use gilrs::Button::*;
    Some(match b {
        South => 0,
        East => 1,
        West => 2,
        North => 3,
        LeftTrigger => 4,
        RightTrigger => 5,
        Select => 6,
        Start => 7,
        Mode => 8,
        LeftThumb => 9,
        RightThumb => 10,
        DPadUp => 11,
        DPadDown => 12,
        DPadLeft => 13,
        DPadRight => 14,
        LeftTrigger2 => 15,
        RightTrigger2 => 16,
        C => 17,
        Z => 18,
        Unknown => return None,
    })
}

/// gilrs's axes as Quake's joystick axis numbers (the first six). Up is
/// negative, as a raw joystick reports it and cl_input expects.
fn joy_axis(a: gilrs::Axis, v: f32) -> Option<(i32, f32)> {
    use gilrs::Axis::*;
    Some(match a {
        LeftStickX => (0, v),
        LeftStickY => (1, -v),
        LeftZ => (2, v),
        RightStickX => (3, v),
        RightStickY => (4, -v),
        RightZ => (5, v),
        _ => return None,
    })
}

// ---- the process's video state ---------------------------------------------------

struct Video {
    event_loop: EventLoop<()>,
    app: App,
    gilrs: Option<gilrs::Gilrs>,
}

thread_local! {
    static VIDEO: RefCell<Option<Video>> = const { RefCell::new(None) };
}

/// SDL_InitSubSystem(SDL_INIT_VIDEO): the event loop, once for the process.
pub fn init_video() -> Result<(), String> {
    VIDEO.with(|v| {
        let mut v = v.borrow_mut();
        if v.is_none() {
            let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
            *v = Some(Video { event_loop, app: App::default(), gilrs: None });
        }
        Ok(())
    })
}


/// "x11" or "wayland", the window system the loop is on
pub fn video_driver() -> &'static str {
    VIDEO.with(|v| match v.borrow().as_ref() {
        Some(v) if v.event_loop.is_x11() => "x11",
        Some(_) => "wayland",
        None => "none",
    })
}

fn pump_loop(v: &mut Video) {
    // a zero timeout: the events waiting, and back
    let _ = v.event_loop.pump_app_events(Some(Duration::ZERO), &mut v.app);
}

/// A window of the given size, shown. Replaces the one there is.
pub fn create_window(title: &str, width: i32, height: i32, fullscreen: bool) -> Result<WindowInfo, String> {
    init_video()?;
    VIDEO.with(|v| {
        let mut v = v.borrow_mut();
        let v = v.as_mut().unwrap();
        v.app.window = None;
        v.app.created = None;
        v.app.request = Some(Request {
            title: title.to_string(),
            width: width.max(1) as u32,
            height: height.max(1) as u32,
            fullscreen,
        });
        let start = Instant::now();
        while v.app.created.is_none() && start.elapsed() < Duration::from_secs(5) {
            pump_loop(v);
        }
        let r = v.app.created.take().unwrap_or_else(|| Err("the window system did not make the window".into()));
        v.app.request = None;
        if r.is_ok() {
            // let the window system map it and send its first configure
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(50) {
                pump_loop(v);
            }
            v.app.events.clear();
        }
        r
    })
}

/// The window, for the renderer's surface
pub fn window() -> Option<Arc<Window>> {
    VIDEO.with(|v| v.borrow().as_ref().and_then(|v| v.app.window.clone()))
}

pub fn has_window() -> bool {
    window().is_some()
}

/// SDL_DestroyWindow
pub fn destroy_window() {
    VIDEO.with(|v| {
        if let Some(v) = v.borrow_mut().as_mut() {
            v.app.window = None;
            pump_loop(v);
            v.app.events.clear();
        }
    });
}

/// Whether the window has the keyboard focus
pub fn has_focus() -> bool {
    VIDEO.with(|v| v.borrow().as_ref().is_some_and(|v| v.app.window.is_some() && v.app.focused))
}

/// SDL_SetWindowRelativeMouseMode: the pointer hidden and held in the
/// window, motion reported as it comes
pub fn set_relative_mouse(on: bool) {
    if let Some(w) = window() {
        if on {
            // Wayland locks the pointer, X11 can only confine it
            if w.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = w.set_cursor_grab(CursorGrabMode::Confined);
            }
            w.set_cursor_visible(false);
        } else {
            let _ = w.set_cursor_grab(CursorGrabMode::None);
            w.set_cursor_visible(true);
        }
    }
}

/// The joystick, when `on`: its name, or None for none found
pub fn open_joystick(on: bool) -> Result<Option<String>, String> {
    VIDEO.with(|v| {
        let mut v = v.borrow_mut();
        let Some(v) = v.as_mut() else { return Ok(None) };
        if !on {
            v.gilrs = None;
            return Ok(None);
        }
        let g = gilrs::Gilrs::new().map_err(|e| e.to_string())?;
        let name = g.gamepads().next().map(|(_, p)| p.name().to_string());
        v.gilrs = Some(g);
        Ok(name)
    })
}

/// Sys_SendKeyEvents: pump the window system and return what happened
pub fn pump() -> Vec<Event> {
    VIDEO.with(|v| {
        let mut v = v.borrow_mut();
        let Some(v) = v.as_mut() else { return Vec::new() };
        pump_loop(v);
        let mut events = std::mem::take(&mut v.app.events);
        if let Some(g) = v.gilrs.as_mut() {
            use gilrs::EventType::*;
            while let Some(e) = g.next_event() {
                match e.event {
                    ButtonPressed(b, _) | ButtonReleased(b, _) => {
                        if let Some(index) = joy_button(b) {
                            events.push(Event::JoyButton { index, down: matches!(e.event, ButtonPressed(..)) });
                        }
                    }
                    AxisChanged(a, value, _) => {
                        if let Some((axis, v)) = joy_axis(a, value) {
                            events.push(Event::JoyAxis { axis, value: (v.clamp(-1.0, 1.0) * 32767.0) as i16 });
                        }
                    }
                    _ => {}
                }
            }
        }
        events
    })
}

/// SDL_QuitSubSystem(SDL_INIT_VIDEO): the window goes, the loop stays
pub fn quit_video() {
    destroy_window();
}

/// The window as q3vk makes its surface from it
pub struct SurfaceWindow(pub Arc<Window>);

impl HasWindowHandle for SurfaceWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl HasDisplayHandle for SurfaceWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.0.display_handle()
    }
}

impl q3vk::Window for SurfaceWindow {
    fn inner_size(&self) -> (u32, u32) {
        let s = self.0.inner_size();
        (s.width, s.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, logical: Key) -> i32 {
        translate_key(&PhysicalKey::Code(code), &logical)
    }

    /// The key numbers the X11 code produced
    #[test]
    fn key_numbers() {
        // printable keys are their lower-case ASCII code, whatever the shift
        assert_eq!(key(KeyCode::KeyA, Key::Character("a".into())), 'a' as i32);
        assert_eq!(key(KeyCode::KeyA, Key::Character("A".into())), 'a' as i32);
        assert_eq!(key(KeyCode::Backquote, Key::Character("`".into())), '`' as i32);
        assert_eq!(key(KeyCode::Space, Key::Named(NamedKey::Space)), ' ' as i32);
        assert_eq!(key(KeyCode::Escape, Key::Named(NamedKey::Escape)), K_ESCAPE as i32);
        assert_eq!(key(KeyCode::Enter, Key::Named(NamedKey::Enter)), K_ENTER as i32);
        assert_eq!(key(KeyCode::ShiftRight, Key::Named(NamedKey::Shift)), K_SHIFT as i32);
        assert_eq!(key(KeyCode::AltRight, Key::Named(NamedKey::AltGraph)), K_ALT as i32);
        assert_eq!(key(KeyCode::ArrowUp, Key::Named(NamedKey::ArrowUp)), K_UPARROW as i32);
        assert_eq!(key(KeyCode::F12, Key::Named(NamedKey::F12)), K_F12 as i32);
        // the keypad is by position, not by what it types
        assert_eq!(key(KeyCode::Numpad7, Key::Character("7".into())), K_KP_HOME as i32);
        assert_eq!(key(KeyCode::NumpadEnter, Key::Named(NamedKey::Enter)), K_KP_ENTER as i32);
        // keys Quake does not have
        assert_eq!(key(KeyCode::KeyE, Key::Character("\u{e9}".into())), 0);
        assert_eq!(key(KeyCode::F20, Key::Named(NamedKey::F20)), 0);
    }
}
