//! Visual AZERTY / QWERTY keyboard test helper (foreground only, zero keystroke logging).
//!
//! Each physical slot only tracks whether it has been toggled during the current
//! keyboard test session. No typed word history or sequence is ever recorded.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardLayout {
    Azerty,
    Qwerty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyCapModel {
    pub id: String,
    pub label: String,
    pub row: usize,
    /// Relative key width in tenths of a standard 1u key (10 = 1.0u, 20 = 2.0u, 45 = space).
    pub width_tenths: i32,
    pub tested: bool,
}

#[derive(Debug, Clone)]
pub struct KeyboardTracker {
    pub layout: KeyboardLayout,
    pub keys: Vec<KeyCapModel>,
}

impl KeyboardTracker {
    pub fn new(layout: KeyboardLayout) -> Self {
        Self {
            layout,
            keys: build_layout(layout),
        }
    }

    pub fn set_layout(&mut self, layout: KeyboardLayout) {
        self.layout = layout;
        self.keys = build_layout(layout);
    }

    pub fn reset(&mut self) {
        for key in &mut self.keys {
            key.tested = false;
        }
    }

    pub fn tested_count(&self) -> usize {
        self.keys.iter().filter(|k| k.tested).count()
    }

    pub fn total_count(&self) -> usize {
        self.keys.len()
    }

    /// Marks the corresponding visual keycap as tested from a foreground Slint key event string.
    /// Does not retain order or build any typed text history.
    pub fn mark_from_slint_key_text(&mut self, raw: &str) -> Option<String> {
        let target_id = map_slint_text_to_key_id(self.layout, raw)?;
        if let Some(cap) = self.keys.iter_mut().find(|k| k.id == target_id) {
            cap.tested = true;
            return Some(cap.label.clone());
        }
        None
    }
}

fn cap(id: &str, label: &str, row: usize, width_tenths: i32) -> KeyCapModel {
    KeyCapModel {
        id: id.to_string(),
        label: label.to_string(),
        row,
        width_tenths,
        tested: false,
    }
}

fn build_layout(layout: KeyboardLayout) -> Vec<KeyCapModel> {
    let mut out = Vec::with_capacity(64);

    // Row 0: Esc + numbers + Backspace
    out.push(cap("esc", "Échap", 0, 12));
    match layout {
        KeyboardLayout::Azerty => {
            for (id, lbl) in [
                ("n1", "1 &"),
                ("n2", "2 é"),
                ("n3", "3 \""),
                ("n4", "4 '"),
                ("n5", "5 ("),
                ("n6", "6 -"),
                ("n7", "7 è"),
                ("n8", "8 _"),
                ("n9", "9 ç"),
                ("n0", "0 à"),
                ("sym1", ") °"),
                ("sym2", "= +"),
            ] {
                out.push(cap(id, lbl, 0, 10));
            }
        }
        KeyboardLayout::Qwerty => {
            for (id, lbl) in [
                ("n1", "1 !"),
                ("n2", "2 @"),
                ("n3", "3 #"),
                ("n4", "4 $"),
                ("n5", "5 %"),
                ("n6", "6 ^"),
                ("n7", "7 &"),
                ("n8", "8 *"),
                ("n9", "9 ("),
                ("n0", "0 )"),
                ("sym1", "- _"),
                ("sym2", "= +"),
            ] {
                out.push(cap(id, lbl, 0, 10));
            }
        }
    }
    out.push(cap("backspace", "Retour ⌫", 0, 18));

    // Row 1: Tab + letters
    out.push(cap("tab", "Tab", 1, 14));
    let r1 = match layout {
        KeyboardLayout::Azerty => ["A", "Z", "E", "R", "T", "Y", "U", "I", "O", "P", "^", "$"],
        KeyboardLayout::Qwerty => ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "[", "]"],
    };
    for (idx, lbl) in r1.iter().enumerate() {
        let id = if idx < 10 {
            lbl.to_ascii_lowercase()
        } else {
            format!("r1_{idx}")
        };
        out.push(cap(&id, lbl, 1, 10));
    }
    out.push(cap("enter", "Entrée ↵", 1, 16));

    // Row 2: Caps + home row
    out.push(cap("caps", "VerrMaj", 2, 16));
    let r2 = match layout {
        KeyboardLayout::Azerty => ["Q", "S", "D", "F", "G", "H", "J", "K", "L", "M", "ù"],
        KeyboardLayout::Qwerty => ["A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'"],
    };
    for (idx, lbl) in r2.iter().enumerate() {
        let id = if idx < 10 && lbl.chars().all(|c| c.is_ascii_alphabetic()) {
            lbl.to_ascii_lowercase()
        } else {
            format!("r2_{idx}")
        };
        out.push(cap(&id, lbl, 2, 10));
    }
    out.push(cap("shift_r", "Maj", 2, 14));

    // Row 3: Shift + bottom letters
    out.push(cap("shift_l", "Maj G", 3, 18));
    let r3 = match layout {
        KeyboardLayout::Azerty => ["W", "X", "C", "V", "B", "N", ",", ";", ":", "!"],
        KeyboardLayout::Qwerty => ["Z", "X", "C", "V", "B", "N", "M", ",", ".", "/"],
    };
    for (idx, lbl) in r3.iter().enumerate() {
        let id = if lbl.len() == 1 && lbl.chars().all(|c| c.is_ascii_alphabetic()) {
            lbl.to_ascii_lowercase()
        } else {
            format!("r3_{idx}")
        };
        out.push(cap(&id, lbl, 3, 10));
    }
    out.push(cap("up", "↑", 3, 11));

    // Row 4: Bottom row + arrows
    out.push(cap("ctrl", "Ctrl", 4, 13));
    out.push(cap("alt", "Alt", 4, 13));
    out.push(cap("space", "Espace", 4, 48));
    out.push(cap("left", "←", 4, 11));
    out.push(cap("down", "↓", 4, 11));
    out.push(cap("right", "→", 4, 11));
    out.push(cap("del", "Suppr", 4, 14));

    out
}

