//! Reuse native primitive operations when the generated reducer encounters a call by name.
use FloatValue::*;
use IntegerValue::*;
use Literal::{Boolean as B, Float as F, Integer as I, String as S};
use Term::{List as Seq, Literal as Lit};
use hydra_kernel::hydra::core::{
    encode,
    errors::{Error, OtherError},
    graph::Graph,
    lexical,
    model::*,
    reduction,
};
use hydra_rt::{Either, List, lib::*};
type ResultTerm = Either<Error, Term>;

pub fn invoke(key: &str, g: &Graph, args: List<Term>) -> ResultTerm {
    let a = args
        .iter()
        .map(crate::collections::normalize)
        .collect::<Vec<_>>();
    let name = key.strip_prefix("hydra.core.lib.").unwrap();
    if let Some(op) = name.strip_prefix("math.") {
        if let Some(t) = crate::arithmetic::dispatch(op, &a) {
            return Either::Right(t);
        }
    }
    if let (Some(op), [Lit(x)]) = (name.strip_prefix("literals."), a.as_slice()) {
        if let Some(t) = literal(op, x) {
            return Either::Right(t);
        }
    }
    if let Some(op) = name.strip_prefix("regex.") {
        if let Some(t) = pattern(op, &a) {
            return Either::Right(t);
        }
    }
    if let (Some(op), [a, b]) = (name.strip_prefix("ordering."), a.as_slice()) {
        let order_key = |x: &Term| {
            Result::from(hydra_kernel::hydra::core::ordering::term_order_key(
                g.clone(),
                x.clone(),
            ))
        };
        let (x, y) = match (order_key(a), order_key(b)) {
            (Ok(x), Ok(y)) => (x, y),
            (Err(e), _) | (_, Err(e)) => return Either::Left(e),
        };
        return Either::Right(match op {
            "compare" => encode::util::comparison(x.cmp(&y).into()),
            "lt" => Lit(B(x < y)),
            "gt" => Lit(B(x > y)),
            "lte" => Lit(B(x <= y)),
            "gte" => Lit(B(x >= y)),
            "max" => if x >= y { a } else { b }.clone(),
            "min" => if x <= y { a } else { b }.clone(),
            _ => return fallback(g, key, args),
        });
    }
    if let Some(t) = crate::collections::dispatch(g, name, &a) {
        return Either::Right(t);
    }
    let out = match (name, a.as_slice()) {
        ("strings.toList", [Lit(S(s))]) => Seq(strings::to_list(s.clone())
            .iter()
            .map(|c| Lit(I(Int32(*c))))
            .collect()),
        ("strings.fromList", [Seq(xs)]) => Lit(S(strings::from_list(
            xs.iter()
                .map(|t| match t {
                    Lit(I(Int32(c))) => *c,
                    _ => panic!("expected char"),
                })
                .collect(),
        ))),
        ("strings.isEmpty", [Lit(S(s))]) => Lit(B(s.is_empty())),
        ("strings.concat", [Seq(xs)]) => Lit(S(strings::concat(
            xs.iter()
                .map(|t| match t {
                    Lit(S(s)) => s.clone(),
                    _ => panic!("expected string"),
                })
                .collect(),
        ))),
        ("text.encodeUtf8", [Lit(S(s))]) => Lit(Literal::Binary(
            hydra_test_rt::lib::text::encode_utf8(s.clone()),
        )),
        ("text.decodeUtf8", [Lit(Literal::Binary(b))]) => Term::Either(
            match hydra_test_rt::lib::text::decode_utf8(b.clone()) {
                Either::Left(e) => Either::Left(Lit(S(e))),
                Either::Right(s) => Either::Right(Lit(S(s))),
            }
            .into(),
        ),
        ("eithers.isLeft", [Term::Either(e)]) => Lit(B(matches!(**e, Either::Left(_)))),
        ("strings.charAt", [Lit(I(Int32(i))), Lit(S(s))]) => {
            optional(strings::char_at(*i, s.clone()).map(|v| Lit(I(Int32(v)))))
        }
        ("strings.splitOn", [Lit(S(sep)), Lit(S(s))]) => {
            Seq(strings::split_on(sep.clone(), s.clone())
                .iter()
                .map(|s| Lit(S(s.clone())))
                .collect())
        }
        ("sets.empty", []) => Term::Set(Default::default()),
        ("sets.size", [Term::Set(s)]) => Lit(I(Int32(s.len() as i32))),
        ("equality.equal", [a, b]) => Lit(B(
            hydra_kernel::hydra::core::strip::remove_term_annotations(a.clone())
                == hydra_kernel::hydra::core::strip::remove_term_annotations(b.clone()),
        )),
        ("equality.notEqual", [a, b]) => Lit(B(a != b)),
        ("logic.not", [Lit(B(x))]) => Lit(B(!x)),
        ("logic.and", [Lit(B(x)), Lit(B(y))]) => Lit(B(*x && *y)),
        ("logic.or", [Lit(B(x)), Lit(B(y))]) => Lit(B(*x || *y)),
        ("logic.ifElse", [Lit(B(x)), y, z]) => if *x { y } else { z }.clone(),
        ("functions.identity", [x]) | ("functions.const", [x, _]) => x.clone(),
        ("functions.compose", [f, h, x]) => apply(f, apply(h, x.clone())),
        ("functions.flip", [f, x, y]) => apply(&apply(f, y.clone()), x.clone()),
        ("pairs.first", [Term::Pair(p)]) => p.0.clone(),
        ("pairs.second", [Term::Pair(p)]) => p.1.clone(),
        ("lists.length", [Seq(xs)]) => Lit(I(Int32(lists::length(xs.clone())))),
        ("lists.cons", [x, Seq(xs)]) => Seq(xs.clone().cons(x.clone())),
        ("lists.concat2", [Seq(xs), Seq(ys)]) => Seq(xs.clone().concat(ys.clone())),
        ("lists.head", [Seq(xs)]) => Term::Optional(xs.first().cloned().into()),
        ("lists.singleton", [x]) => Seq(hydra_rt::list([x.clone()])),
        ("strings.concat2", [Lit(S(a)), Lit(S(b))]) => {
            Lit(S(strings::concat2(a.clone(), b.clone())))
        }
        ("strings.length", [Lit(S(a))]) => Lit(I(Int32(strings::length(a.clone())))),
        ("strings.toUpper", [Lit(S(x))]) => Lit(S(strings::to_upper(x.clone()))),
        ("strings.toLower", [Lit(S(x))]) => Lit(S(strings::to_lower(x.clone()))),
        ("chars.isAlpha", [Lit(I(Int32(c)))]) => Lit(B(chars::is_alpha(*c))),
        ("chars.isAlphaNum", [Lit(I(Int32(c)))]) => Lit(B(chars::is_alpha_num(*c))),
        ("chars.isSpace", [Lit(I(Int32(c)))]) => Lit(B(chars::is_space(*c))),
        ("chars.isUpper", [Lit(I(Int32(c)))]) => Lit(B(chars::is_upper(*c))),
        ("chars.isLower", [Lit(I(Int32(c)))]) => {
            Lit(B(char::from_u32(*c as u32).is_some_and(char::is_lowercase)))
        }
        ("chars.isDigit", [Lit(I(Int32(c)))]) => Lit(B((48..=57).contains(c))),
        ("chars.toLower", [Lit(I(Int32(c)))]) => Lit(I(Int32(chars::to_lower(*c)))),
        ("chars.toUpper", [Lit(I(Int32(c)))]) => Lit(I(Int32(
            strings::to_upper(strings::from_list(hydra_rt::list([*c])))
                .chars()
                .next()
                .map_or(*c, |v| v as i32),
        ))),
        _ => return fallback(g, key, args),
    };
    Either::Right(out)
}
pub(super) fn optional(t: Option<Term>) -> Term {
    Term::Optional(t.into())
}
fn literal(op: &str, x: &Literal) -> Option<Term> {
    use Literal::{Binary, Decimal};
    Some(Lit(match (op, x) {
        ("printInt8", I(Int8(x))) => S(literals::print_int8(x.clone())),
        ("parseInt8", S(x)) => {
            return Some(optional(
                literals::parse_int8(x.clone()).map(|v| Lit(I(Int8(v)))),
            ));
        }
        ("int8ToBigint", I(Int8(x))) => I(Bigint(literals::int8_to_bigint(*x))),
        ("bigintToInt8", I(Bigint(x))) => I(Int8(literals::bigint_to_int8(x.clone()))),
        ("printInt16", I(Int16(x))) => S(literals::print_int16(x.clone())),
        ("parseInt16", S(x)) => {
            return Some(optional(
                literals::parse_int16(x.clone()).map(|v| Lit(I(Int16(v)))),
            ));
        }
        ("int16ToBigint", I(Int16(x))) => I(Bigint(literals::int16_to_bigint(*x))),
        ("bigintToInt16", I(Bigint(x))) => I(Int16(literals::bigint_to_int16(x.clone()))),
        ("printInt32", I(Int32(x))) => S(literals::print_int32(x.clone())),
        ("parseInt32", S(x)) => {
            return Some(optional(
                literals::parse_int32(x.clone()).map(|v| Lit(I(Int32(v)))),
            ));
        }
        ("int32ToBigint", I(Int32(x))) => I(Bigint(literals::int32_to_bigint(*x))),
        ("bigintToInt32", I(Bigint(x))) => I(Int32(literals::bigint_to_int32(x.clone()))),
        ("printInt64", I(Int64(x))) => S(literals::print_int64(x.clone())),
        ("parseInt64", S(x)) => {
            return Some(optional(
                literals::parse_int64(x.clone()).map(|v| Lit(I(Int64(v)))),
            ));
        }
        ("int64ToBigint", I(Int64(x))) => I(Bigint(literals::int64_to_bigint(*x))),
        ("bigintToInt64", I(Bigint(x))) => I(Int64(literals::bigint_to_int64(x.clone()))),
        ("printUint8", I(Uint8(x))) => S(literals::print_uint8(x.clone())),
        ("parseUint8", S(x)) => {
            return Some(optional(
                literals::parse_uint8(x.clone()).map(|v| Lit(I(Uint8(v)))),
            ));
        }
        ("uint8ToBigint", I(Uint8(x))) => I(Bigint(literals::uint8_to_bigint(*x))),
        ("bigintToUint8", I(Bigint(x))) => I(Uint8(literals::bigint_to_uint8(x.clone()))),
        ("printUint16", I(Uint16(x))) => S(literals::print_uint16(x.clone())),
        ("parseUint16", S(x)) => {
            return Some(optional(
                literals::parse_uint16(x.clone()).map(|v| Lit(I(Uint16(v)))),
            ));
        }
        ("uint16ToBigint", I(Uint16(x))) => I(Bigint(literals::uint16_to_bigint(*x))),
        ("bigintToUint16", I(Bigint(x))) => I(Uint16(literals::bigint_to_uint16(x.clone()))),
        ("printUint32", I(Uint32(x))) => S(literals::print_uint32(x.clone())),
        ("parseUint32", S(x)) => {
            return Some(optional(
                literals::parse_uint32(x.clone()).map(|v| Lit(I(Uint32(v)))),
            ));
        }
        ("uint32ToBigint", I(Uint32(x))) => I(Bigint(literals::uint32_to_bigint(*x))),
        ("bigintToUint32", I(Bigint(x))) => I(Uint32(literals::bigint_to_uint32(x.clone()))),
        ("printUint64", I(Uint64(x))) => S(literals::print_uint64(x.clone())),
        ("parseUint64", S(x)) => {
            return Some(optional(
                literals::parse_uint64(x.clone()).map(|v| Lit(I(Uint64(v)))),
            ));
        }
        ("uint64ToBigint", I(Uint64(x))) => I(Bigint(literals::uint64_to_bigint(*x))),
        ("bigintToUint64", I(Bigint(x))) => I(Uint64(literals::bigint_to_uint64(x.clone()))),
        ("printFloat32", F(Float32(x))) => S(literals::print_float32(x.clone())),
        ("parseFloat32", S(x)) => {
            return Some(optional(
                literals::parse_float32(x.clone()).map(|v| Lit(F(Float32(v)))),
            ));
        }
        ("printFloat64", F(Float64(x))) => S(literals::print_float64(x.clone())),
        ("parseFloat64", S(x)) => {
            return Some(optional(
                literals::parse_float64(x.clone()).map(|v| Lit(F(Float64(v)))),
            ));
        }
        ("printBigint", I(Bigint(x))) => S(literals::print_bigint(x.clone())),
        ("parseBigint", S(x)) => {
            return Some(optional(
                literals::parse_bigint(x.clone()).map(|v| Lit(I(Bigint(v)))),
            ));
        }
        ("printDecimal", Literal::Decimal(x)) => S(literals::print_decimal(x.clone())),
        ("parseDecimal", S(x)) => {
            return Some(optional(
                literals::parse_decimal(x.clone()).map(|v| Lit(Literal::Decimal(v))),
            ));
        }
        ("printBoolean", B(x)) => S(literals::print_boolean(x.clone())),
        ("printString", S(x)) => S(literals::print_string(x.clone())),

        ("parseBoolean", S(x)) => return Some(optional(x.parse().ok().map(|b| Lit(B(b))))),
        ("parseString", S(x)) => {
            return Some(optional(
                serde_json::from_str::<String>(x)
                    .ok()
                    .map(|s| Lit(S(s.into()))),
            ));
        }
        ("binaryToBytes", Binary(b)) => {
            return Some(Seq(b.iter().map(|n| Lit(I(Int32(*n as i32)))).collect()));
        }
        ("binaryToBase64", Binary(b)) => S(literals::binary_to_base64(b.clone())),
        ("base64ToBinary", S(s)) => Binary(literals::base64_to_binary(s.clone())),
        ("float32ToDecimal", F(Float32(x))) => Decimal(literals::float32_to_decimal(*x)),
        ("float64ToDecimal", F(Float64(x))) => Decimal(literals::float64_to_decimal(*x)),
        ("decimalToFloat32", Decimal(x)) => F(Float32(literals::decimal_to_float32(x.clone()))),
        ("decimalToFloat64", Decimal(x)) => F(Float64(literals::decimal_to_float64(x.clone()))),
        ("decimalToBigint", Decimal(x)) => I(Bigint(literals::decimal_to_bigint(x.clone()))),
        ("bigintToDecimal", I(Bigint(x))) => Decimal(literals::bigint_to_decimal(x.clone())),
        ("float32ToFloat64", F(Float32(x))) => F(Float64(literals::float32_to_float64(*x))),
        ("float64ToFloat32", F(Float64(x))) => F(Float32(literals::float64_to_float32(*x))),
        _ => return None,
    }))
}
fn pattern(op: &str, args: &[Term]) -> Option<Term> {
    let (pat, repl, text) = match args {
        [Lit(S(p)), Lit(S(s))] => (p, "", s),
        [Lit(S(p)), Lit(S(r)), Lit(S(s))] => (p, r.as_str(), s),
        _ => return None,
    };
    use hydra_kernel::hydra::core::{parse, print};
    let native = parse::regex::parse_regex(pat.clone()).map(print::pcre::regex::print_regex);
    let re = native.as_ref().and_then(|p| ::regex::Regex::new(p).ok());
    let str_term = |s: &str| Lit(S(s.into()));
    Some(match op {
        "matches" => Lit(B(native.is_some_and(|p| regex::matches(p, text.clone())))),
        "find" => optional(re.and_then(|r| r.find(text).map(|m| str_term(m.as_str())))),
        "findAll" => Seq(re
            .iter()
            .flat_map(|r| r.find_iter(text).map(|m| str_term(m.as_str())))
            .collect()),
        "replace" | "replaceAll" => re.map_or_else(
            || str_term(text),
            |r| {
                let n = if op == "replace" { 1 } else { 0 };
                str_term(&r.replacen(text, n, ::regex::NoExpand(repl)))
            },
        ),
        "split" => Seq(re.map_or_else(
            || hydra_rt::list([str_term(text)]),
            |r| r.split(text).map(str_term).collect(),
        )),
        _ => return None,
    })
}
pub(super) fn apply(f: &Term, arg: Term) -> Term {
    Term::Application(
        Application {
            function: f.clone().into(),
            argument: arg.into(),
        }
        .into(),
    )
}
fn fallback(g: &Graph, key: &str, args: List<Term>) -> ResultTerm {
    if let Some(t) = &g.primitives[&Name(key.into())]
        .definition
        .default_implementation
    {
        let term = args.iter().cloned().fold(t.clone(), |f, x| apply(&f, x));
        return reduction::reduce_term(lexical::empty_inference_context(), g.clone(), true, term);
    }
    eprintln!("unsupported {key}");
    Either::Left(Error::Other(OtherError(
        format!("unsupported primitive {key}").into(),
    )))
}
