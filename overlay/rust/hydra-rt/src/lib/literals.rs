//! `hydra.core.lib.literals`

use crate::{BigInt, Decimal, List, Str, F32, F64};

/// Standard base64 (RFC 4648). Characters outside its alphabet are ignored.
///
/// Panics if a group of characters is incomplete, for there is no such binary.
pub fn base64_to_binary(s: Str) -> List<u8> {
    let mut out = Vec::new();
    let (mut bits, mut held, mut chars) = (0u32, 0, 0);
    for c in s.bytes().take_while(|c| *c != b'=') {
        let Some(v) = BASE64.iter().position(|b| *b == c) else { continue };
        bits = bits << 6 | v as u32;
        held += 6;
        chars += 1;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    let padding = s.bytes().filter(|c| *c == b'=').count();
    assert!(chars % 4 != 1 && padding >= (4 - chars % 4) % 4, "invalid base64: {s:?}");
    List::new(out)
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn bigint_to_decimal(x: BigInt) -> Decimal {
    Decimal::new(x, 0)
}

pub fn binary_to_base64(b: List<u8>) -> Str {
    let bytes: Vec<u8> = b.iter().copied().collect();
    let mut out = String::new();
    for group in bytes.chunks(3) {
        let bits = group.iter().fold(0, |acc, b| acc << 8 | u32::from(*b)) << (8 * (3 - group.len()));
        for i in 0..4 {
            let digit = BASE64[(bits >> (18 - 6 * i)) as usize % 64];
            out.push(if i <= group.len() { digit as char } else { '=' });
        }
    }
    out.into()
}

/// Truncates toward zero.
pub fn decimal_to_bigint(x: Decimal) -> BigInt {
    x.round_even()
}

pub fn decimal_to_float32(x: Decimal) -> F32 {
    F32(x.to_f32())
}

pub fn decimal_to_float64(x: Decimal) -> F64 {
    F64(x.to_f64())
}

/// The shortest decimal which reads back as `x`.
///
/// Panics if `x` is infinite or not a number, for there is no such decimal.
pub fn float32_to_decimal(x: F32) -> Decimal {
    Decimal::from_shortest(&format!("{:e}", x.0)).expect("a finite float")
}

pub fn float32_to_float64(x: F32) -> F64 {
    F64(f64::from(x.0))
}

/// See [`float32_to_decimal`].
pub fn float64_to_decimal(x: F64) -> Decimal {
    Decimal::from_shortest(&format!("{:e}", x.0)).expect("a finite float")
}

pub fn float64_to_float32(x: F64) -> F32 {
    F32(x.0 as f32)
}

macro_rules! integers {
    ($($t:ty, $widen:ident, $narrow:ident, $parse:ident, $print:ident;)*) => {$(
        pub fn $widen(x: $t) -> BigInt {
            x.into()
        }

        /// Out of range, the value wraps as in two's complement.
        pub fn $narrow(x: BigInt) -> $t {
            x.low_bits() as $t
        }

        /// Accepts an optional `-` and digits, if the number is in range.
        pub fn $parse(s: Str) -> Option<$t> {
            <$t>::try_from(&s.parse::<BigInt>().ok()?).ok()
        }

        pub fn $print(x: $t) -> Str {
            x.to_string().into()
        }
    )*};
}
integers! {
    i8, int8_to_bigint, bigint_to_int8, parse_int8, print_int8;
    i16, int16_to_bigint, bigint_to_int16, parse_int16, print_int16;
    i32, int32_to_bigint, bigint_to_int32, parse_int32, print_int32;
    i64, int64_to_bigint, bigint_to_int64, parse_int64, print_int64;
    u8, uint8_to_bigint, bigint_to_uint8, parse_uint8, print_uint8;
    u16, uint16_to_bigint, bigint_to_uint16, parse_uint16, print_uint16;
    u32, uint32_to_bigint, bigint_to_uint32, parse_uint32, print_uint32;
    u64, uint64_to_bigint, bigint_to_uint64, parse_uint64, print_uint64;
}

pub fn parse_bigint(s: Str) -> Option<BigInt> {
    s.parse().ok()
}

/// Keeps every digit, so that `1.10` and `1.1` are different.
pub fn parse_decimal(s: Str) -> Option<Decimal> {
    s.parse().ok()
}

/// Accepts what `print_float32` prints, and any other decimal number.
pub fn parse_float32(s: Str) -> Option<F32> {
    s.parse().ok().map(F32)
}

/// See [`parse_float32`].
pub fn parse_float64(s: Str) -> Option<F64> {
    s.parse().ok().map(F64)
}

pub fn print_bigint(x: BigInt) -> Str {
    x.to_string().into()
}

pub fn print_boolean(x: bool) -> Str {
    x.to_string().into()
}

pub fn print_decimal(x: Decimal) -> Str {
    x.to_string().into()
}

pub fn print_float32(x: F32) -> Str {
    print_float(x.0.into(), &format!("{:e}", x.0))
}

pub fn print_float64(x: F64) -> Str {
    print_float(x.0, &format!("{:e}", x.0))
}

// The notation of Haskell's `show`: positional from 0.1 to 10^7, and otherwise
// scientific, always with a digit after the point. `shortest` is the shortest
// scientific form which reads back as the number, such as `1.5e-7`.
fn print_float(x: f64, shortest: &str) -> Str {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if x == 0.0 || (0.1..1e7).contains(&x.abs()) {
        // `{:e}` keeps no zeros, so neither does this, whatever the width.
        let text = shortest.parse::<f64>().expect("a printed float").to_string();
        return if text.contains('.') { text } else { text + ".0" }.into();
    }
    let (digits, exponent) = shortest.split_once('e').expect("scientific notation");
    let point = if digits.contains('.') { "" } else { ".0" };
    format!("{digits}{point}e{exponent}").into()
}

/// A string literal in Haskell's notation.
pub fn print_string(s: Str) -> Str {
    const CONTROLS: [&str; 32] = [
        "NUL", "SOH", "STX", "ETX", "EOT", "ENQ", "ACK", "a", "b", "t", "n", "v", "f", "r", "SO", "SI",
        "DLE", "DC1", "DC2", "DC3", "DC4", "NAK", "SYN", "ETB", "CAN", "EM", "SUB", "ESC", "FS", "GS", "RS", "US",
    ];
    let mut out = String::from("\"");
    let mut after_number = false;
    for c in s.chars() {
        if after_number && c.is_ascii_digit() {
            // Ends the number, which would otherwise take in this digit.
            out.push_str("\\&");
        }
        after_number = !c.is_ascii();
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\u{7f}' => out.push_str("\\DEL"),
            '\0'..='\u{1f}' => out.extend(["\\", CONTROLS[c as usize]]),
            ' '..='~' => out.push(c),
            _ => out.push_str(&format!("\\{}", c as u32)),
        }
    }
    out.push('"');
    out.into()
}
