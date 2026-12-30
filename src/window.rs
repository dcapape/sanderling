//! The window, which counts the system's text size into its scale.
//!
//! Chromium does the same, so that pages are as large in Sanderling as there.

use std::cell::Cell;
use std::ops::Deref;

use winit::dpi::LogicalSize;
use winit::window::Window as SystemWindow;

use crate::frame::Frame;

/// With room for the buttons, the address and the frame's own buttons in one row.
const SMALLEST: LogicalSize<f64> = LogicalSize::new(500.0, 200.0);
const USUAL: LogicalSize<f64> = LogicalSize::new(1280.0, 800.0);

/// How large a window opens. The size that it had the last time can be from a larger screen.
pub fn first_size(last: Option<(f64, f64)>, screen: Option<LogicalSize<f64>>) -> LogicalSize<f64> {
    let Some((width, height)) = last else {
        return USUAL;
    };
    let most = screen.unwrap_or(LogicalSize::new(f64::MAX, f64::MAX));
    LogicalSize::new(
        width.min(most.width).max(SMALLEST.width),
        height.min(most.height).max(SMALLEST.height),
    )
}

pub struct Window {
    window: SystemWindow,
    pub frame: Frame,
    /// As the last event said. With X11, winit's window keeps the scale that it opened with when
    /// the user changes it.
    screen_scale: Cell<f64>,
    text_size: Cell<f64>,
    interface_size: Cell<f64>,
    chosen_size: Cell<Option<(f64, f64)>>,
    was_maximized: Cell<bool>,
}

impl Window {
    pub fn new(window: SystemWindow, frame: Frame, text_size: f64) -> Self {
        let window = Self {
            screen_scale: Cell::new(window.scale_factor()),
            text_size: Cell::new(0.0),
            interface_size: Cell::new(1.0),
            chosen_size: Cell::new(None),
            was_maximized: Cell::new(false),
            window,
            frame,
        };
        window.set_text_size(text_size);
        window.note_size();
        window
    }

    /// Returns whether this changes the scale.
    pub fn set_text_size(&self, size: f64) -> bool {
        if self.text_size.replace(size) == size {
            return false;
        }
        self.set_smallest();
        true
    }

    /// How large the browser's own interface is, where 1 is as large as pages. Returns whether this
    /// changes the scale.
    pub fn set_interface_size(&self, size: f64) -> bool {
        if self.interface_size.replace(size) == size {
            return false;
        }
        self.set_smallest();
        true
    }

    fn set_smallest(&self) {
        let size = self.text_size.get() * self.interface_size.get();
        let smallest = LogicalSize::new(SMALLEST.width * size, SMALLEST.height * size);
        self.frame.set_smallest(&self.window, smallest);
    }

    /// Call this when the size has changed, for `chosen_size` and `was_maximized`.
    pub fn note_size(&self) {
        // Neither of them is a size to open with. Windows also forgets that a window was maximized
        // while it is minimized.
        if self.window.is_minimized() == Some(true) || self.window.fullscreen().is_some() {
            return;
        }
        let is_maximized = self.window.is_maximized();
        self.was_maximized.set(is_maximized);
        let size = self.window.inner_size();
        if !is_maximized && size.width > 0 && size.height > 0 {
            let size: LogicalSize<f64> = size.to_logical(self.screen_scale.get());
            self.chosen_size.set(Some((size.width, size.height)));
        }
    }

    /// The width and the height that the user has given it, without the scale of the screen. None if
    /// it was never anything but maximized.
    pub fn chosen_size(&self) -> Option<(f64, f64)> {
        self.chosen_size.get()
    }

    /// Whether it is maximized, or was before it was minimized or filled the screen.
    pub fn was_maximized(&self) -> bool {
        self.was_maximized.get()
    }

    pub fn set_screen_scale(&self, scale: f64) {
        self.screen_scale.set(scale);
    }

    /// Pixels of the screen for each pixel that pages count in.
    pub fn page_scale(&self) -> f64 {
        self.screen_scale.get() * self.text_size.get()
    }

    /// Pixels of the screen for each pixel that the browser's own interface counts in. It hides the method of the system's window, which does not know about the text size.
    pub fn scale_factor(&self) -> f64 {
        self.page_scale() * self.interface_size.get()
    }
}

impl Deref for Window {
    type Target = SystemWindow;

    fn deref(&self) -> &SystemWindow {
        &self.window
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_as_large_as_the_last_time() {
        let screen = Some(LogicalSize::new(1024.0, 768.0));
        assert_eq!(first_size(None, screen), USUAL);
        assert_eq!(
            first_size(Some((900.0, 700.0)), screen),
            LogicalSize::new(900.0, 700.0)
        );
        // From a larger screen.
        assert_eq!(
            first_size(Some((1900.0, 1000.0)), screen),
            LogicalSize::new(1024.0, 768.0)
        );
        assert_eq!(
            first_size(Some((1900.0, 1000.0)), None),
            LogicalSize::new(1900.0, 1000.0)
        );
        // Changed by hand.
        assert_eq!(first_size(Some((-1.0, 0.0)), None), SMALLEST);
    }
}
