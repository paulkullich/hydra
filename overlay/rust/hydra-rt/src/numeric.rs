//! Arbitrary-precision numbers, without dependencies.
//!
//! The kernel uses them to hold, convert and print literals, so the algorithms
//! are the simple quadratic ones.

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseNumberError;

impl fmt::Display for ParseNumberError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a number")
    }
}

impl std::error::Error for ParseNumberError {}

/// An arbitrary-precision integer.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct BigInt {
    // Zero is never negative, and the magnitude has no leading (final) zeros.
    negative: bool,
    magnitude: Vec<u32>,
}

// Magnitudes: base 2^32 digits, least significant first.
mod magnitude {
    use std::cmp::Ordering;

    pub fn trim(a: &mut Vec<u32>) {
        while a.last() == Some(&0) {
            a.pop();
        }
    }

    pub fn compare(a: &[u32], b: &[u32]) -> Ordering {
        a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev()))
    }

    pub fn add(a: &[u32], b: &[u32]) -> Vec<u32> {
        let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
        let mut out = Vec::with_capacity(a.len() + 1);
        let mut carry = 0;
        for (i, x) in a.iter().enumerate() {
            let sum = u64::from(*x) + u64::from(b.get(i).copied().unwrap_or(0)) + carry;
            out.push(sum as u32);
            carry = sum >> 32;
        }
        out.push(carry as u32);
        trim(&mut out);
        out
    }

    // Requires a >= b.
    pub fn sub(a: &[u32], b: &[u32]) -> Vec<u32> {
        let mut out = Vec::with_capacity(a.len());
        let mut borrow = false;
        for (i, x) in a.iter().enumerate() {
            let (d, b1) = x.overflowing_sub(b.get(i).copied().unwrap_or(0));
            let (d, b2) = d.overflowing_sub(u32::from(borrow));
            out.push(d);
            borrow = b1 || b2;
        }
        trim(&mut out);
        out
    }

    pub fn mul(a: &[u32], b: &[u32]) -> Vec<u32> {
        let mut out = vec![0; a.len() + b.len()];
        for (i, x) in a.iter().enumerate() {
            let mut carry = 0;
            for (j, y) in b.iter().enumerate() {
                let t = u64::from(*x) * u64::from(*y) + u64::from(out[i + j]) + carry;
                out[i + j] = t as u32;
                carry = t >> 32;
            }
            out[i + b.len()] = carry as u32;
        }
        trim(&mut out);
        out
    }

    /// Divide in place by a single digit, and return the remainder.
    pub fn div_small(a: &mut Vec<u32>, d: u32) -> u32 {
        let mut rem = 0;
        for x in a.iter_mut().rev() {
            let t = (rem << 32) | u64::from(*x);
            *x = (t / u64::from(d)) as u32;
            rem = t % u64::from(d);
        }
        trim(a);
        rem as u32
    }

    /// Quotient and remainder of long division (Knuth, algorithm D). Requires b != 0.
    pub fn div_rem(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
        if compare(a, b) == Ordering::Less {
            return (Vec::new(), a.to_vec());
        }
        if let [d] = b {
            let mut q = a.to_vec();
            let mut r = vec![div_small(&mut q, *d)];
            trim(&mut r);
            return (q, r);
        }
        // Scale both so that the divisor's leading digit is at least half the base.
        let shift = b[b.len() - 1].leading_zeros();
        let b = shift_left(b, shift);
        let mut a = shift_left(a, shift);
        a.push(0);
        let n = b.len();
        let (top, next) = (u64::from(b[n - 1]), u64::from(b[n - 2]));
        let mut q = vec![0; a.len() - n];
        for j in (0..q.len()).rev() {
            let head = (u64::from(a[j + n]) << 32) | u64::from(a[j + n - 1]);
            let (mut guess, mut rest) = (head / top, head % top);
            while guess >> 32 != 0 || guess * next > (rest << 32 | u64::from(a[j + n - 2])) {
                guess -= 1;
                rest += top;
                if rest >> 32 != 0 {
                    break;
                }
            }
            let (mut carry, mut borrow) = (0, false);
            for i in 0..=n {
                let t = guess * u64::from(b.get(i).copied().unwrap_or(0)) + carry;
                carry = t >> 32;
                let (d, b1) = a[i + j].overflowing_sub(t as u32);
                let (d, b2) = d.overflowing_sub(u32::from(borrow));
                a[i + j] = d;
                borrow = b1 || b2;
            }
            if borrow {
                // The guess was one too large: add the divisor back.
                guess -= 1;
                let mut carry = 0;
                for i in 0..=n {
                    let t = u64::from(a[i + j]) + u64::from(b.get(i).copied().unwrap_or(0)) + carry;
                    a[i + j] = t as u32;
                    carry = t >> 32;
                }
            }
            q[j] = guess as u32;
        }
        trim(&mut q);
        trim(&mut a);
        // Undo the scaling of the remainder.
        if shift > 0 {
            for i in 0..a.len() {
                let above = a.get(i + 1).copied().unwrap_or(0);
                a[i] = a[i] >> shift | above << (32 - shift);
            }
            trim(&mut a);
        }
        (q, a)
    }

    fn shift_left(a: &[u32], shift: u32) -> Vec<u32> {
        let mut out = mul(a, &[1 << shift]);
        trim(&mut out);
        out
    }
}

