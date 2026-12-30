//! The frame of the window. Sanderling draws it by itself, so that the tabs are up in it, next to
//! the buttons for the window.
//!
//! On Windows the system still does everything else that a frame does: shadows, round corners,
//! animations, the edges, and the choice of places over the button for the largest size. There and
//! on macOS the frame lets through what is behind the window. On Linux the edges are ours too, and
//! nothing shows through, because hardly any desktop there can blur it.

use std::cell::Cell;

use vello_cpu::kurbo::Rect;
use winit::dpi::LogicalSize;
use winit::window::{ResizeDirection, Theme, Window, WindowAttributes};

/// The room that macOS needs for its three buttons, in its own points.
const MAC_BUTTONS: f64 = 78.0;

/// How close to the edge the mouse has to be to make the window larger, before scaling.
const EDGE: f64 = 4.0;
/// The same along the edge, for a corner.
const CORNER: f64 = 12.0;

/// What the strip has to know about it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameView {
    /// Whether the buttons for the window are ours.
    pub has_buttons: bool,
    /// The room for the system's buttons at the left.
    pub left: f64,
    /// Whether what is behind the window shows through the frame.
    pub is_clear: bool,
    pub is_maximized: bool,
    pub is_focused: bool,
}

pub struct Frame {
    /// Whether it is ours, and not the system's.
    is_own: Cell<bool>,
    is_clear: bool,
    is_maximized: Cell<bool>,
    is_focused: Cell<bool>,
    #[cfg(windows)]
    place: std::rc::Rc<windows::Place>,
}

/// Gets a window ready for a frame of our own. Call `Frame::new` as soon as it is there.
pub fn prepare(attributes: WindowAttributes, is_own: bool) -> WindowAttributes {
    if !is_own {
        return attributes;
    }
    #[cfg(windows)]
    return attributes;
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::WindowAttributesExtMacOS;
        attributes
            .with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
            .with_transparent(true)
            .with_blur(true)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    attributes.with_decorations(false)
}

