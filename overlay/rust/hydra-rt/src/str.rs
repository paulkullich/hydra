use std::fmt;
use std::ops::Deref;
use std::rc::Rc;

/// A Hydra string: immutable UTF-8 text which shares its storage.
///
/// Generated code clones a local on every use, so a clone must be cheap.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Str(Rc<str>);

impl Str {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Deref for Str {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl Default for Str {
    fn default() -> Self {
        Str::from("")
    }
}

impl From<&str> for Str {
    fn from(s: &str) -> Self {
        Str(Rc::from(s))
    }
}

impl From<String> for Str {
    fn from(s: String) -> Self {
        Str(Rc::from(s))
    }
}

impl FromIterator<char> for Str {
    fn from_iter<I: IntoIterator<Item = char>>(cs: I) -> Self {
        Str::from(String::from_iter(cs))
    }
}

impl PartialEq<str> for Str {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for Str {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl fmt::Display for Str {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_str(), f)
    }
}

impl fmt::Debug for Str {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behaves_as_text() {
        let s = Str::from("é→");
        assert_eq!(s, "é→");
        assert_eq!(s, s.chars().collect::<Str>());
        assert_eq!(format!("{s} {s:?}"), "é→ \"é→\"");
        assert!(Str::default() < s && Str::from("b") < Str::from("á"));
        assert!(std::ptr::eq(s.as_str(), s.clone().as_str()));
    }
}