impl BigInt {
    fn new(negative: bool, magnitude: Vec<u32>) -> Self {
        BigInt { negative: negative && !magnitude.is_empty(), magnitude }
    }

    pub fn is_zero(&self) -> bool {
        self.magnitude.is_empty()
    }

    pub fn is_negative(&self) -> bool {
        self.negative
    }

    fn negate(&self) -> Self {
        BigInt::new(!self.negative, self.magnitude.clone())
    }

    pub fn plus(&self, other: &Self) -> Self {
        if self.negative == other.negative {
            return BigInt::new(self.negative, magnitude::add(&self.magnitude, &other.magnitude));
        }
        match magnitude::compare(&self.magnitude, &other.magnitude) {
            Ordering::Less => BigInt::new(other.negative, magnitude::sub(&other.magnitude, &self.magnitude)),
            _ => BigInt::new(self.negative, magnitude::sub(&self.magnitude, &other.magnitude)),
        }
    }

    pub fn minus(&self, other: &Self) -> Self {
        self.plus(&other.negate())
    }

    pub fn times(&self, other: &Self) -> Self {
        BigInt::new(self.negative != other.negative, magnitude::mul(&self.magnitude, &other.magnitude))
    }

    /// Quotient rounded toward zero, and the remainder, which has the sign of
    /// the dividend. None if the divisor is zero.
    pub fn div_rem(&self, other: &Self) -> Option<(Self, Self)> {
        if other.is_zero() {
            return None;
        }
        let (q, r) = magnitude::div_rem(&self.magnitude, &other.magnitude);
        Some((BigInt::new(self.negative != other.negative, q), BigInt::new(self.negative, r)))
    }

    /// Quotient rounded toward negative infinity, and the remainder, which has
    /// the sign of the divisor. None if the divisor is zero.
    pub fn div_mod(&self, other: &Self) -> Option<(Self, Self)> {
        let (q, r) = self.div_rem(other)?;
        if r.is_zero() || r.negative == other.negative {
            Some((q, r))
        } else {
            Some((q.minus(&BigInt::from(1i64)), r.plus(other)))
        }
    }

    fn power_of_ten(n: u32) -> Self {
        let mut out = vec![1];
        for _ in 0..n / 9 {
            out = magnitude::mul(&out, &[1_000_000_000]);
        }
        BigInt::new(false, magnitude::mul(&out, &[10u32.pow(n % 9)]))
    }

    /// The low 64 bits of the two's-complement representation.
    pub fn low_bits(&self) -> u64 {
        let digit = |i: usize| u64::from(self.magnitude.get(i).copied().unwrap_or(0));
        let low = digit(1) << 32 | digit(0);
        if self.negative {
            low.wrapping_neg()
        } else {
            low
        }
    }

    // The digits of the magnitude; zero is "0".
    fn digits(&self) -> String {
        let mut rest = self.magnitude.clone();
        let mut groups = Vec::new();
        while !rest.is_empty() {
            groups.push(magnitude::div_small(&mut rest, 1_000_000_000));
        }
        let mut out = groups.pop().unwrap_or(0).to_string();
        for g in groups.iter().rev() {
            out.push_str(&format!("{g:09}"));
        }
        out
    }
}

