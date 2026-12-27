// SPDX-License-Identifier: MIT

use std::cell::{Cell, Ref, RefCell};
use std::ffi::CString;
use std::os::unix::io::{AsRawFd, FromRawFd, IntoRawFd, RawFd};
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{mem, ptr, slice};

use crate::color::Color;
use crate::renderer::Renderer;
use crate::MediaKind;
use crate::Mode;
use crate::WindowDragKind;
use crate::WindowFlag;
use crate::{event::*, SurfaceFlag};
use crate::{DragAction, WindowFlags};

static SDL_USAGES: AtomicUsize = AtomicUsize::new(0);
/// SDL2 Context
static mut SDL_CTX: *mut sdl2::Sdl = ptr::null_mut();
/// Video Context
static mut VIDEO_CTX: *mut sdl2::VideoSubsystem = ptr::null_mut();
/// Event Pump
static mut EVENT_PUMP: *mut sdl2::EventPump = ptr::null_mut();

//Call this when the CTX needs to be used is created
#[inline]
unsafe fn init() {
    if SDL_USAGES.fetch_add(1, Ordering::Relaxed) == 0 {
        SDL_CTX = Box::into_raw(Box::new(sdl2::init().unwrap()));
        VIDEO_CTX = Box::into_raw(Box::new((*SDL_CTX).video().unwrap()));
        EVENT_PUMP = Box::into_raw(Box::new((*SDL_CTX).event_pump().unwrap()));
    }
}

// Call this when drop the sdl2 CTX.
#[inline]
unsafe fn cleanup() {
    if SDL_USAGES.fetch_sub(1, Ordering::Relaxed) == 0 {
        return;
    }

    drop(Box::from_raw(SDL_CTX));
    drop(Box::from_raw(VIDEO_CTX));
    drop(Box::from_raw(EVENT_PUMP));
}

/// Return the (width, height) of the display in pixels
pub fn get_display_size() -> Result<(u32, u32), String> {
    unsafe { init() };
    unsafe { &*VIDEO_CTX }
        .display_bounds(0)
        .map(|rect| (rect.width(), rect.height()))
}

/// A window
#[allow(dead_code)]
pub struct Window {
    /// The x coordinate of the window
    x: i32,
    /// The y coordinate of the window
    y: i32,
    /// The width of the window
    w: u32,
    /// The height of the window
    h: u32,
    /// The title of the window
    t: String,
    /// True if the window should not wait for events
    window_async: bool,
    /// Drawing mode
    mode: Cell<Mode>,
    /// The inner renderer
    inner: sdl2::render::WindowCanvas,
    /// Mouse in relative mode
    mouse_relative: bool,
    /// Content of the last drop (file | text) operation
    drop_content: RefCell<Option<(MediaKind, String)>>,
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            cleanup();
        }
    }
}

impl AsRawFd for Window {
    fn as_raw_fd(&self) -> RawFd {
        unimplemented!()
    }
}

impl FromRawFd for Window {
    unsafe fn from_raw_fd(_fd: RawFd) -> Window {
        unimplemented!()
    }
}

impl IntoRawFd for Window {
    fn into_raw_fd(self) -> RawFd {
        unimplemented!()
    }
}

impl Renderer for Window {
    /// Get width
    fn width(&self) -> u32 {
        self.w
    }

    /// Get height
    fn height(&self) -> u32 {
        self.h
    }

    /// Access pixel buffer
    fn data(&self) -> &[Color] {
        let window = self.inner.window();
        let surface = window.surface(unsafe { &*EVENT_PUMP }).unwrap();
        let bytes = surface.without_lock().unwrap();
        unsafe {
            slice::from_raw_parts(
                bytes.as_ptr() as *const Color,
                bytes.len() / mem::size_of::<Color>(),
            )
        }
    }

