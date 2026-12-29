// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Key maps of the board's keyboard: the US layout's characters and Linux key names
//! (`linux/input-event-codes.h`). Android's `Generic.kl` maps KEY_HOMEPAGE to HOME, KEY_BACK to BACK,
//! KEY_APPSELECT to APP_SWITCH; KEY_HOME is MOVE_HOME there.

pub const KEY_LEFTSHIFT: u16 = 42;

const ROWS: [(&str, u16); 4] = [
    ("1234567890", 2),
    ("qwertyuiop", 16),
    ("asdfghjkl", 30),
    ("zxcvbnm", 44),
];
const MARKS: [(char, u16); 14] = [
    (' ', 57),
    ('-', 12),
    ('=', 13),
    ('.', 52),
    (',', 51),
    ('/', 53),
    (';', 39),
    ('\'', 40),
    ('\n', 28),
    ('\t', 15),
    ('[', 26),
    (']', 27),
    ('\\', 43),
    ('`', 41),
];
/// Characters typed with shift, and the key's own character.
const SHIFTED: [(char, char); 21] = [
    ('!', '1'),
    ('@', '2'),
    ('#', '3'),
    ('$', '4'),
    ('%', '5'),
    ('^', '6'),
    ('&', '7'),
    ('*', '8'),
    ('(', '9'),
    (')', '0'),
    ('?', '/'),
    (':', ';'),
    ('"', '\''),
    ('_', '-'),
    ('+', '='),
    ('<', ','),
    ('>', '.'),
    ('{', '['),
    ('}', ']'),
    ('|', '\\'),
    ('~', '`'),
];

/// Linux key names the LVMP `input.key` methods take (besides `KEY_<letter or digit>`).
pub const NAMED_KEYS: &[(&str, u16)] = &[
    ("KEY_ESC", 1),
    ("KEY_BACKSPACE", 14),
    ("KEY_TAB", 15),
    ("KEY_ENTER", 28),
    ("KEY_LEFTCTRL", 29),
    ("KEY_LEFTSHIFT", 42),
    ("KEY_RIGHTSHIFT", 54),
    ("KEY_LEFTALT", 56),
    ("KEY_SPACE", 57),
    ("KEY_CAPSLOCK", 58),
    ("KEY_F1", 59),
    ("KEY_F2", 60),
    ("KEY_F3", 61),
    ("KEY_F4", 62),
    ("KEY_F5", 63),
    ("KEY_F6", 64),
    ("KEY_F7", 65),
    ("KEY_F8", 66),
    ("KEY_F9", 67),
    ("KEY_F10", 68),
    ("KEY_F11", 87),
    ("KEY_F12", 88),
    ("KEY_RIGHTCTRL", 97),
    ("KEY_RIGHTALT", 100),
    ("KEY_HOME", 102),
    ("KEY_UP", 103),
    ("KEY_PAGEUP", 104),
    ("KEY_LEFT", 105),
    ("KEY_RIGHT", 106),
    ("KEY_END", 107),
    ("KEY_DOWN", 108),
    ("KEY_PAGEDOWN", 109),
    ("KEY_INSERT", 110),
    ("KEY_DELETE", 111),
    ("KEY_MUTE", 113),
    ("KEY_VOLUMEDOWN", 114),
    ("KEY_VOLUMEUP", 115),
    ("KEY_POWER", 116),
    ("KEY_LEFTMETA", 125),
    ("KEY_RIGHTMETA", 126),
    ("KEY_MENU", 139),
    ("KEY_SLEEP", 142),
    ("KEY_WAKEUP", 143),
    ("KEY_BACK", 158),
    ("KEY_PLAYPAUSE", 164),
    ("KEY_NEXTSONG", 163),
    ("KEY_PREVIOUSSONG", 165),
    ("KEY_HOMEPAGE", 172),
    ("KEY_CAMERA", 212),
    ("KEY_SEARCH", 217),
    ("KEY_BRIGHTNESSDOWN", 224),
    ("KEY_BRIGHTNESSUP", 225),
    ("KEY_APPSELECT", 580),
];

/// The key of an unshifted US-layout character (`KEY_CODES` of the Python runtime).
pub fn key_code(c: char) -> Option<u16> {
    for (row, first) in ROWS {
        if let Some(at) = row.chars().position(|key| key == c) {
            return u16::try_from(at).ok().map(|at| first + at);
        }
    }
    MARKS
        .iter()
        .find(|(mark, _)| *mark == c)
        .map(|(_, code)| *code)
}

/// The Linux key of a name: [`NAMED_KEYS`], `KEY_<A-Z or 0-9>`.
pub fn linux_key(name: &str) -> Option<u16> {
    if let Some((_, code)) = NAMED_KEYS.iter().find(|(known, _)| *known == name) {
        return Some(*code);
    }
    let mut rest = name.strip_prefix("KEY_")?.chars();
    let (Some(c), None) = (rest.next(), rest.next()) else {
        return None;
    };
    if c.is_ascii_uppercase() || c.is_ascii_digit() {
        return key_code(c.to_ascii_lowercase());
    }
    None
}

/// The key and shift of a character, when the US layout types it.
pub fn typed(c: char) -> Option<(u16, bool)> {
    if let Some((_, base)) = SHIFTED.iter().find(|(shifted, _)| *shifted == c) {
        return key_code(*base).map(|code| (code, true));
    }
    let mut lower = c.to_lowercase();
    let (Some(base), None) = (lower.next(), lower.next()) else {
        return None;
    };
    key_code(base).map(|code| (code, c.is_uppercase()))
}

/// Characters of `text` the US layout has no key for (they need the agent's text path).
pub fn untypeable(text: &str) -> String {
    text.chars().filter(|&c| typed(c).is_none()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_us_layout() {
        assert_eq!(key_code('1'), Some(2));
        assert_eq!(key_code('0'), Some(11));
        assert_eq!(key_code('q'), Some(16));
        assert_eq!(key_code('m'), Some(50));
        assert_eq!(key_code('\n'), Some(28));
        assert_eq!(typed('A'), Some((30, true)));
        assert_eq!(typed('?'), Some((53, true)));
        assert_eq!(typed('a'), Some((30, false)));
        assert_eq!(typed('é'), None);
        assert_eq!(untypeable("Hello, World!"), "");
        assert_eq!(untypeable("Привет, 你好 👋"), "Привет你好👋");
    }

    #[test]
    fn linux_key_names() {
        assert_eq!(linux_key("KEY_WAKEUP"), Some(143));
        assert_eq!(linux_key("KEY_APPSELECT"), Some(580));
        assert_eq!(linux_key("KEY_F10"), Some(68));
        assert_eq!(linux_key("KEY_A"), Some(30));
        assert_eq!(linux_key("KEY_7"), Some(8));
        assert_eq!(linux_key("KEY_SPACE"), Some(57));
        assert_eq!(linux_key("KEY_a"), None);
        assert_eq!(linux_key("KEY_AB"), None);
        assert_eq!(linux_key("KEY_DOT"), None);
        assert_eq!(NAMED_KEYS.len(), 53);
    }
}