macro_rules! from_integer {
    ($($t:ty)*) => {$(
        impl From<$t> for BigInt {
            fn from(x: $t) -> Self {
                let x = i128::from(x);
                let m = x.unsigned_abs();
                let mut digits = vec![m as u32, (m >> 32) as u32];
                magnitude::trim(&mut digits);
                BigInt::new(x < 0, digits)
            }
        }

        // The conversion checks the range; for wrapping, see `low_bits`.
        impl TryFrom<&BigInt> for $t {
            type Error = ParseNumberError;
            fn try_from(x: &BigInt) -> Result<Self, Self::Error> {
                let y = x.low_bits() as $t;
                if BigInt::from(y) == *x { Ok(y) } else { Err(ParseNumberError) }
            }
        }
    )*};
}
from_integer!(i8 i16 i32 i64 u8 u16 u32 u64);

/// An optional `-`, then one or more digits.
impl FromStr for BigInt {
    type Err = ParseNumberError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (negative, digits) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ParseNumberError);
        }
        let mut out = Vec::new();
        // Groups of nine digits, of which the first may be shorter.
        let (first, rest) = digits.split_at(digits.len() % 9);
        for i in (0..=rest.len() / 9).filter(|i| *i > 0 || !first.is_empty()) {
            let group = if i == 0 { first } else { &rest[9 * (i - 1)..9 * i] };
            let group = group.parse::<u32>().map_err(|_| ParseNumberError)?;
            out = magnitude::add(&magnitude::mul(&out, &[1_000_000_000]), &[group]);
        }
        Ok(BigInt::new(negative, out))
    }
}

impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.negative { "-" } else { "" })?;
        f.write_str(&self.digits())
    }
}

impl fmt::Debug for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl PartialOrd for BigInt {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BigInt {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => magnitude::compare(&self.magnitude, &other.magnitude),
            (true, true) => magnitude::compare(&other.magnitude, &self.magnitude),
        }
    }
}

/// An arbitrary-precision decimal: `coefficient * 10^-scale`.
///
/// The scale is part of the value: `1.10` and `1.1` are equal as numbers but
/// are different decimals, and `1.1` comes first. There is no negative zero.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Decimal {
    coefficient: BigInt,
    scale: i32,
}

impl Decimal {
    pub fn new(coefficient: BigInt, scale: i32) -> Self {
        Decimal { coefficient, scale }
    }

    pub fn coefficient(&self) -> &BigInt {
        &self.coefficient
    }

    pub fn scale(&self) -> i32 {
        self.scale
    }

    /// Round to the closest integer, breaking ties toward the even integer.
    pub fn round_even(&self) -> BigInt {
        if self.scale <= 0 { return self.truncate(); }
        let divisor = BigInt::power_of_ten(self.scale as u32);
        let (q, r) = self.coefficient.div_rem(&divisor).unwrap();
        let magnitude = if r.is_negative() {r.negate()} else {r};
        let twice = magnitude.plus(&magnitude);
        if twice > divisor || (twice == divisor && q.low_bits() & 1 != 0) {
            q.plus(&BigInt::from(if self.coefficient.is_negative() {-1} else {1}))
        } else {q}
    }

    /// The whole part: any fraction is discarded.
    pub fn truncate(&self) -> BigInt {
        let power = BigInt::power_of_ten(self.scale.unsigned_abs());
        if self.scale <= 0 {
            return self.coefficient.times(&power);
        }
        self.coefficient.div_rem(&power).map(|(q, _)| q).unwrap_or_default()
    }

    /// The same number with the smallest scale which can hold it; may be negative.
    fn minimal(self) -> Self {
        let digits = self.coefficient.digits();
        let zeros = digits.len() - digits.trim_end_matches('0').len();
        if self.coefficient.is_zero() || zeros == 0 {
            let scale = if self.coefficient.is_zero() { 0 } else { self.scale };
            return Decimal { scale, ..self };
        }
        let coefficient = Decimal::new(self.coefficient, zeros as i32).truncate();
        Decimal { coefficient, scale: self.scale - zeros as i32 }
    }