    /// Access pixel buffer mutably
    fn data_mut(&mut self) -> &mut [Color] {
        let window = self.inner.window_mut();
        let mut surface = window.surface(unsafe { &*EVENT_PUMP }).unwrap();
        let bytes = surface.without_lock_mut().unwrap();
        unsafe {
            slice::from_raw_parts_mut(
                bytes.as_mut_ptr() as *mut Color,
                bytes.len() / mem::size_of::<Color>(),
            )
        }
    }

    /// Update the window buffer
    fn sync(&mut self) -> bool {
        self.inner.present();
        true
    }

    /// Update the window buffer
    fn update(&mut self) -> bool {
        let window = self.inner.window_mut();
        let surface = window.surface(unsafe { &*EVENT_PUMP }).unwrap();
        surface.update_window().is_ok()
    }

    /// Update the window buffer
    fn update_rects(&mut self, rects: &[(i32, i32, u32, u32)]) -> bool {
        let window = self.inner.window_mut();
        let surface = window.surface(unsafe { &*EVENT_PUMP }).unwrap();
        surface
            .update_window_rects(
                &rects
                    .iter()
                    .cloned()
                    .map(|(x, y, w, h)| sdl2::rect::Rect::new(x, y, w, h))
                    .collect::<Vec<_>>()[..],
            )
            .is_ok()
    }

    /// Set/get mode
    fn mode(&self) -> &Cell<Mode> {
        &self.mode
    }
}

impl Window {
    /// Create a new window
    pub fn new(x: i32, y: i32, w: u32, h: u32, title: &str) -> Option<Self> {
        Window::new_flags(x, y, w, h, title, WindowFlags::default())
    }

    /// Create a new window with flags
    pub fn new_flags<F: Into<WindowFlags>>(
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        title: &str,
        flags: F,
    ) -> Option<Self> {
        //Insure that init has been called
        unsafe { init() };

        let flags = flags.into();
        let window_async = flags.contains(WindowFlag::Async);
        //TODO: Use z-order
        let _back = flags.contains(WindowFlag::Back);
        let front = flags.contains(WindowFlag::Front);
        let borderless = flags.contains(WindowFlag::Borderless);
        let resizable = flags.contains(WindowFlag::Resizable);
        let maximized = flags.contains(WindowFlag::Maximized);
        let fullscreen = flags.contains(WindowFlag::Fullscreen);
        let hidden = flags.contains(WindowFlag::Hidden);
        //TODO: Transparent
        let _transparent = flags.contains(WindowFlag::Transparent);
        //TODO: Scalable
        let _scalable = flags.contains(WindowFlag::Scalable);
        //TODO: Hide exit button
        let _unclosable = flags.contains(WindowFlag::Unclosable);

        let mut builder = unsafe { &*VIDEO_CTX }.window(title, w, h);

        {
            builder.allow_highdpi();
        }

        if borderless {
            builder.borderless();
        }

        if resizable {
            builder.resizable();
        }

        if hidden {
            builder.hidden();
        }

        if fullscreen {
            builder.fullscreen();
        } else if maximized {
            builder.maximized();
        }

        if front {
            builder.always_on_top();
        }

        if x >= 0 || y >= 0 {
            builder.position(x, y);
        }

        match builder.build() {
            Ok(window) => Some(Window {
                x,
                y,
                w,
                h,
                t: title.to_string(),
                window_async,
                mode: Cell::new(Mode::Blend),
                inner: window.into_canvas().software().build().unwrap(),
                mouse_relative: false,
                drop_content: RefCell::new(None),
            }),
            Err(_) => None,
        }
    }

    fn sdl(&self) -> &mut sdl2::Sdl {
        unsafe { &mut *SDL_CTX }
    }

    fn video(&self) -> &mut sdl2::VideoSubsystem {
        unsafe { &mut *VIDEO_CTX }
    }

    pub fn event_sender(&self) -> sdl2::event::EventSender {
        self.sdl().event().unwrap().event_sender()
    }

