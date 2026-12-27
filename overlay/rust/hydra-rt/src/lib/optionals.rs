//! `hydra.core.lib.optionals`

use crate::{Fun, List, Value};

pub fn bind<X: Value, Y: Value>(x: Option<X>, f: Fun<X, Option<Y>>) -> Option<Y> {
    x.and_then(|x| f.call(x))
}

pub fn given<X: Value>(x: X) -> Option<X> {
    Some(x)
}

pub fn givens<X: Value>(xs: List<Option<X>>) -> List<X> {
    xs.iter().flatten().cloned().collect()
}

pub fn is_given<X: Value>(x: Option<X>) -> bool {
    x.is_some()
}

pub fn is_none<X: Value>(x: Option<X>) -> bool {
    x.is_none()
}

pub fn map<X: Value, Y: Value>(f: Fun<X, Y>, x: Option<X>) -> Option<Y> {
    x.map(|x| f.call(x))
}

pub fn map_optional<X: Value, Y: Value>(f: Fun<X, Option<Y>>, xs: List<X>) -> List<Y> {
    xs.iter().filter_map(|x| f.call(x.clone())).collect()
}

pub fn r#match<X: Value, Y: Value>(x: Option<X>, none: impl FnOnce() -> Y, given: Fun<X, Y>) -> Y {
    match x {
        None => none(),
        Some(x) => given.call(x),
    }
}

pub fn to_list<X: Value>(x: Option<X>) -> List<X> {
    x.into_iter().collect()
}

pub fn with_default<X: Value>(default: impl FnOnce() -> X, x: Option<X>) -> X {
    x.unwrap_or_else(default)
}

pub fn apply<X: Value, Y: Value>(f: Option<Fun<X, Y>>, x: Option<X>) -> Option<Y> {
    Some(f?.call(x?))
}
pub fn compose<X: Value, Y: Value, Z: Value>(
    f: Fun<X, Option<Y>>,
    g: Fun<Y, Option<Z>>,
    x: X,
) -> Option<Z> {
    g.call(f.call(x)?)
}