    /// The shortest decimal which reads back as the given float, which is what
    /// `{:e}` prints. None if the float is not finite.
    pub(crate) fn from_shortest(float: &str) -> Option<Self> {
        float.parse().ok().map(Decimal::minimal)
    }

    // The exponent of the leading digit in scientific notation.
    fn magnitude(&self, digits: &str) -> i64 {
        digits.len() as i64 - 1 - i64::from(self.scale)
    }
}

/// An optional sign, digits with an optional point, and an optional exponent.
/// All digits are kept.
impl FromStr for Decimal {
    type Err = ParseNumberError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (number, exponent) = match s.split_once(['e', 'E']) {
            Some((n, e)) => {
                let digits = e.strip_prefix(['+', '-']).unwrap_or(e);
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(ParseNumberError);
                }
                (n, e.parse::<i64>().map_err(|_| ParseNumberError)?)
            }
            None => (s, 0),
        };
        let (sign, number) = match number.strip_prefix('+') {
            Some(rest) => ("", rest),
            None => number.strip_prefix('-').map_or(("", number), |rest| ("-", rest)),
        };
        let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
        if !whole.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit()) {
            return Err(ParseNumberError);
        }
        let coefficient = format!("{sign}{whole}{fraction}").parse()?;
        let scale = (fraction.len() as i64).checked_sub(exponent).ok_or(ParseNumberError)?;
        Ok(Decimal { coefficient, scale: i32::try_from(scale).map_err(|_| ParseNumberError)? })
    }
}

/// Every digit of the coefficient, positional for exponents from -6 to 20 and
/// otherwise in scientific notation (see `docs/specification/json-format.md`).
impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.coefficient.digits();
        let exponent = self.magnitude(&digits);
        f.write_str(if self.coefficient.negative { "-" } else { "" })?;
        if !(-6..21).contains(&exponent) {
            let (first, rest) = digits.split_at(1);
            let rest = if rest.is_empty() { "0" } else { rest };
            return write!(f, "{first}.{rest}e{exponent:+}");
        }
        let scale = self.scale.unsigned_abs() as usize;
        if self.scale <= 0 {
            write!(f, "{digits}{}", "0".repeat(scale))
        } else if scale < digits.len() {
            let (whole, fraction) = digits.split_at(digits.len() - scale);
            write!(f, "{whole}.{fraction}")
        } else {
            write!(f, "0.{digits:0>scale$}")
        }
    }
}

impl fmt::Debug for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