    pub fn clipboard(&self) -> Option<(MediaKind, String)> {
        self.video()
            .clipboard()
            .clipboard_text()
            .ok()
            .map(|s| (MediaKind::Text, s))
    }

    pub fn clipboard_c(&self) -> Option<(MediaKind, CString)> {
        self.clipboard()
            .and_then(|(k, s)| Some((k, CString::new(s).ok()?)))
    }

    pub fn set_clipboard(&mut self, text: &str, _kind: MediaKind) -> bool {
        self.video().clipboard().set_clipboard_text(text).is_ok()
    }

    pub fn push_drag_content(&self, _content: &str, _kind: MediaKind) -> bool {
        // SDL2 crate does not support dragging
        false
    }

    pub fn peek_drop_content(&self) -> Ref<'_, Option<(MediaKind, String)>> {
        self.drop_content.borrow()
    }

    pub fn peek_drop_content_c(&self) -> Option<(MediaKind, CString)> {
        self.drop_content
            .borrow()
            .as_ref()
            .and_then(|(k, s)| Some((*k, CString::from_str(s.as_str()).ok()?)))
    }

    pub fn pop_drop_content(&self) -> bool {
        self.drop_content.borrow_mut().take().is_some()
    }

    pub fn set_drop_accept(&mut self, _accept: bool) -> bool {
        // SDL2 crate does not support dragging
        false
    }

    pub fn sync_path(&mut self) {
        let window = self.inner.window();
        let pos = window.position();
        let size = window.size();
        let title = window.title();
        self.x = pos.0;
        self.y = pos.1;
        self.w = size.0;
        self.h = size.1;
        self.t = title.to_string();
    }

    /// Get x
    // TODO: Sync with window movements
    pub fn x(&self) -> i32 {
        self.x
    }

    /// Get y
    // TODO: Sync with window movements
    pub fn y(&self) -> i32 {
        self.y
    }

    /// Get title
    pub fn title(&self) -> String {
        self.t.clone()
    }

    /// Get async
    pub fn is_async(&self) -> bool {
        self.window_async
    }

    /// Set async
    pub fn set_async(&mut self, is_async: bool) {
        self.window_async = is_async;
    }

    /// Set window flag
    pub fn set_flag(&mut self, flag: WindowFlag, value: bool) {
        match flag {
            WindowFlag::Async => self.set_async(value),
            WindowFlag::Back => {}
            WindowFlag::Front => self.inner.window_mut().set_always_on_top(value),
            WindowFlag::Hidden => {
                if value {
                    self.inner.window_mut().hide()
                } else {
                    self.inner.window_mut().show()
                }
            }
            WindowFlag::Borderless => self.inner.window_mut().set_bordered(!value),
            WindowFlag::Maximized => {
                if value {
                    self.inner.window_mut().maximize()
                } else {
                    self.inner.window_mut().restore()
                }
            }
            WindowFlag::Fullscreen => {
                let _ = if value {
                    self.inner
                        .window_mut()
                        .set_fullscreen(sdl2::video::FullscreenType::True)
                } else {
                    self.inner
                        .window_mut()
                        .set_fullscreen(sdl2::video::FullscreenType::Off)
                };
            }
            WindowFlag::Resizable => {
                self.inner.window_mut().set_resizable(value);
            }
            WindowFlag::Scalable => {}
            WindowFlag::Transparent => {}
            WindowFlag::Unclosable => {}
            WindowFlag::Unmovable => {}
        }
    }

    /// Set cursor visibility
    pub fn set_mouse_cursor(&mut self, visible: bool) {
        self.sdl().mouse().show_cursor(visible);
    }

    /// Set mouse grabbing
    pub fn set_mouse_grab(&mut self, grab: bool) {
        self.sdl().mouse().capture(grab);
    }

    /// Set window dragging
    pub fn set_window_drag(&mut self, _kind: WindowDragKind) {
        // TODO: SDL_SetWindowHitTest only accept callback
    }

    /// Set mouse relative mode
    pub fn set_mouse_relative(&mut self, relative: bool) {
        unsafe { &mut *SDL_CTX }
            .mouse()
            .set_relative_mouse_mode(relative);
        self.mouse_relative = relative;
    }

    /// Set position
    pub fn set_pos(&mut self, x: i32, y: i32) {
        self.inner.window_mut().set_position(
            sdl2::video::WindowPos::Positioned(x),
            sdl2::video::WindowPos::Positioned(y),
        );
        self.sync_path();
    }

    /// Set size
    pub fn set_size(&mut self, width: u32, height: u32) {
        let _ = self.inner.window_mut().set_size(width, height);
        self.sync_path();
    }

    /// Set title
    pub fn set_title(&mut self, title: &str) {
        let _ = self.inner.window_mut().set_title(title);
        self.sync_path();
    }

    fn convert_scancode(
        &self,
        scancode_option: Option<sdl2::keyboard::Scancode>,
        shift: bool,
    ) -> Option<(char, u8)> {
        if let Some(scancode) = scancode_option {
            match scancode {
                sdl2::keyboard::Scancode::A => Some((if shift { 'A' } else { 'a' }, K_A)),
                sdl2::keyboard::Scancode::B => Some((if shift { 'B' } else { 'b' }, K_B)),
                sdl2::keyboard::Scancode::C => Some((if shift { 'C' } else { 'c' }, K_C)),
                sdl2::keyboard::Scancode::D => Some((if shift { 'D' } else { 'd' }, K_D)),
                sdl2::keyboard::Scancode::E => Some((if shift { 'E' } else { 'e' }, K_E)),
                sdl2::keyboard::Scancode::F => Some((if shift { 'F' } else { 'f' }, K_F)),
                sdl2::keyboard::Scancode::G => Some((if shift { 'G' } else { 'g' }, K_G)),
                sdl2::keyboard::Scancode::H => Some((if shift { 'H' } else { 'h' }, K_H)),
                sdl2::keyboard::Scancode::I => Some((if shift { 'I' } else { 'i' }, K_I)),
                sdl2::keyboard::Scancode::J => Some((if shift { 'J' } else { 'j' }, K_J)),
                sdl2::keyboard::Scancode::K => Some((if shift { 'K' } else { 'k' }, K_K)),
                sdl2::keyboard::Scancode::L => Some((if shift { 'L' } else { 'l' }, K_L)),
                sdl2::keyboard::Scancode::M => Some((if shift { 'M' } else { 'm' }, K_M)),
                sdl2::keyboard::Scancode::N => Some((if shift { 'N' } else { 'n' }, K_N)),
                sdl2::keyboard::Scancode::O => Some((if shift { 'O' } else { 'o' }, K_O)),
                sdl2::keyboard::Scancode::P => Some((if shift { 'P' } else { 'p' }, K_P)),
                sdl2::keyboard::Scancode::Q => Some((if shift { 'Q' } else { 'q' }, K_Q)),
                sdl2::keyboard::Scancode::R => Some((if shift { 'R' } else { 'r' }, K_R)),
                sdl2::keyboard::Scancode::S => Some((if shift { 'S' } else { 's' }, K_S)),
                sdl2::keyboard::Scancode::T => Some((if shift { 'T' } else { 't' }, K_T)),
                sdl2::keyboard::Scancode::U => Some((if shift { 'U' } else { 'u' }, K_U)),
                sdl2::keyboard::Scancode::V => Some((if shift { 'V' } else { 'v' }, K_V)),
                sdl2::keyboard::Scancode::W => Some((if shift { 'W' } else { 'w' }, K_W)),
                sdl2::keyboard::Scancode::X => Some((if shift { 'X' } else { 'x' }, K_X)),
                sdl2::keyboard::Scancode::Y => Some((if shift { 'Y' } else { 'y' }, K_Y)),
                sdl2::keyboard::Scancode::Z => Some((if shift { 'Z' } else { 'z' }, K_Z)),
                sdl2::keyboard::Scancode::Num0 => Some((if shift { ')' } else { '0' }, K_0)),
                sdl2::keyboard::Scancode::Num1 => Some((if shift { '!' } else { '1' }, K_1)),
                sdl2::keyboard::Scancode::Num2 => Some((if shift { '@' } else { '2' }, K_2)),
                sdl2::keyboard::Scancode::Num3 => Some((if shift { '#' } else { '3' }, K_3)),
                sdl2::keyboard::Scancode::Num4 => Some((if shift { '$' } else { '4' }, K_4)),
                sdl2::keyboard::Scancode::Num5 => Some((if shift { '%' } else { '5' }, K_5)),
                sdl2::keyboard::Scancode::Num6 => Some((if shift { '^' } else { '6' }, K_6)),
                sdl2::keyboard::Scancode::Num7 => Some((if shift { '&' } else { '7' }, K_7)),
                sdl2::keyboard::Scancode::Num8 => Some((if shift { '*' } else { '8' }, K_8)),
                sdl2::keyboard::Scancode::Num9 => Some((if shift { '(' } else { '9' }, K_9)),
                sdl2::keyboard::Scancode::Grave => Some((if shift { '~' } else { '`' }, K_TICK)),
                sdl2::keyboard::Scancode::Minus => Some((if shift { '_' } else { '-' }, K_MINUS)),
                sdl2::keyboard::Scancode::Equals => Some((if shift { '+' } else { '=' }, K_EQUALS)),
                sdl2::keyboard::Scancode::LeftBracket => {
                    Some((if shift { '{' } else { '[' }, K_BRACE_OPEN))
                }
                sdl2::keyboard::Scancode::RightBracket => {
                    Some((if shift { '}' } else { ']' }, K_BRACE_CLOSE))
                }
                sdl2::keyboard::Scancode::Backslash => {
                    Some((if shift { '|' } else { '\\' }, K_BACKSLASH))
                }
                sdl2::keyboard::Scancode::Semicolon => {
                    Some((if shift { ':' } else { ';' }, K_SEMICOLON))
                }
                sdl2::keyboard::Scancode::Apostrophe => {
                    Some((if shift { '"' } else { '\'' }, K_QUOTE))
                }
                sdl2::keyboard::Scancode::Comma => Some((if shift { '<' } else { ',' }, K_COMMA)),
                sdl2::keyboard::Scancode::Period => Some((if shift { '>' } else { '.' }, K_PERIOD)),
                sdl2::keyboard::Scancode::Slash => Some((if shift { '?' } else { '/' }, K_SLASH)),
                sdl2::keyboard::Scancode::Space => Some((' ', K_SPACE)),
                sdl2::keyboard::Scancode::Backspace => Some(('\0', K_BKSP)),
                sdl2::keyboard::Scancode::Tab => Some(('\t', K_TAB)),
                sdl2::keyboard::Scancode::LCtrl => Some(('\0', K_CTRL)),
                sdl2::keyboard::Scancode::RCtrl => Some(('\0', K_CTRL)),
                sdl2::keyboard::Scancode::LAlt => Some(('\0', K_ALT)),
                sdl2::keyboard::Scancode::RAlt => Some(('\0', K_ALT)),
                sdl2::keyboard::Scancode::Return => Some(('\n', K_ENTER)),
                sdl2::keyboard::Scancode::Escape => Some(('\x1B', K_ESC)),
                sdl2::keyboard::Scancode::F1 => Some(('\0', K_F1)),
                sdl2::keyboard::Scancode::F2 => Some(('\0', K_F2)),
                sdl2::keyboard::Scancode::F3 => Some(('\0', K_F3)),
                sdl2::keyboard::Scancode::F4 => Some(('\0', K_F4)),
                sdl2::keyboard::Scancode::F5 => Some(('\0', K_F5)),
                sdl2::keyboard::Scancode::F6 => Some(('\0', K_F6)),
                sdl2::keyboard::Scancode::F7 => Some(('\0', K_F7)),
                sdl2::keyboard::Scancode::F8 => Some(('\0', K_F8)),
                sdl2::keyboard::Scancode::F9 => Some(('\0', K_F9)),
                sdl2::keyboard::Scancode::F10 => Some(('\0', K_F10)),
                sdl2::keyboard::Scancode::Home => Some(('\0', K_HOME)),
                sdl2::keyboard::Scancode::LGui => Some(('\0', K_HOME)),
                sdl2::keyboard::Scancode::Up => Some(('\0', K_UP)),
                sdl2::keyboard::Scancode::PageUp => Some(('\0', K_PGUP)),
                sdl2::keyboard::Scancode::Left => Some(('\0', K_LEFT)),
                sdl2::keyboard::Scancode::Right => Some(('\0', K_RIGHT)),
                sdl2::keyboard::Scancode::End => Some(('\0', K_END)),
                sdl2::keyboard::Scancode::Down => Some(('\0', K_DOWN)),
                sdl2::keyboard::Scancode::PageDown => Some(('\0', K_PGDN)),
                sdl2::keyboard::Scancode::Delete => Some(('\0', K_DEL)),
                sdl2::keyboard::Scancode::F11 => Some(('\0', K_F11)),
                sdl2::keyboard::Scancode::F12 => Some(('\0', K_F12)),
                sdl2::keyboard::Scancode::LShift => Some(('\0', K_LEFT_SHIFT)),
                sdl2::keyboard::Scancode::RShift => Some(('\0', K_RIGHT_SHIFT)),
                _ => None,
            }
        } else {
            None
        }
    }

    fn get_mouse_position(&self) -> (i32, i32) {
        let mouse_state = unsafe { &mut *EVENT_PUMP }.mouse_state();
        (mouse_state.x(), mouse_state.y())
    }

    fn convert_event(&self, event: sdl2::event::Event) -> Vec<Event> {
        let mut events = Vec::new();

        let button_event = || -> Event {
            let mouse = unsafe { &mut *EVENT_PUMP }.mouse_state();
            ButtonEvent {
                left: mouse.left(),
                middle: mouse.middle(),
                right: mouse.right(),
            }
            .to_event()
        };

        let mods = unsafe { &mut *SDL_CTX }.keyboard().mod_state();
        let shift = mods.contains(sdl2::keyboard::Mod::CAPSMOD)
            || mods.contains(sdl2::keyboard::Mod::LSHIFTMOD)
            || mods.contains(sdl2::keyboard::Mod::RSHIFTMOD);

        match event {
            sdl2::event::Event::RenderTargetsReset { .. } => {
                events.push(Event::new());
            }
            sdl2::event::Event::Window { win_event, .. } => match win_event {
                sdl2::event::WindowEvent::Moved(x, y) => events.push(MoveEvent { x, y }.to_event()),
                sdl2::event::WindowEvent::Resized(w, h) => events.push(
                    ResizeEvent {
                        width: w as u32,
                        height: h as u32,
                    }
                    .to_event(),
                ),
                sdl2::event::WindowEvent::FocusGained => {
                    events.push(FocusEvent { focused: true }.to_event())
                }
                sdl2::event::WindowEvent::FocusLost => {
                    events.push(FocusEvent { focused: false }.to_event())
                }
                sdl2::event::WindowEvent::Enter => {
                    events.push(HoverEvent { entered: true }.to_event())
                }
                sdl2::event::WindowEvent::Leave => {
                    events.push(HoverEvent { entered: false }.to_event())
                }
                sdl2::event::WindowEvent::None => events.push(Event::new()),
                _ => (),
            },
            sdl2::event::Event::ClipboardUpdate { .. } => {
                events.push(ClipboardUpdateEvent.to_event())
            }
            sdl2::event::Event::MouseMotion {
                x, y, xrel, yrel, ..
            } => {
                if self.mouse_relative {
                    events.push(MouseRelativeEvent { dx: xrel, dy: yrel }.to_event())
                } else {
                    events.push(MouseEvent { x, y }.to_event())
                }
            }
            sdl2::event::Event::MouseButtonDown { .. } => events.push(button_event()),
            sdl2::event::Event::MouseButtonUp { .. } => events.push(button_event()),
            sdl2::event::Event::MouseWheel { x, y, .. } => {
                events.push(ScrollEvent { x, y }.to_event())
            }
            sdl2::event::Event::TextInput { text, .. } => {
                for character in text.chars() {
                    events.push(TextInputEvent { character }.to_event());
                }
            }
            sdl2::event::Event::KeyDown { scancode, .. } => {
                if let Some(code) = self.convert_scancode(scancode, shift) {
                    events.push(
                        KeyEvent {
                            character: code.0,
                            scancode: code.1,
                            pressed: true,
                        }
                        .to_event(),
                    );
                }
            }
            sdl2::event::Event::DropFile { filename, .. } => {
                *self.drop_content.borrow_mut() = Some((MediaKind::File, filename));

                let (x, y) = self.get_mouse_position();

                events.push(MouseEvent { x, y }.to_event());

                events.push(
                    DropEvent {
                        kind: DragAction::Copy,
                        size: 0, // TODO
                        x,
                        y,
                    }
                    .to_event(),
                )
            }
            sdl2::event::Event::DropText { filename, .. } => {
                let size = filename.len();
                *self.drop_content.borrow_mut() = Some((MediaKind::Text, filename));

                let (x, y) = self.get_mouse_position();

                events.push(MouseEvent { x, y }.to_event());
                events.push(
                    DropEvent {
                        kind: DragAction::Copy,
                        size,
                        x,
                        y,
                    }
                    .to_event(),
                )
            }
            sdl2::event::Event::KeyUp { scancode, .. } => {
                if let Some(code) = self.convert_scancode(scancode, shift) {
                    events.push(
                        KeyEvent {
                            character: code.0,
                            scancode: code.1,
                            pressed: false,
                        }
                        .to_event(),
                    );
                }
            }
            sdl2::event::Event::Quit { .. } => events.push(QuitEvent.to_event()),
            _ => (),
        }

        events
    }

    /// Blocking iterator over events
    pub fn events(&mut self) -> EventIter {
        let mut iter = EventIter {
            events: [Event::new(); 16],
            i: 0,
            count: 0,
        };

        if !self.window_async {
            let event = unsafe { &mut *EVENT_PUMP }.wait_event();
            if let sdl2::event::Event::Window { .. } = event {
                self.sync_path();
            }
            for converted_event in self.convert_event(event) {
                if iter.count < iter.events.len() {
                    iter.events[iter.count] = converted_event;
                    iter.count += 1;
                } else {
                    break;
                }
            }
        }

        while let Some(event) = unsafe { &mut *EVENT_PUMP }.poll_event() {
            if let sdl2::event::Event::Window { .. } = event {
                self.sync_path();
            }
            for converted_event in self.convert_event(event) {
                if iter.count < iter.events.len() {
                    iter.events[iter.count] = converted_event;
                    iter.count += 1;
                } else {
                    break;
                }
            }
            if iter.count + 2 < iter.events.len() {
                break;
            }
        }

        iter
    }

    /// Returns the id
    pub fn id(&self) -> u32 {
        self.inner.window().id()
    }
}

