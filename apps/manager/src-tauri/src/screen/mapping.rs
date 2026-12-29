// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Window pixels → device pixels, and host keys → keys of the board keyboard map (`luz-links`, `keys.rs`).

/// Size of the device display and of the window that shows it (physical pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub device_width: u32,
    pub device_height: u32,
    pub view_width: u32,
    pub view_height: u32,
    /// Quarter turns clockwise of Android's picture on the panel (`display.info`); the view shows it upright.
    pub turns: u8,
}

impl Geometry {
    /// The panel point under a window point: the view shows the whole picture upright, stretched; touches stay in the
    /// panel's coordinates (`docs/lvmp.md`, "Rotation and clipboard").
    pub fn to_device(&self, x: i32, y: i32) -> (i32, i32) {
        let (vw, vh) = (self.view_width.max(1) as i64, self.view_height.max(1) as i64);
        let (x, y) = (i64::from(x), i64::from(y));
        let scale = |value: i64, view: i64, device: u32| {
            let device = device.max(1) as i64;
            (value * device / view).clamp(0, device - 1) as i32
        };
        let (width, height) = (self.device_width, self.device_height);
        let (far_x, far_y) = (vw - 1 - x, vh - 1 - y);
        match self.turns % 4 {
            0 => (scale(x, vw, width), scale(y, vh, height)),
            1 => (scale(far_y, vh, width), scale(x, vw, height)),
            2 => (scale(far_x, vw, width), scale(far_y, vh, height)),
            _ => (scale(y, vh, width), scale(far_x, vw, height)),
        }
    }

    /// The panel point under a point of the upright picture given in fractions of it (0 to 1).
    pub fn at_fraction(&self, x: f64, y: f64) -> (i32, i32) {
        const VIEW: u32 = 100_000;
        let fine = Geometry { view_width: VIEW, view_height: VIEW, ..*self };
        let at = |fraction: f64| (fraction.clamp(0.0, 1.0) * f64::from(VIEW - 1)).round() as i32;
        fine.to_device(at(x), at(y))
    }

    /// Panel pixels one wheel notch scrolls (an eighth of the upright picture's height).
    pub fn wheel_step(&self) -> i32 {
        let upright = if self.turns.is_multiple_of(2) { self.device_height } else { self.device_width };
        (upright / 8).max(40) as i32
    }

    /// The panel's direction of `down` pixels downwards on the upright picture.
    pub fn downwards(&self, down: i32) -> (i32, i32) {
        match self.turns % 4 {
            0 => (0, down),
            1 => (-down, 0),
            2 => (0, -down),
            _ => (down, 0),
        }
    }
}

/// Host keys the device window forwards as keys (everything printable goes as text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKey {
    Enter,
    Backspace,
    Delete,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

/// The board key for a host key; Escape is Android's Back, as on every emulator.
pub fn board_key(key: HostKey) -> &'static str {
    match key {
        HostKey::Enter => "KEY_ENTER",
        HostKey::Backspace => "KEY_BACKSPACE",
        HostKey::Delete => "KEY_DELETE",
        HostKey::Tab => "KEY_TAB",
        HostKey::Escape => "KEY_BACK",
        HostKey::Left => "KEY_LEFT",
        HostKey::Right => "KEY_RIGHT",
        HostKey::Up => "KEY_UP",
        HostKey::Down => "KEY_DOWN",
        HostKey::Home => "KEY_HOME",
        HostKey::End => "KEY_END",
        HostKey::PageUp => "KEY_PAGEUP",
        HostKey::PageDown => "KEY_PAGEDOWN",
    }
}

/// Device buttons of the side bar and their board keys. No power key: a device in a window keeps its
/// screen on.
pub fn button_key(button: &str) -> Option<&'static str> {
    Some(match button {
        "back" => "KEY_BACK",
        "home" => "KEY_HOMEPAGE",
        "recents" => "KEY_APPSELECT",
        "volume_up" => "KEY_VOLUMEUP",
        "volume_down" => "KEY_VOLUMEDOWN",
        "mute" => "KEY_MUTE",
        "camera" => "KEY_CAMERA",
        _ => return None,
    })
}