fn map_slint_text_to_key_id(layout: KeyboardLayout, raw: &str) -> Option<&'static str> {
    if raw.is_empty() {
        return None;
    }

    // Slint special keys sit in Unicode Private Use Area (U+F700..U+F7FF) and ASCII control chars
    let mut chars = raw.chars();
    if let Some(ch) = chars.next()
        && chars.next().is_none()
    {
        return match ch {
            '\u{0008}' => Some("backspace"),
            '\u{0009}' => Some("tab"),
            '\u{000A}' | '\u{000D}' => Some("enter"),
            '\u{001B}' => Some("esc"),
            '\u{007F}' => Some("del"),
            ' ' => Some("space"),
            // Slint Key enum mappings
            '\u{F700}' => Some("up"),
            '\u{F701}' => Some("down"),
            '\u{F702}' => Some("left"),
            '\u{F703}' => Some("right"),
            '\u{F720}' | '\u{F721}' => Some("shift_l"),
            '\u{F722}' | '\u{F723}' => Some("ctrl"),
            '\u{F724}' | '\u{F725}' => Some("alt"),
            '\u{F729}' => Some("caps"),
            '\u{F728}' => Some("del"),
            // ASCII letters map cleanly across both layouts by letter identity
            'a'..='z' | 'A'..='Z' => match ch.to_ascii_lowercase() {
                'a' => Some("a"),
                'b' => Some("b"),
                'c' => Some("c"),
                'd' => Some("d"),
                'e' => Some("e"),
                'f' => Some("f"),
                'g' => Some("g"),
                'h' => Some("h"),
                'i' => Some("i"),
                'j' => Some("j"),
                'k' => Some("k"),
                'l' => Some("l"),
                'm' => Some("m"),
                'n' => Some("n"),
                'o' => Some("o"),
                'p' => Some("p"),
                'q' => Some("q"),
                'r' => Some("r"),
                's' => Some("s"),
                't' => Some("t"),
                'u' => Some("u"),
                'v' => Some("v"),
                'w' => Some("w"),
                'x' => Some("x"),
                'y' => Some("y"),
                'z' => Some("z"),
                _ => None,
            },
            // Digits & top-row French symbols
            '1' | '&' if matches!(layout, KeyboardLayout::Azerty) => Some("n1"),
            '2' | 'é' if matches!(layout, KeyboardLayout::Azerty) => Some("n2"),
            '3' | '"' if matches!(layout, KeyboardLayout::Azerty) => Some("n3"),
            '4' | '\'' if matches!(layout, KeyboardLayout::Azerty) => Some("n4"),
            '5' | '(' if matches!(layout, KeyboardLayout::Azerty) => Some("n5"),
            '6' | '-' if matches!(layout, KeyboardLayout::Azerty) => Some("n6"),
            '7' | 'è' if matches!(layout, KeyboardLayout::Azerty) => Some("n7"),
            '8' | '_' if matches!(layout, KeyboardLayout::Azerty) => Some("n8"),
            '9' | 'ç' if matches!(layout, KeyboardLayout::Azerty) => Some("n9"),
            '0' | 'à' if matches!(layout, KeyboardLayout::Azerty) => Some("n0"),
            ')' | '°' if matches!(layout, KeyboardLayout::Azerty) => Some("sym1"),
            '=' | '+' => Some("sym2"),
            '1' | '!' if matches!(layout, KeyboardLayout::Qwerty) => Some("n1"),
            '2' | '@' if matches!(layout, KeyboardLayout::Qwerty) => Some("n2"),
            '3' | '#' if matches!(layout, KeyboardLayout::Qwerty) => Some("n3"),
            '4' | '$' if matches!(layout, KeyboardLayout::Qwerty) => Some("n4"),
            '5' | '%' if matches!(layout, KeyboardLayout::Qwerty) => Some("n5"),
            '6' | '^' if matches!(layout, KeyboardLayout::Qwerty) => Some("n6"),
            '7' | '&' if matches!(layout, KeyboardLayout::Qwerty) => Some("n7"),
            '8' | '*' if matches!(layout, KeyboardLayout::Qwerty) => Some("n8"),
            '9' | '(' if matches!(layout, KeyboardLayout::Qwerty) => Some("n9"),
            '0' | ')' if matches!(layout, KeyboardLayout::Qwerty) => Some("n0"),
            '-' | '_' if matches!(layout, KeyboardLayout::Qwerty) => Some("sym1"),
            // Common punctuation across bottom/right rows
            ',' | '?' => Some(match layout {
                KeyboardLayout::Azerty => "r3_6",
                KeyboardLayout::Qwerty => "r3_7",
            }),
            ';' | '.' => Some(match layout {
                KeyboardLayout::Azerty => "r3_7",
                KeyboardLayout::Qwerty => "r3_8",
            }),
            ':' | '/' => Some(match layout {
                KeyboardLayout::Azerty => "r3_8",
                KeyboardLayout::Qwerty => "r3_9",
            }),
            '!' | '§' if matches!(layout, KeyboardLayout::Azerty) => Some("r3_9"),
            '^' | '¨' if matches!(layout, KeyboardLayout::Azerty) => Some("r1_10"),
            '$' | '£' if matches!(layout, KeyboardLayout::Azerty) => Some("r1_11"),
            '[' | '{' if matches!(layout, KeyboardLayout::Qwerty) => Some("r1_10"),
            ']' | '}' if matches!(layout, KeyboardLayout::Qwerty) => Some("r1_11"),
            'ù' | '%' if matches!(layout, KeyboardLayout::Azerty) => Some("r2_10"),
            '\'' | '"' if matches!(layout, KeyboardLayout::Qwerty) => Some("r2_10"),
            _ => None,
        };
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn azerty_and_qwerty_have_unique_ids_and_track_keys() {
        for layout in [KeyboardLayout::Azerty, KeyboardLayout::Qwerty] {
            let mut tracker = KeyboardTracker::new(layout);
            assert!(tracker.total_count() >= 55);
            let unique: HashSet<_> = tracker.keys.iter().map(|k| k.id.as_str()).collect();
            assert_eq!(unique.len(), tracker.total_count());

            assert!(tracker.mark_from_slint_key_text("a").is_some());
            assert!(tracker.mark_from_slint_key_text(" ").is_some());
            assert!(tracker.mark_from_slint_key_text("\u{000D}").is_some());
            assert_eq!(tracker.tested_count(), 3);

            tracker.reset();
            assert_eq!(tracker.tested_count(), 0);
        }
    }

    #[test]
    fn azerty_maps_french_top_row_chars_without_logging_history() {
        let mut tracker = KeyboardTracker::new(KeyboardLayout::Azerty);
        assert_eq!(
            tracker.mark_from_slint_key_text("é").as_deref(),
            Some("2 é")
        );
        assert_eq!(
            tracker.mark_from_slint_key_text("ç").as_deref(),
            Some("9 ç")
        );
    }
}