impl Frame {
    pub fn new(window: &Window, is_own: bool) -> Self {
        #[cfg(windows)]
        let place = std::rc::Rc::new(windows::Place::default());
        #[cfg(windows)]
        let is_clear = is_own && windows::take_over(window, &place);
        #[cfg(target_os = "macos")]
        let is_clear = is_own;
        #[cfg(target_os = "macos")]
        if is_own {
            mac::take_over(window);
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        let is_clear = false;
        Self {
            is_own: Cell::new(is_own),
            is_clear,
            is_maximized: Cell::new(window.is_maximized()),
            is_focused: Cell::new(true),
            #[cfg(windows)]
            place,
        }
    }

    pub fn is_own(&self) -> bool {
        self.is_own.get()
    }

    /// Changes between our own frame and the system's. Only on Linux, where some desktops have
    /// frames that their users do not want to miss.
    #[cfg(target_os = "linux")]
    pub fn set_own(&self, window: &Window, is_own: bool) {
        if self.is_own.replace(is_own) != is_own {
            window.set_decorations(!is_own);
        }
    }

    /// Looks at the window again. Asking for it each time it is drawn would be slow on Linux.
    /// Returns whether something has changed.
    pub fn refresh(&self, window: &Window) -> bool {
        let is_maximized = window.is_maximized();
        self.is_maximized.replace(is_maximized) != is_maximized
    }

    /// Returns whether that changes anything.
    pub fn set_focused(&self, is_focused: bool) -> bool {
        self.is_focused.replace(is_focused) != is_focused
    }

    /// Whether what is behind the window shows through the frame.
    pub fn is_clear(&self) -> bool {
        self.is_clear
    }

    /// With what the strip counts one in, in pixels of the screen. The buttons of macOS do not grow
    /// with the browser's own interface.
    pub fn view(&self, window: &Window, scale: f64) -> FrameView {
        let is_own = self.is_own.get();
        let has_mac_buttons = is_own && cfg!(target_os = "macos") && window.fullscreen().is_none();
        FrameView {
            has_buttons: is_own && cfg!(not(target_os = "macos")),
            left: if has_mac_buttons {
                MAC_BUTTONS * window.scale_factor() / scale
            } else {
                0.0
            },
            is_clear: self.is_clear,
            is_maximized: self.is_maximized.get(),
            is_focused: self.is_focused.get(),
        }
    }

    /// How small the user can make the window. Use this and not the method of the window: on Windows
    /// winit then counts the title bar in that is not there, and makes the window larger by it.
    pub fn set_smallest(&self, window: &Window, size: LogicalSize<f64>) {
        #[cfg(windows)]
        if self.is_own.get() {
            self.place.smallest.set(size);
            windows::check_size(window, &self.place);
            return;
        }
        window.set_min_inner_size(Some(size));
    }

    /// What shows through is to be light or dark, as the rest of the browser is.
    pub fn set_theme(&self, _window: &Window, _theme: Theme) {
        #[cfg(windows)]
        if self.is_own.get() {
            windows::set_dark(_window, _theme == Theme::Dark);
        }
    }

    /// Where the button for the largest size is, in pixels of the screen. Windows shows a choice of
    /// places for the window there.
    pub fn set_maximize_button(&self, _place: Option<Rect>) {
        #[cfg(windows)]
        self.place.maximize.set(_place);
    }

    /// Which edge of the window is at a point, if that is for us to know. In pixels of the screen.
    pub fn edge(&self, window: &Window, x: f64, y: f64, scale: f64) -> Option<ResizeDirection> {
        let is_ours = cfg!(target_os = "linux") && self.is_own.get();
        if !is_ours || self.is_maximized.get() || window.fullscreen().is_some() {
            return None;
        }
        let size = window.inner_size();
        edge_at((x, y), (size.width.into(), size.height.into()), scale)
    }

    /// Whether it needs a line around it, because the system draws nothing there.
    pub fn has_line(&self) -> bool {
        cfg!(target_os = "linux") && self.is_own.get() && !self.is_maximized.get()
    }
}

fn edge_at((x, y): (f64, f64), (width, height): (f64, f64), scale: f64) -> Option<ResizeDirection> {
    use ResizeDirection::*;

    if !(0.0..width).contains(&x) || !(0.0..height).contains(&y) {
        return None;
    }
    // Near an edge, and near enough for a corner.
    let near = |distance: f64| (distance < EDGE * scale, distance < CORNER * scale);
    let (left, right) = (near(x), near(width - x));
    let (top, bottom) = (near(y), near(height - y));
    if !(left.0 || right.0 || top.0 || bottom.0) {
        return None;
    }
    Some(match () {
        () if top.1 && left.1 => NorthWest,
        () if top.1 && right.1 => NorthEast,
        () if bottom.1 && left.1 => SouthWest,
        () if bottom.1 && right.1 => SouthEast,
        () if top.0 => North,
        () if bottom.0 => South,
        () if left.0 => West,
        () => East,
    })
}

#[cfg(windows)]
mod windows {
    use std::cell::Cell;
    use std::rc::Rc;

    use vello_cpu::kurbo::{Point, Rect};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DWMSBT_TRANSIENTWINDOW,
        DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmEnableBlurBehindWindow,
        DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        CreateRectRgn, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
        MonitorFromWindow, ScreenToClient,
    };
    use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::Shell::{
        ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA,
        DefSubclassProc, RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetClientRect, GetWindowLongW, GetWindowRect, HTCLIENT, HTMAXBUTTON, HTTOP,
        HTTOPLEFT, HTTOPRIGHT, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IsIconic, IsZoomed,
        LoadCursorW, MINMAXINFO, NCCALCSIZE_PARAMS, SM_CXPADDEDBORDER, SM_CYSIZEFRAME,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetCursor, SetWindowPos,
        WM_DPICHANGED, WM_GETMINMAXINFO, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCALCSIZE,
        WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
        WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WS_CAPTION,
    };
    use winit::dpi::{LogicalSize, PhysicalSize};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    /// Any number, to find the function again.
    const NUMBER: usize = 1;

    /// How much of the top can be dragged to make the window larger, before scaling. Less than at
    /// the other edges, which are outside of what is seen.
    const TOP_EDGE: i32 = 5;

    #[derive(Default)]
    pub struct Place {
        pub maximize: Cell<Option<Rect>>,
        /// What is in the window is never smaller, before scaling.
        pub smallest: Cell<LogicalSize<f64>>,
    }