macro_rules! to_float {
    ($($name:ident $t:ty)*) => {$(
        impl Decimal {
            /// The nearest float; infinite if there is none in range.
            pub fn $name(&self) -> $t {
                let text = format!("{}e{}", self.coefficient, -i64::from(self.scale));
                text.parse().expect("a number in scientific notation")
            }
        }
    )*};
}
to_float!(to_f32 f32 to_f64 f64);

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// By number, then by scale.
impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        let sign = |x: &Decimal| (!x.coefficient.is_zero() as i32) * if x.coefficient.negative { -1 } else { 1 };
        let magnitude = || {
            let (a, b) = (self.coefficient.digits(), other.coefficient.digits());
            // Leading digits first, so digits compare as text once the magnitudes agree.
            let by_size = self.magnitude(&a).cmp(&other.magnitude(&b));
            by_size.then_with(|| a.trim_end_matches('0').cmp(b.trim_end_matches('0')))
        };
        sign(self)
            .cmp(&sign(other))
            .then_with(|| match sign(self) {
                0 => Ordering::Equal,
                1 => magnitude(),
                _ => magnitude().reverse(),
            })
            .then_with(|| self.scale.cmp(&other.scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(s: &str) -> BigInt {
        s.parse().unwrap()
    }

    fn dec(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    #[test]
    fn integers_print_as_they_parse() {
        for s in ["0", "7", "-1", "4294967296", "1000000000", "-9223372036854775808", "123456789012345678901234567890"] {
            assert_eq!(int(s).to_string(), s);
        }
        assert_eq!(int("007"), int("7"));
        assert_eq!(int("-0"), int("0"));
        assert_eq!(BigInt::from(i64::MIN), int("-9223372036854775808"));
        for s in ["", "-", "+1", "1.0", "1 ", "--1", "1_0"] {
            assert_eq!(s.parse::<BigInt>(), Err(ParseNumberError), "{s:?}");
        }
    }

    #[test]
    fn division_undoes_multiplication() {
        let xs = ["1", "-3", "4294967295", "4294967296", "-18446744073709551616", "340282366920938463463374607431768211455",
            "79228162514264337593543950335", "-123456789012345678901234567890123456789"];
        for a in xs.map(int) {
            for b in xs.map(int) {
                for r in ["0", "1", "-1"].map(int) {
                    let n = a.times(&b).plus(&r);
                    let (q, rem) = n.div_rem(&b).unwrap();
                    assert_eq!(q.times(&b).plus(&rem), n);
                    assert!(magnitude::compare(&rem.magnitude, &b.magnitude).is_lt());
                    let (q, m) = n.div_mod(&b).unwrap();
                    assert_eq!(q.times(&b).plus(&m), n);
                    assert!(m.is_zero() || m.negative == b.negative);
                }
                assert_eq!(a.plus(&b).minus(&b), a);
            }
        }
        assert_eq!(int("5").div_rem(&int("0")), None);
    }

    #[test]
    fn a_quotient_digit_guessed_too_high() {
        // The rare correction step of algorithm D.
        let a = BigInt::new(false, vec![0, 0, 0x8000_0000, 0x7fff_ffff]);
        let b = BigInt::new(false, vec![1, 0, 0x8000_0000]);
        let (q, r) = a.div_rem(&b).unwrap();
        assert_eq!(q.times(&b).plus(&r), a);
        assert!(!r.negative && r < b);
    }

    #[test]
    fn conversion_checks_or_wraps() {
        assert_eq!(i8::try_from(&int("-128")), Ok(-128));
        assert!(i8::try_from(&int("128")).is_err());
        assert!(u8::try_from(&int("-1")).is_err());
        assert!(u64::try_from(&int("18446744073709551616")).is_err());
        assert_eq!(int("-1").low_bits(), u64::MAX);
        assert_eq!(int("18446744073709551617").low_bits(), 1);
    }

    #[test]
    fn decimals_keep_their_digits() {
        for s in ["0", "0.00", "1.10", "-1.5", "100", "0.000001", "1.0e-7", "1.50e+21", "100000000000000000000"] {
            assert_eq!(dec(s).to_string(), s);
        }
        assert_eq!(dec("-0.0").to_string(), "0.0");
        assert_eq!(dec("2e3").to_string(), "2000");
        assert_eq!(dec("+.5"), dec("0.5"));
        for s in ["", ".", "e1", "1e", "1e+", "1 ", "NaN", "Infinity", "1.2.3", "+-1", "1.-2", "1e99999999999"] {
            assert_eq!(s.parse::<Decimal>(), Err(ParseNumberError), "{s:?}");
        }
    }

    #[test]
    fn numbers_are_ordered_by_value() {
        let sorted = ["-10", "-9", "-1", "0", "9", "10", "99999999999999999999", "100000000000000000000"];
        assert!(sorted.map(int).is_sorted_by(|a, b| a < b));
        let sorted = ["-10", "-1.3", "-1.25", "0", "0.0", "1e-9", "1.1", "1.10", "1.100", "1.11", "9.9", "1e1", "10", "1e9"];
        assert!(sorted.map(dec).is_sorted_by(|a, b| a < b));
    }

    #[test]
    fn decimals_convert() {
        assert_eq!(dec("-1.99").truncate(), int("-1"));
        assert_eq!(dec("-1.99").round_even(), int("-2"));
        assert_eq!(dec("2.5").round_even(), int("2"));
        assert_eq!(dec("-3.5").round_even(), int("-4"));
        assert_eq!(dec("12e2").truncate(), int("1200"));
        assert_eq!(dec("0.1").to_f64(), 0.1);
        assert_eq!(dec("1e400").to_f64(), f64::INFINITY);
        assert_eq!(Decimal::from_shortest("1.500e1"), Some(dec("15")));
        assert_eq!(Decimal::from_shortest("1e1"), Some(dec("1e1")));
        assert_eq!(Decimal::from_shortest("inf"), None);
    }
}