/// One UTF-16 unit of `WM_CHAR`: a character, or `None` while the first half of a surrogate pair waits in `pending`
/// for its second (emoji and other characters beyond the Basic Multilingual Plane come in two messages).
pub fn utf16_char(pending: &mut Option<u16>, unit: u16) -> Option<char> {
    match unit {
        0xD800..=0xDBFF => {
            *pending = Some(unit);
            None
        }
        0xDC00..=0xDFFF => {
            let high = pending.take()?;
            char::decode_utf16([high, unit]).next()?.ok()
        }
        _ => {
            *pending = None;
            char::from_u32(u32::from(unit))
        }
    }
}

/// Whether a character typed on the host goes to the device as text.
pub fn typed(character: char) -> bool {
    !character.is_control()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_points_map_to_device_points() {
        let geometry = Geometry { device_width: 720, device_height: 1280, view_width: 360, view_height: 640, turns: 0 };
        assert_eq!(geometry.to_device(0, 0), (0, 0));
        assert_eq!(geometry.to_device(180, 320), (360, 640));
        assert_eq!(geometry.to_device(359, 639), (718, 1278));
        assert_eq!(geometry.to_device(-5, 900), (0, 1279));
        assert_eq!(geometry.wheel_step(), 160);
    }

    /// The corners of the upright picture, clockwise from the top left, and the panel corners they are on.
    #[test]
    fn a_turned_picture_keeps_the_panel_s_coordinates() {
        let corners = |turns: u8| {
            let (view_width, view_height) = if turns.is_multiple_of(2) { (720, 1280) } else { (1280, 720) };
            let geometry = Geometry { device_width: 720, device_height: 1280, view_width, view_height, turns };
            let (right, bottom) = (view_width as i32 - 1, view_height as i32 - 1);
            [(0, 0), (right, 0), (right, bottom), (0, bottom)].map(|(x, y)| geometry.to_device(x, y))
        };
        let [top_left, top_right, bottom_right, bottom_left] = [(0, 0), (719, 0), (719, 1279), (0, 1279)];
        assert_eq!(corners(0), [top_left, top_right, bottom_right, bottom_left]);
        assert_eq!(corners(1), [top_right, bottom_right, bottom_left, top_left]);
        assert_eq!(corners(2), [bottom_right, bottom_left, top_left, top_right]);
        assert_eq!(corners(3), [bottom_left, top_left, top_right, bottom_right]);
    }

    #[test]
    fn the_wheel_scrolls_along_the_upright_picture() {
        let geometry =
            |turns| Geometry { device_width: 720, device_height: 1280, view_width: 1, view_height: 1, turns };
        assert_eq!([0, 1, 2, 3].map(|t| geometry(t).downwards(5)), [(0, 5), (-5, 0), (0, -5), (5, 0)]);
        assert_eq!((geometry(0).wheel_step(), geometry(1).wheel_step()), (160, 90));
    }

    #[test]
    fn fractions_of_the_upright_picture_are_panel_points() {
        let geometry = |turns| Geometry { device_width: 720, device_height: 1280, view_width: 1, view_height: 1, turns };
        assert_eq!(geometry(0).at_fraction(0.5, 0.25), (360, 320));
        assert_eq!(geometry(0).at_fraction(1.5, -1.0), (719, 0));
        assert_eq!(geometry(1).at_fraction(0.0, 0.0), (719, 0), "the top left of the upright picture");
    }

    #[test]
    fn keys_and_buttons() {
        assert_eq!(board_key(HostKey::Escape), "KEY_BACK");
        assert_eq!(button_key("recents"), Some("KEY_APPSELECT"));
        assert_eq!(button_key("x"), None);
        assert_eq!(button_key("power"), None);
        assert!(typed('ж') && typed('a') && !typed('\r') && !typed('\u{8}'));
    }

    #[test]
    fn emoji_come_in_two_halves() {
        let mut pending = None;
        assert_eq!(utf16_char(&mut pending, 0xD83D), None);
        assert_eq!(utf16_char(&mut pending, 0xDC4B), Some('👋'));
        assert_eq!(utf16_char(&mut pending, 0x4F60), Some('你'));
        assert_eq!(utf16_char(&mut pending, 0xDC4B), None, "a lone second half is dropped");
    }
}