    fn handle(window: &Window) -> Option<HWND> {
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
            _ => None,
        }
    }

    /// Takes the title bar away, and keeps the size of what is in the window. Returns whether what
    /// is behind the window shows through where its picture is not opaque.
    pub fn take_over(window: &Window, place: &Rc<Place>) -> bool {
        let Some(handle) = handle(window) else {
            return false;
        };
        let inside = window.inner_size();
        let data = Rc::into_raw(place.clone());
        // SAFETY: the window belongs to this thread. `procedure` gives `data` back at its end.
        unsafe {
            if SetWindowSubclass(handle, Some(procedure), NUMBER, data as usize) == 0 {
                drop(Rc::from_raw(data));
                return false;
            }
            let mut outside = RECT::default();
            GetWindowRect(handle, &mut outside);
            let set_height = |height| {
                let flags = SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER;
                let width = outside.right - outside.left;
                SetWindowPos(handle, std::ptr::null_mut(), 0, 0, width, height, flags);
            };
            let height = outside.bottom - outside.top;
            set_height(height);
            let more = window.inner_size().height as i32 - inside.height as i32;
            if more > 0 && IsZoomed(handle) == 0 {
                set_height(height - more);
            }
            // The one that blurs what is behind the window. Only since the 2022 version of
            // Windows 11.
            let kind = DWMSBT_TRANSIENTWINDOW;
            if !set(handle, DWMWA_SYSTEMBACKDROP_TYPE, kind) {
                return false;
            }
            // Without a region this blurs nothing, and only has the system look at how opaque the
            // picture is.
            let nothing = CreateRectRgn(0, 0, -1, -1);
            let look = DWM_BLURBEHIND {
                dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
                fEnable: 1,
                hRgnBlur: nothing,
                fTransitionOnMaximized: 0,
            };
            let result = DwmEnableBlurBehindWindow(handle, &look);
            DeleteObject(nothing);
            result >= 0
        }
    }

    /// Makes the window larger if it is too small now.
    pub fn check_size(window: &Window, place: &Place) {
        let Some(handle) = handle(window) else {
            return;
        };
        // SAFETY: the window belongs to this thread.
        unsafe {
            if IsZoomed(handle) != 0 || IsIconic(handle) != 0 {
                return;
            }
            let mut area = RECT::default();
            GetWindowRect(handle, &mut area);
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            let (least_width, least_height) = smallest(handle, place);
            if width < least_width || height < least_height {
                let (width, height) = (width.max(least_width), height.max(least_height));
                let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER;
                SetWindowPos(handle, std::ptr::null_mut(), 0, 0, width, height, flags);
            }
        }
    }

    /// The smallest width and height, with the edges.
    ///
    /// # Safety
    ///
    /// The window must exist.
    unsafe fn smallest(window: HWND, place: &Place) -> (i32, i32) {
        // SAFETY: the window exists.
        let (scale, edge) = unsafe { (f64::from(GetDpiForWindow(window)) / 96.0, edge(window)) };
        let size: PhysicalSize<i32> = place.smallest.get().to_physical(scale);
        (size.width + 2 * edge, size.height + edge)
    }

    pub fn set_dark(window: &Window, is_dark: bool) {
        if let Some(handle) = handle(window) {
            // Fails on old versions of Windows 10, which have no dark frames.
            set(handle, DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(is_dark));
        }
    }

    /// Returns whether Windows knows the attribute.
    fn set(handle: HWND, attribute: i32, value: i32) -> bool {
        let size = size_of_val(&value) as u32;
        // SAFETY: the value is as large as it says. The window exists while winit's does.
        let result = unsafe {
            DwmSetWindowAttribute(handle, attribute as u32, (&raw const value).cast(), size)
        };
        result >= 0
    }

    /// Gets what Windows says to the window before winit does.
    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        number: usize,
        data: usize,
    ) -> LRESULT {
        // SAFETY: passes on what it was given.
        let pass = || unsafe { DefSubclassProc(window, message, wparam, lparam) };
        let place = data as *const Place;
        match message {
            WM_NCCALCSIZE if wparam != 0 => {
                // SAFETY: with this message and `wparam`, that is what `lparam` is.
                let area = unsafe { &raw mut (*(lparam as *mut NCCALCSIZE_PARAMS)).rgrc[0] };
                // SAFETY: as above.
                let top = unsafe { (*area).top };
                let result = pass();
                // SAFETY: as above, and the window exists.
                unsafe {
                    let style = GetWindowLongW(window, GWL_STYLE) as u32;
                    // In full screen there is no frame.
                    if style & WS_CAPTION == WS_CAPTION {
                        (*area).top = top;
                        if IsZoomed(window) != 0 {
                            // Such a window reaches over the edges of the screen.
                            (*area).top += edge(window);
                            leave_room_for_taskbar(window, &mut *area);
                        }
                    }
                }
                result
            }
            WM_DPICHANGED => {
                let result = pass();
                // SAFETY: with this message that is what `lparam` is, and the window exists.
                unsafe {
                    // winit makes room for a title bar each time that the window comes to a screen
                    // with another scale. This is the size that Windows proposes.
                    let area = *(lparam as *const RECT);
                    let style = GetWindowLongW(window, GWL_STYLE) as u32;
                    if IsZoomed(window) == 0 && style & WS_CAPTION == WS_CAPTION {
                        let (width, height) = (area.right - area.left, area.bottom - area.top);
                        let flags = SWP_NOACTIVATE | SWP_NOZORDER;
                        let above = std::ptr::null_mut();
                        SetWindowPos(window, above, area.left, area.top, width, height, flags);
                    }
                }
                result
            }
            WM_GETMINMAXINFO => {
                let result = pass();
                // SAFETY: with this message that is what `lparam` is. The window exists, and `data`
                // is there until its end.
                unsafe {
                    let (x, y) = smallest(window, &*place);
                    (*(lparam as *mut MINMAXINFO)).ptMinTrackSize = POINT { x, y };
                }
                result
            }
            WM_NCHITTEST => {
                let result = pass();
                if result != HTCLIENT as LRESULT {
                    return result;
                }
                let point = on_window(window, lparam);
                // SAFETY: the window exists, and `data` is there until its end.
                let hit = unsafe { hit(window, &*place, point) };
                hit as LRESULT
            }
            // The parts of the window that `hit` gives to the system. The strip has to know that
            // the mouse is there too.
            WM_NCMOUSEMOVE if is_ours(wparam) => {
                // SAFETY: the window exists, and the structure is complete.
                unsafe {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    });
                    let point = in_message(on_window(window, lparam));
                    DefSubclassProc(window, WM_MOUSEMOVE, 0, point);
                    // The strip has just set its own.
                    let cursor = match wparam as u32 {
                        HTTOP => IDC_SIZENS,
                        HTTOPLEFT => IDC_SIZENWSE,
                        HTTOPRIGHT => IDC_SIZENESW,
                        _ => return 0,
                    };
                    SetCursor(LoadCursorW(std::ptr::null_mut(), cursor));
                }
                pass()
            }
            WM_NCMOUSELEAVE => {
                // SAFETY: passes on a message without anything in it.
                unsafe { DefSubclassProc(window, WM_MOUSELEAVE, 0, 0) };
                pass()
            }
            // Otherwise Windows would draw a button of its own.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCLBUTTONUP
                if wparam as u32 == HTMAXBUTTON =>
            {
                let message = match message {
                    WM_NCLBUTTONUP => WM_LBUTTONUP,
                    _ => WM_LBUTTONDOWN,
                };
                let point = in_message(on_window(window, lparam));
                // SAFETY: passes on a click as if it were in the window, where it is.
                unsafe { DefSubclassProc(window, message, 0, point) }
            }
            WM_NCDESTROY => {
                // SAFETY: this is the last message, so that nothing uses `data` after it.
                unsafe {
                    RemoveWindowSubclass(window, Some(procedure), number);
                    let result = pass();
                    drop(Rc::from_raw(place));
                    result
                }
            }
            _ => pass(),
        }
    }

    fn is_ours(hit: WPARAM) -> bool {
        [HTMAXBUTTON, HTTOP, HTTOPLEFT, HTTOPRIGHT].contains(&(hit as u32))
    }

    /// The point on the window for one on the screen, as messages have it.
    fn on_window(window: HWND, lparam: LPARAM) -> POINT {
        let mut point = POINT {
            x: i32::from(lparam as i16),
            y: i32::from((lparam >> 16) as i16),
        };
        // SAFETY: the window exists.
        unsafe { ScreenToClient(window, &mut point) };
        point
    }

    fn in_message(point: POINT) -> LPARAM {
        (((point.y & 0xffff) << 16) | (point.x & 0xffff)) as LPARAM
    }

    /// # Safety
    ///
    /// The window must exist.
    unsafe fn hit(window: HWND, place: &Place, point: POINT) -> u32 {
        // SAFETY: the window exists.
        let (is_maximized, scale, width) = unsafe {
            let mut area = RECT::default();
            GetClientRect(window, &mut area);
            let scale = f64::from(GetDpiForWindow(window)) / 96.0;
            (IsZoomed(window) != 0, scale, area.right)
        };
        let is_full_screen = {
            // SAFETY: the window exists.
            let style = unsafe { GetWindowLongW(window, GWL_STYLE) } as u32;
            style & WS_CAPTION != WS_CAPTION
        };
        if is_full_screen {
            return HTCLIENT;
        }
        let edge = (f64::from(TOP_EDGE) * scale).round() as i32;
        if !is_maximized && point.y < edge {
            return match point.x {
                x if x < 2 * edge => HTTOPLEFT,
                x if x >= width - 2 * edge => HTTOPRIGHT,
                _ => HTTOP,
            };
        }
        let point = Point::new(point.x.into(), point.y.into());
        match place.maximize.get() {
            Some(button) if button.contains(point) => HTMAXBUTTON,
            _ => HTCLIENT,
        }
    }

    /// How thick the edge of a window is that can be dragged.
    ///
    /// # Safety
    ///
    /// The window must exist.
    unsafe fn edge(window: HWND) -> i32 {
        // SAFETY: the window exists.
        unsafe {
            let dpi = GetDpiForWindow(window);
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
        }
    }

    /// A taskbar that hides itself comes back when the mouse touches its edge of the screen, for
    /// which a window as large as the screen has to leave a little of it.
    ///
    /// # Safety
    ///
    /// The window must exist.
    unsafe fn leave_room_for_taskbar(window: HWND, area: &mut RECT) {
        const ROOM: i32 = 2;
        // SAFETY: the window exists, and the structures have the size that they say.
        unsafe {
            let mut screen = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(monitor, &mut screen) == 0 {
                return;
            }
            let hides_at = |edge: u32| {
                let mut bar = APPBARDATA {
                    cbSize: size_of::<APPBARDATA>() as u32,
                    uEdge: edge,
                    rc: screen.rcMonitor,
                    ..Default::default()
                };
                SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut bar) != 0
            };
            if hides_at(ABE_BOTTOM) {
                area.bottom = area.bottom.min(screen.rcMonitor.bottom - ROOM);
            } else if hides_at(ABE_TOP) {
                area.top = area.top.max(screen.rcMonitor.top + ROOM);
            } else if hides_at(ABE_LEFT) {
                area.left = area.left.max(screen.rcMonitor.left + ROOM);
            } else if hides_at(ABE_RIGHT) {
                area.right = area.right.min(screen.rcMonitor.right - ROOM);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2::ffi::class_addMethod;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, NSObjectProtocol, Sel};
    use objc2::{ClassType, sel};
    use objc2_app_kit::{
        NSControl, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSToolbar, NSView,
        NSWindowToolbarStyle,
    };
    use objc2_foundation::MainThreadMarker;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    /// Makes the title bar as high as the row of tabs, with the system's buttons in its middle, and
    /// leaves it to the strip which part of it moves the window.
    pub fn take_over(window: &Window) {
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        // SAFETY: the view exists as long as `window`, and this is the main thread.
        let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
        extern "C" fn no(_: &AnyObject, _: Sel) -> Bool {
            Bool::NO
        }
        // SAFETY: the view is an object, so it has a class. The function takes and returns what the
        // system expects for this name. Adding it again for another window does nothing.
        unsafe {
            let object: &AnyObject = &*(&raw const *view).cast();
            let class: *const AnyClass = object.class();
            class_addMethod(
                class.cast_mut().cast(),
                sel!(mouseDownCanMoveWindow).as_ptr(),
                Some(std::mem::transmute::<
                    extern "C" fn(&AnyObject, Sel) -> Bool,
                    Imp,
                >(no)),
                c"B@:".as_ptr(),
            );
        }
        let Some(window) = view.window() else {
            return;
        };
        // An empty one makes it higher.
        // SAFETY: a new toolbar, which the window keeps.
        unsafe {
            let toolbar = NSToolbar::new(main_thread);
            window.setToolbar(Some(&toolbar));
            window.setToolbarStyle(NSWindowToolbarStyle::UnifiedCompact);
        }
        hear_mouse();
    }

    /// The toolbar hands on that the left button of the mouse is pressed, but keeps to itself where
    /// the mouse goes then, and that the button is up again. Of what usually opens a menu, it keeps
    /// the press. So tells our view about these.
    fn hear_mouse() {
        thread_local! {
            /// What lets the system call us. It is for all windows.
            static MONITOR: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
        }
        if MONITOR.with_borrow(Option::is_some) {
            return;
        }
        // The view of the window whose toolbar the left and the right button were pressed on, and
        // whether the toolbar hears nothing of it.
        let pressed = RefCell::new([None::<(Retained<NSView>, bool)>, None]);
        let hear = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: the system gives an event that lives longer than this call.
            let heard = unsafe { event.as_ref() };
            // SAFETY: only reads.
            let (kind, keys) = unsafe { (heard.r#type(), heard.modifierFlags()) };
            let is_right =
                matches!(kind, NSEventType::RightMouseDown | NSEventType::RightMouseUp);
            let button = usize::from(is_right);
            let now = match kind {
                NSEventType::LeftMouseDown | NSEventType::RightMouseDown => {
                    let has_control =
                        keys.contains(NSEventModifierFlags::NSEventModifierFlagControl);
                    let view = pressed_beside(heard);
                    let now = view.map(|view| (view, is_right || has_control));
                    pressed.borrow_mut()[button] = now.clone();
                    // The toolbar hands on the others.
                    now.filter(|(_, is_kept)| *is_kept)
                }
                NSEventType::LeftMouseDragged => pressed.borrow()[button].clone(),
                _ => pressed.borrow_mut()[button].take(),
            };
            // A window closes while the mouse takes its only tab to another one.
            let Some((view, is_kept)) = now.filter(|(view, _)| view.window().is_some()) else {
                return event.as_ptr();
            };
            // SAFETY: the system calls this on the main thread, where the views are.
            unsafe {
                match kind {
                    NSEventType::LeftMouseDown => view.mouseDown(heard),
                    NSEventType::LeftMouseDragged => view.mouseDragged(heard),
                    NSEventType::LeftMouseUp => view.mouseUp(heard),
                    NSEventType::RightMouseDown => view.rightMouseDown(heard),
                    _ => view.rightMouseUp(heard),
                }
            }
            if is_kept { std::ptr::null_mut() } else { event.as_ptr() }
        });
        let kinds = NSEventMask::LeftMouseDown
            | NSEventMask::LeftMouseDragged
            | NSEventMask::LeftMouseUp
            | NSEventMask::RightMouseDown
            | NSEventMask::RightMouseUp;
        // SAFETY: the block takes and returns what the system expects.
        let monitor =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(kinds, &hear) };
        MONITOR.set(monitor);
    }

    /// The view of a window whose title bar the mouse is pressed on, but not on a button there.
    fn pressed_beside(event: &NSEvent) -> Option<Retained<NSView>> {
        // SAFETY: only reads.
        let window = unsafe { event.window(MainThreadMarker::new()?) }?;
        // Other windows, such as those that open files, have no toolbar of ours.
        let view = window.contentView().filter(|_| {
            // SAFETY: only reads, on the main thread.
            let toolbar = unsafe { window.toolbar() };
            toolbar.is_some()
        })?;
        // SAFETY: these only read, on the main thread.
        unsafe {
            let frame = view.superview()?;
            let place = frame.convertPoint_fromView(event.locationInWindow(), None);
            let hit = frame.hitTest(place)?;
            let is_elsewhere = hit.isDescendantOf(&view) || hit.isKindOfClass(NSControl::class());
            (!is_elsewhere).then_some(view)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges() {
        let at = |x, y| edge_at((x, y), (800.0, 600.0), 1.0);
        assert_eq!(at(400.0, 300.0), None);
        assert_eq!(at(400.0, 1.0), Some(ResizeDirection::North));
        assert_eq!(at(400.0, 599.0), Some(ResizeDirection::South));
        assert_eq!(at(1.0, 300.0), Some(ResizeDirection::West));
        assert_eq!(at(799.0, 300.0), Some(ResizeDirection::East));
        assert_eq!(at(10.0, 1.0), Some(ResizeDirection::NorthWest));
        assert_eq!(at(799.0, 10.0), Some(ResizeDirection::NorthEast));
        assert_eq!(at(1.0, 595.0), Some(ResizeDirection::SouthWest));
        assert_eq!(at(795.0, 599.0), Some(ResizeDirection::SouthEast));
        // The button in the corner stays one.
        assert_eq!(at(790.0, 10.0), None);
        assert_eq!(at(-1.0, 300.0), None);
        assert_eq!(
            edge_at((400.0, 6.0), (800.0, 600.0), 2.0),
            Some(ResizeDirection::North)
        );
    }
}
