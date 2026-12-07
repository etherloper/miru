//! Remembers the window's size, position and maximised state between runs, in a small JSON
//! file beside the library database. It's kept out of the settings so backups don't carry one
//! machine's window layout to another.

use std::path::{Path, PathBuf};

use gpui::{App, Bounds, Pixels, Size, Window, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};

/// The window's size on first launch, or when the saved one can't be used.
pub const DEFAULT_SIZE: Size<Pixels> = Size {
    width: px(1440.),
    height: px(900.),
};
/// The smallest the window can be made.
pub const MIN_SIZE: Size<Pixels> = Size {
    width: px(720.),
    height: px(480.),
};
/// How much of the window's top strip must be on a display for the saved position to be
/// used: enough to grab it and move it.
const MIN_VISIBLE: f32 = 80.;

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
struct SavedWindow {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    maximized: bool,
}

pub fn file(db: &Path) -> PathBuf {
    db.with_file_name("window.json")
}

/// The bounds to open the window with: the saved ones when they still fit on a display,
/// otherwise the default size, centred.
pub fn initial_bounds(path: &Path, cx: &App) -> WindowBounds {
    let saved = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SavedWindow>(&bytes).ok());
    let displays: Vec<Bounds<Pixels>> = cx.displays().iter().map(|d| d.bounds()).collect();
    match saved.and_then(|s| restored(s, &displays)) {
        Some(bounds) => bounds,
        None => WindowBounds::Windowed(Bounds::centered(None, DEFAULT_SIZE, cx)),
    }
}

fn restored(saved: SavedWindow, displays: &[Bounds<Pixels>]) -> Option<WindowBounds> {
    if !(saved.width.is_finite() && saved.height.is_finite()) {
        return None;
    }
    let bounds = Bounds {
        origin: point(px(saved.x), px(saved.y)),
        size: size(
            px(saved.width.max(f32::from(MIN_SIZE.width))),
            px(saved.height.max(f32::from(MIN_SIZE.height))),
        ),
    };
    // The title bar strip, which has to be reachable to move the window.
    let top = Bounds {
        origin: bounds.origin,
        size: size(bounds.size.width, px(MIN_VISIBLE)),
    };
    let reachable = displays.iter().any(|display| {
        let overlap = top.intersect(display);
        f32::from(overlap.size.width) >= MIN_VISIBLE && f32::from(overlap.size.height) > 0.
    });
    if !reachable {
        return None;
    }
    Some(if saved.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    })
}

/// Writes the window's current bounds. Full screen (the player) is saved as the windowed size
/// it returns to.
pub fn save(path: &Path, window: &Window) {
    let (bounds, maximized) = match window.window_bounds() {
        WindowBounds::Windowed(b) | WindowBounds::Fullscreen(b) => (b, false),
        WindowBounds::Maximized(b) => (b, true),
    };
    let saved = SavedWindow {
        x: f32::from(bounds.origin.x),
        y: f32::from(bounds.origin.y),
        width: f32::from(bounds.size.width),
        height: f32::from(bounds.size.height),
        maximized,
    };
    let written = serde_json::to_vec_pretty(&saved)
        .map_err(|e| e.to_string())
        .and_then(|json| std::fs::write(path, json).map_err(|e| e.to_string()));
    if let Err(e) = written {
        tracing::warn!("saving the window size: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(w), px(h)),
        }
    }

    fn saved(x: f32, y: f32, maximized: bool) -> SavedWindow {
        SavedWindow {
            x,
            y,
            width: 1200.,
            height: 800.,
            maximized,
        }
    }

    #[test]
    fn saved_bounds_are_used_while_on_a_display() {
        let screens = [
            display(0., 0., 1920., 1080.),
            display(1920., 0., 2560., 1440.),
        ];
        let on_second = restored(saved(2100., 100., false), &screens);
        assert!(
            matches!(on_second, Some(WindowBounds::Windowed(b)) if f32::from(b.origin.x) == 2100.)
        );
        assert!(matches!(
            restored(saved(100., 100., true), &screens),
            Some(WindowBounds::Maximized(_))
        ));
    }

    #[test]
    fn windows_left_off_screen_fall_back_to_the_default() {
        // The second monitor was unplugged.
        let screens = [display(0., 0., 1920., 1080.)];
        assert_eq!(restored(saved(2100., 100., false), &screens), None);
        // Title bar above the top of the screen.
        assert_eq!(restored(saved(100., -500., false), &screens), None);
    }

    #[test]
    fn tiny_saved_sizes_grow_to_the_minimum() {
        let screens = [display(0., 0., 1920., 1080.)];
        let small = SavedWindow {
            width: 100.,
            height: 50.,
            ..saved(10., 10., false)
        };
        let Some(WindowBounds::Windowed(b)) = restored(small, &screens) else {
            panic!("expected windowed bounds");
        };
        assert_eq!(b.size, MIN_SIZE);
    }
}