/// Event iterator
pub struct EventIter {
    events: [Event; 16],
    i: usize,
    count: usize,
}

impl Iterator for EventIter {
    type Item = Event;
    fn next(&mut self) -> Option<Event> {
        if self.i < self.count {
            if let Some(event) = self.events.get(self.i) {
                self.i += 1;
                Some(*event)
            } else {
                None
            }
        } else {
            None
        }
    }
}

// General surface
pub struct Surface {
    /// The width of the surface
    w: u32,
    /// The height of the surface
    h: u32,
    /// Drawing mode
    mode: Cell<Mode>,
    /// The surface object
    file_opt: Option<sdl2::surface::Surface<'static>>,
}

impl Renderer for Surface {
    /// Get width
    fn width(&self) -> u32 {
        self.w
    }

    /// Get height
    fn height(&self) -> u32 {
        self.h
    }

    /// Access pixel buffer
    fn data(&self) -> &[Color] {
        let raw = self.file().without_lock().unwrap();
        unsafe {
            let raw_pixels = core::ptr::from_ref(raw) as *const Color;
            std::slice::from_raw_parts(raw_pixels, raw.len() / 4)
        }
    }

    /// Access pixel buffer mutably
    fn data_mut(&mut self) -> &mut [Color] {
        let file = self.file_opt.as_mut().unwrap();
        let raw = file.without_lock_mut().unwrap();
        unsafe {
            let raw_pixels = core::ptr::from_mut(raw) as *mut Color;
            std::slice::from_raw_parts_mut(raw_pixels, raw.len() / 4)
        }
    }

