//! The standard primitives (`hydra.core.lib.*`), one Rust module per Hydra module.
//!
//! These are the pure primitives which the kernel itself calls. The conventions
//! are the ones generated code relies on:
//!
//! - type parameters are declared in the order of the primitive's signature,
//!   because generated calls name them (`lists::map::<X, Y>(..)`);
//! - arguments are owned, and a function argument is a curried [`Fun`](crate::Fun);
//! - a parameter which the signature marks lazy is an `impl FnOnce() -> T`.
//!
//! What each one computes is specified in `docs/specification/primitives`.

pub mod chars;
pub mod eithers;
pub mod equality;
pub mod functions;
pub mod lists;
pub mod literals;
pub mod logic;
pub mod maps;
mod marks;
pub mod math;
pub mod optionals;
pub mod ordering;
pub mod pairs;
pub mod regex;
pub mod sets;
pub mod strings;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{list, BigInt, Comparison, Either, Fun, List, Str, F32, F64};

    #[test]
    fn strings_count_code_points() {
        assert_eq!(strings::length("é→x".into()), 3);
        assert_eq!(strings::char_at(1, "é→x".into()), Some(0x2192));
        assert_eq!(strings::char_at(-1, "x".into()), None);
        assert_eq!(strings::from_list(strings::to_list("é→x".into())), "é→x");
    }

    #[test]
    fn split_on_an_empty_separator_starts_with_an_empty_string() {
        let s = |xs: &[&str]| xs.iter().map(|x| Str::from(*x)).collect::<List<_>>();
        assert_eq!(strings::split_on("".into(), "ab".into()), s(&["", "a", "b"]));
        assert_eq!(strings::split_on(",".into(), "a,,b".into()), s(&["a", "", "b"]));
        assert_eq!(strings::split_on(",".into(), "".into()), s(&[""]));
    }

    #[test]
    fn list_edges() {
        assert_eq!(lists::take(-1, list([1, 2])), list([]));
        assert_eq!(lists::drop(-1, list([1, 2])), list([1, 2]));
        assert_eq!(lists::take(5, list([1, 2])), list([1, 2]));
        assert_eq!(lists::init::<i32>(list([])), None);
        assert_eq!(lists::uncons(list([1, 2])), Some((1, list([2]))));
        assert_eq!(lists::span(Fun::new(|x: i32| x < 2), list([1, 2, 1])), (list([1]), list([2, 1])));
    }

    #[test]
    fn searching_and_ordering_lists() {
        assert_eq!((lists::at(-1, list([1])), lists::at(0, list([1])), lists::at(1, list([1]))), (None, Some(1), None));
        assert_eq!(lists::distinct(list([2, 1, 2, 3, 1])), list([2, 1, 3]));
        assert_eq!(lists::find(Fun::new(|x: i32| x > 1), list([1, 2, 3])), Some(2));
        assert_eq!(lists::head::<i32>(list([])), None);
        assert_eq!(lists::intersperse(0, list([1, 2, 3])), list([1, 0, 2, 0, 3]));
        assert_eq!(lists::partition(Fun::new(|x: i32| x > 1), list([1, 2, 0, 3])), (list([2, 3]), list([1, 0])));
        assert_eq!(lists::replicate(-1, 0), list([]));
        assert_eq!(lists::sort(list([3, 1, 2])), list([1, 2, 3]));
        assert_eq!(
            lists::sort_by(Fun::new(|p: (i32, i32)| p.0), list([(2, 1), (1, 2), (2, 0), (1, 1)])),
            list([(1, 2), (1, 1), (2, 1), (2, 0)])
        );
        assert_eq!(lists::zip(list([1, 2]), list(['a'])), list([(1, 'a')]));
    }

    #[test]
    fn folding_goes_from_the_left() {
        let sub = Fun::new(|acc: i32| Fun::new(move |x: i32| acc - x));
        assert_eq!(lists::foldl(sub, 10, list([1, 2, 3])), 4);
        let sub = Fun::new(|x: i32| Fun::new(move |acc: i32| x - acc));
        assert_eq!(lists::foldr(sub, 10, list([1, 2, 3])), 1 - (2 - (3 - 10)));
    }

    #[test]
    fn unused_alternatives_are_not_evaluated() {
        assert!(!logic::and(false, || panic!()));
        assert!(logic::or(true, || panic!()));
        assert_eq!(optionals::with_default(|| panic!(), Some(1)), 1);
        assert_eq!(optionals::r#match(Some(1), || panic!(), Fun::new(|x: i32| x + 1)), 2);
    }

    #[test]
    fn a_union_of_maps_prefers_the_first() {
        let m = |k: i32, v: i32| maps::from_list(list([(k, v)]));
        assert_eq!(maps::lookup(1, maps::union(m(1, 1), m(1, 2))), Some(1));
        assert_eq!(maps::lookup(1, maps::from_list(list([(1, 1), (1, 2)]))), Some(2));
    }

    #[test]
    fn eithers_stop_at_the_first_left() {
        let f = Fun::new(|x: i32| if x < 3 { Either::Right(x + 1) } else { Either::Left(x) });
        assert_eq!(eithers::map_list(f.clone(), list([1, 2])), Either::Right(list([2, 3])));
        assert_eq!(eithers::map_list(f.clone(), list([1, 4, 5])), Either::Left(4));
        assert_eq!(eithers::map_optional(f.clone(), None), Either::Right(None));
        assert_eq!(eithers::map_set(f, crate::set([1, 5, 4])), Either::Left(4));
        let add = Fun::new(|a: i32| Fun::new(move |x: i32| if x < 0 { Either::Left(a) } else { Either::Right(a + x) }));
        assert_eq!(eithers::fold_list(add.clone(), 1, list([2, 3])), Either::Right(6));
        assert_eq!(eithers::fold_list(add, 1, list([2, -1, 3])), Either::Left(3));
    }

    #[test]
    fn division_rounds_down() {
        let both = |a: i32, b: i32| (math::div(a, b), math::r#mod(a, b));
        assert_eq!(both(7, 2), (Some(3), Some(1)));
        assert_eq!(both(-7, 2), (Some(-4), Some(1)));
        assert_eq!(both(7, -2), (Some(-4), Some(-1)));
        assert_eq!(both(-7, -2), (Some(3), Some(-1)));
        assert_eq!(both(i32::MIN, -1), (Some(i32::MIN), Some(0)));
        assert_eq!(both(1, 0), (None, None));
        assert_eq!(math::div(BigInt::from(-7), BigInt::from(2)), Some(BigInt::from(-4)));
        assert_eq!(math::mul(200u8, 2), 144);
        assert_eq!(math::range(2, -1), list([]));
    }

    #[test]
    fn numbers_print_and_parse() {
        let f64s = [(0.1, "0.1"), (0.05, "5.0e-2"), (1e7, "1.0e7"), (9999999.0, "9999999.0"), (-0.0, "-0.0"),
            (f64::NAN, "NaN"), (f64::NEG_INFINITY, "-Infinity"), (5e-324, "5.0e-324"), (123.25, "123.25")];
        for (x, s) in f64s {
            assert_eq!(literals::print_float64(F64(x)), s);
            assert_eq!(literals::parse_float64(s.into()), Some(F64(x)));
        }
        assert_eq!(literals::print_float32(F32(0.1)), "0.1");
        assert_eq!(literals::print_float32(F32(281474943156225.0)), "2.8147494e14");
        assert_eq!(literals::parse_int8("128".into()), None);
        assert_eq!(literals::parse_int8("-128".into()), Some(-128));
        assert_eq!(literals::parse_uint8("+1".into()), None);
        assert_eq!(literals::bigint_to_int8(BigInt::from(200)), -56);
        assert_eq!(literals::bigint_to_uint64(BigInt::from(-1)), u64::MAX);
    }

    #[test]
    fn strings_print_in_haskell_notation() {
        assert_eq!(literals::print_string("a\"\\\n\u{7f}é1é".into()), r#""a\"\\\n\DEL\233\&1\233""#);
    }

    #[test]
    fn base64_goes_both_ways() {
        for (b, s) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg==")] {
            let bytes: List<u8> = b.bytes().collect();
            assert_eq!(literals::binary_to_base64(bytes.clone()), s);
            assert_eq!(literals::base64_to_binary(s.into()), bytes);
        }
    }

    #[test]
    #[should_panic(expected = "invalid base64")]
    fn incomplete_base64_is_an_error() {
        literals::base64_to_binary("Zg".into());
    }

    #[test]
    fn only_letters_are_alphabetic() {
        // A letter, a digit, a Roman numeral, a combining mark, a circled letter, a space.
        let test = |f: fn(i32) -> bool| ['é', '7', 'Ⅳ', '\u{345}', 'Ⓐ', ' '].map(|c| f(c as i32));
        assert_eq!(test(chars::is_alpha), [true, false, false, false, false, false]);
        assert_eq!(test(chars::is_alpha_num), [true, true, true, false, false, false]);
        assert!(chars::is_space(0xa0) && !chars::is_space(0x85) && !chars::is_alpha(-1));
    }

    #[test]
    fn case_mapping_keeps_the_length() {
        assert_eq!(strings::to_upper("aßᾳé".into()), "AßᾼÉ");
        assert_eq!(strings::to_lower("AİÉ".into()), "aié");
    }

    #[test]
    fn altering_a_map() {
        let m = || maps::from_list(list([(1, 1), (2, 2)]));
        assert_eq!(maps::alter(Fun::new(|_| None), 1, m()), maps::singleton(2, 2));
        assert_eq!(maps::alter(Fun::new(|v: Option<i32>| v.or(Some(3))), 3, maps::empty()), maps::singleton(3, 3));
        assert_eq!(maps::bimap(Fun::new(|_: i32| 0), Fun::new(|v: i32| v), m()), maps::singleton(0, 2));
        assert_eq!(maps::find_with_default(|| panic!(), 1, m()), 1);
        assert_eq!(ordering::compare(maps::empty(), m()), Comparison::LessThan);
    }
}
