//! `hydra.core.lib.chars`

use super::marks;
use crate::Str;

// Code points are signed in Hydra; an invalid one has no properties.
fn test(c: i32, f: impl Fn(char) -> bool) -> bool {
    u32::try_from(c)
        .ok()
        .and_then(char::from_u32)
        .is_some_and(f)
}

pub fn is_alpha(c: i32) -> bool {
    test(c, |c| {
        c.is_alphabetic() && !c.is_numeric() && !marks::contains(c)
    })
}

pub fn is_alpha_num(c: i32) -> bool {
    test(c, |c| c.is_alphanumeric() && !marks::contains(c))
}

/// Unlike Unicode's own property, Hydra's excludes U+0085 (next line).
pub fn is_space(c: i32) -> bool {
    test(c, |c| c.is_whitespace() && c != '\u{85}')
}

pub fn is_upper(c: i32) -> bool {
    test(c, char::is_uppercase)
}

// Hydra maps one character to one character, but the standard library has only
// the full mappings. Where a full mapping is longer, the character stays as it
// is, except for the few whose simple mapping differs from it.

pub(super) fn lower(s: &str) -> Str {
    s.chars()
        .map(|c| match c {
            '\u{130}' => 'i',
            c => single(c.to_lowercase()).unwrap_or(c),
        })
        .collect()
}

pub(super) fn upper(s: &str) -> Str {
    s.chars()
        .map(|c| match c {
            // Greek letters with iota subscript, to the form with a capital iota.
            '\u{1f80}'..='\u{1f87}' | '\u{1f90}'..='\u{1f97}' | '\u{1fa0}'..='\u{1fa7}' => {
                shift(c, 8)
            }
            '\u{1fb3}' | '\u{1fc3}' | '\u{1ff3}' => shift(c, 9),
            c => single(c.to_uppercase()).unwrap_or(c),
        })
        .collect()
}

fn shift(c: char, by: u32) -> char {
    char::from_u32(c as u32 + by).unwrap_or(c)
}

fn single(mut mapped: impl Iterator<Item = char>) -> Option<char> {
    mapped.next().filter(|_| mapped.next().is_none())
}

pub fn to_lower(c: i32) -> i32 {
    char::from_u32(c as u32)
        .and_then(|ch| lower(&ch.to_string()).chars().next())
        .map_or(c, |ch| ch as i32)
}
