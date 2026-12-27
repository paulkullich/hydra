// Hydra uses simple case conversion: one scalar in, one scalar out.
pub fn change_case(c: char, upper: bool) -> char {
    fn single(mut iter: impl Iterator<Item = char>, fallback: char) -> char {
        let first = iter.next().unwrap_or(fallback);
        if iter.next().is_none() {
            first
        } else {
            fallback
        }
    }
    match (upper, c as u32) {
        (false, 0x130) => 'i',
        (true, p @ 0x1f80..=0x1faf) => char::from_u32(p | 8).unwrap_or(c),
        (true, 0x1fb3 | 0x1fc3 | 0x1ff3) => char::from_u32(c as u32 + 9).unwrap_or(c),
        (true, _) => single(c.to_uppercase(), c),
        (false, _) => single(c.to_lowercase(), c),
    }
}

// Unicode 16 decimal-digit blocks (Nd), indexed by their zero code point.
// Unlike is_numeric, this excludes fractions and Roman numerals.
fn digit(c: char) -> Option<i64> {
    if c.is_ascii() {
        return c.to_digit(10).map(i64::from);
    }
    const ZERO: &[u32] = &[
        1632, 1776, 1984, 2406, 2534, 2662, 2790, 2918, 3046, 3174, 3302, 3430, 3558, 3664, 3792,
        3872, 4160, 4240, 6112, 6160, 6470, 6608, 6784, 6800, 6992, 7088, 7232, 7248, 42528, 43216,
        43264, 43472, 43504, 43600, 44016, 65296, 66720, 68912, 68928, 69734, 69872, 69942, 70096,
        70384, 70736, 70864, 71248, 71360, 71376, 71386, 71472, 71904, 72016, 72688, 72784, 73040,
        73120, 73552, 90416, 92768, 92864, 93008, 93552, 118000, 120782, 120792, 120802, 120812,
        120822, 123200, 123632, 124144, 124401, 125264, 130032,
    ];
    let p = c as u32;
    let i = ZERO.partition_point(|z| *z <= p).checked_sub(1)?;
    let n = p - ZERO[i];
    (n < 10).then_some(n.into())
}

pub fn parse(s: &str) -> Option<i64> {
    let s = s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}'));
    let negative = s.starts_with('-');
    let mut previous_digit = false;
    let mut count = 0;
    let mut value = 0i64;
    for c in s.strip_prefix(['+', '-']).unwrap_or(s).chars() {
        if c == '_' && previous_digit {
            previous_digit = false;
            continue;
        }
        let n = digit(c)?;
        count += 1;
        if count > 4300 {
            return None;
        }
        value = value
            .checked_mul(10)?
            .checked_add(if negative { -n } else { n })?;
        previous_digit = true;
    }
    previous_digit.then_some(value)
}

// Hydra literal syntax uses decimal Unicode escapes. An empty escape
// separates an escaped code point from a following digit.
pub fn quote(s: &str) -> String {
    const CONTROL: [&str; 32] = [
        "NUL", "SOH", "STX", "ETX", "EOT", "ENQ", "ACK", "a", "b", "t", "n", "v", "f", "r", "SO",
        "SI", "DLE", "DC1", "DC2", "DC3", "DC4", "NAK", "SYN", "ETB", "CAN", "EM", "SUB", "ESC",
        "FS", "GS", "RS", "US",
    ];
    let mut result = String::from("\"");
    let mut numeric = false;
    for c in s.chars() {
        if numeric && digit(c).is_some() {
            result.push_str("\\&")
        }
        numeric = false;
        match c {
            '"' | '\\' => {
                result.push('\\');
                result.push(c)
            }
            '\0'..='\x1f' => {
                result.push('\\');
                result.push_str(CONTROL[c as usize])
            }
            '\x7f' => result.push_str("\\DEL"),
            c if c.is_ascii() => result.push(c),
            c => {
                result.push('\\');
                result.push_str(&(c as u32).to_string());
                numeric = true;
            }
        }
    }
    result.push('"');
    result
}
