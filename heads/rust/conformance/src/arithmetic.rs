//! Dispatch numeric primitives without converting integers to floating point.
use super::parity;
use Term::Literal as L;
use hydra_kernel::hydra::core::model::{
    FloatValue::*,
    IntegerValue::*,
    Literal::{Boolean, Float, Integer},
    Term,
};
use hydra_rt::{F32, F64, Integral, lib::math};

fn integer<N: Integral>(
    op: &str,
    x: N,
    y: Option<N>,
    zero: N,
    one: N,
    two: N,
    lit: impl Fn(N) -> Term,
) -> Option<Term> {
    let optional = |n: Option<N>| Term::Optional(n.map(&lit).into());
    Some(match op {
        "abs" => lit(if x < zero { math::negate(x) } else { x }),
        "signum" => lit(if x < zero {
            math::negate(one)
        } else if x == zero {
            zero
        } else {
            one
        }),
        "negate" => lit(math::negate(x)),
        "even" => L(Boolean(math::r#mod(x, two)? == zero)),
        "odd" => L(Boolean(math::r#mod(x, two)? != zero)),
        "add" => lit(math::add(x, y?)),
        "sub" => lit(math::sub(x, y?)),
        "mul" => lit(math::mul(x, y?)),
        "div" => optional(math::div(x, y?)),
        "mod" => optional(math::r#mod(x, y?)),
        "rem" => {
            let y = y?;
            optional(math::r#mod(x.clone(), y.clone()).map(|r| {
                if r != zero && (x < zero) != (y < zero) {
                    math::sub(r, y)
                } else {
                    r
                }
            }))
        }
        _ => return None,
    })
}
fn rounded(n: i32, x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    if x == 0.0 {
        return 0.0;
    }
    // The shared tests and the reference hosts round to significant digits.
    let scale = 10f64.powi(
        n.saturating_sub(1)
            .saturating_sub(x.abs().log10().floor() as i32),
    );
    if !(x * scale).is_finite() {
        x
    } else if scale == 0.0 {
        0.0
    } else {
        (x * scale).round_ties_even() / scale
    }
}
pub fn dispatch(op: &str, args: &[Term]) -> Option<Term> {
    let f = |v| L(Float(Float64(F64(v))));
    let single = |v| L(Float(Float32(F32(v))));
    if let [L(Integer(Int64(x))), L(Integer(Int64(y)))] = args {
        if matches!(op, "add" | "sub" | "mul") {
            parity::check(op, *x, *y);
        }
    }
    match (op, args) {
        ("range", [L(Integer(Int32(x))), L(Integer(Int32(y)))]) => {
            return Some(Term::List(
                math::range(*x, *y)
                    .iter()
                    .map(|n| L(Integer(Int32(*n))))
                    .collect(),
            ));
        }
        ("roundFloat64", [L(Integer(Int32(n))), L(Float(Float64(x)))]) => {
            return Some(f(rounded(*n, x.0)));
        }
        ("roundFloat32", [L(Integer(Int32(n))), L(Float(Float32(x)))]) => {
            return Some(single(rounded(*n, x.0 as f64) as f32));
        }
        ("pi", []) => return Some(f(std::f64::consts::PI)),
        ("e", []) => return Some(f(std::f64::consts::E)),
        _ => (),
    }
    macro_rules! integral{
        ($($variant:ident),*)=>{$(
            if let L(Integer($variant(x)))=&args[0]{
                let y=match args.get(1){Some(L(Integer($variant(y))))=>Some(y.clone()),None=>None,_=>return None};
                return integer(op,x.clone(),y,0u8.try_into().ok()?,1u8.try_into().ok()?,2u8.try_into().ok()?,|n|L(Integer($variant(n))))
            }
        )*}
    }
    if args.is_empty() {
        return None;
    }
    integral!(
        Int8, Int16, Int32, Int64, Uint8, Uint16, Uint32, Uint64, Bigint
    );
    macro_rules! real {
        ($variant:ident,$lit:ident) => {
            if let L(Float($variant(x))) = &args[0] {
                let y = match args.get(1) {
                    Some(L(Float($variant(y)))) => Some(y.0),
                    None => None,
                    _ => return None,
                };
                let x = x.0;
                return Some($lit(match op {
                    "negate" | "negateFloat64" => -x,
                    "abs" => x.abs(),
                    "signum" => {
                        if x == 0.0 {
                            x
                        } else {
                            x.signum()
                        }
                    }
                    "add" | "addFloat64" => x + y?,
                    "sub" | "subFloat64" => x - y?,
                    "mul" | "mulFloat64" => x * y?,
                    "divide" => x / y?,
                    "atan2" if x.is_infinite() && y?.is_infinite() => x / y?,
                    "atan2" => x.atan2(y?),
                    "logBase" => y?.log(x),
                    "pow" => x.powf(y?),
                    "acos" => x.acos(),
                    "acosh" => x.acosh(),
                    "asin" => x.asin(),
                    "asinh" => x.asinh(),
                    "atan" => x.atan(),
                    "atanh" => x.atanh(),
                    "ceiling" => x.ceil(),
                    "cos" => x.cos(),
                    "cosh" => x.cosh(),
                    "exp" => x.exp(),
                    "floor" => x.floor(),
                    "log" => x.ln(),
                    "round" => x.round_ties_even(),
                    "sin" => x.sin(),
                    "sinh" => x.sinh(),
                    "sqrt" => x.sqrt(),
                    "tan" => x.tan(),
                    "tanh" => x.tanh(),
                    "truncate" => x.trunc(),
                    _ => return None,
                }));
            }
        };
    }
    real!(Float32, single);
    real!(Float64, f);
    None
}
