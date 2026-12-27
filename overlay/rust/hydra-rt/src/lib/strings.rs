//! `hydra.core.lib.strings`

//!
//! Positions and lengths count code points.

use super::chars;
use crate::{List, Str};

pub fn char_at(i: i32, s: Str) -> Option<i32> {
    s.chars().nth(usize::try_from(i).ok()?).map(|c| c as i32)
}

pub fn concat(xs: List<Str>) -> Str {
    xs.iter().map(Str::as_str).collect::<String>().into()
}

pub fn concat2(a: Str, b: Str) -> Str {
    [a.as_str(), b.as_str()].concat().into()
}

/// Panics if a number is not a Unicode scalar value, for there is no such string.
pub fn from_list(cs: List<i32>) -> Str {
    cs.iter()
        .map(|c| u32::try_from(*c).ok().and_then(char::from_u32).unwrap_or_else(|| panic!("invalid code point: {c}")))
        .collect()
}

pub fn is_empty(s: Str) -> bool {
    s.is_empty()
}

pub fn join(sep: Str, xs: List<Str>) -> Str {
    xs.iter().map(Str::as_str).collect::<Vec<_>>().join(&sep).into()
}

pub fn length(s: Str) -> i32 {
    s.chars().count() as i32
}

pub fn split_on(sep: Str, s: Str) -> List<Str> {
    if sep.is_empty() {
        // As in Haskell: "abc" gives "", "a", "b", "c".
        let chars = s.chars().map(|c| Str::from(c.to_string()));
        return std::iter::once(Str::default()).chain(chars).collect();
    }
    s.split(sep.as_str()).map(Str::from).collect()
}

pub fn to_list(s: Str) -> List<i32> {
    s.chars().map(|c| c as i32).collect()
}

pub fn to_lower(s: Str) -> Str {
    chars::lower(&s)
}

pub fn to_upper(s: Str) -> Str {
    chars::upper(&s)
}