    /// Flip the hardware buffer
    fn sync(&mut self) -> bool {
        true
    }

    /// Update the software buffer
    fn update(&mut self) -> bool {
        true
    }

    /// Update the specified software buffer region
    fn update_rects(&mut self, _rects: &[(i32, i32, u32, u32)]) -> bool {
        true
    }

    /// Set/get mode
    fn mode(&self) -> &Cell<Mode> {
        &self.mode
    }
}

impl Surface {
    /// Create a new surface
    pub fn new(w: u32, h: u32) -> Option<Self> {
        Surface::new_flags(w, h, &[])
    }

    /// Create a new surface with flags
    pub fn new_flags(w: u32, h: u32, _flags: &[SurfaceFlag]) -> Option<Self> {
        let mut surface = Surface {
            w,
            h,
            mode: Cell::new(Mode::Blend),
            file_opt: None,
        };
        unsafe {
            surface.remap();
        }
        if surface.file_opt.is_some() {
            Some(surface)
        } else {
            None
        }
    }

    fn file(&self) -> &sdl2::surface::Surface<'static> {
        self.file_opt.as_ref().unwrap()
    }

    /// Set size
    pub fn set_size(&mut self, width: u32, height: u32) {
        // SAFETY: We hold mut here, so this is safe
        unsafe {
            self.unmap();
        }
        self.w = width;
        self.h = height;
        unsafe {
            self.remap();
        }
    }

    unsafe fn remap(&mut self) {
        if let Ok(shm) =
            sdl2::surface::Surface::new(self.w, self.h, sdl2::pixels::PixelFormatEnum::ARGB8888)
        {
            self.file_opt = Some(shm)
        }
    }

    unsafe fn unmap(&mut self) {
        self.file_opt.take();
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            self.unmap();
        }
    }
}

/*
impl AsRawFd for Surface {
    fn as_raw_fd(&self) -> RawFd {
        self.file().as_raw_fd()
    }
}

impl FromRawFd for Surface {
    unsafe fn from_raw_fd(fd: RawFd) -> Surface {
        let mut window = Surface {
            w: 0,
            h: 0,
            mode: Cell::new(Mode::Blend),
            file_opt: Some(File::from_raw_fd(fd)),
        };
        window.remap();
        window
    }
}

impl IntoRawFd for Surface {
    fn into_raw_fd(mut self) -> RawFd {
        self.file_opt.take().unwrap().into_raw_fd()
    }
}
*/
