//! Full-string recognition for the generated packaging validator.
use crate::Str;

pub fn matches(pattern: Str, input: Str) -> bool {
    regex::Regex::new(&format!(r"\A(?:{})\z", pattern.as_str()))
        .is_ok_and(|re| re.is_match(input.as_str()))
}

#[test]
fn anchored_including_alternation() {
    for (pattern, text, expected) in [("a|b","ab",false), ("^a$","a",true), ("(","a",false)] {
        assert_eq!(matches(pattern.into(), text.into()), expected);
    }
}
