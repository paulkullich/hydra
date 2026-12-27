//! `hydra.core.lib.eithers`

use crate::{Either, Fun, List, Set, Value};

pub fn bimap<X: Value, Y: Value, Z: Value, W: Value>(
    f: Fun<X, Z>,
    g: Fun<Y, W>,
    e: Either<X, Y>,
) -> Either<Z, W> {
    match e {
        Either::Left(x) => Either::Left(f.call(x)),
        Either::Right(y) => Either::Right(g.call(y)),
    }
}

pub fn bind<X: Value, Y: Value, Z: Value>(
    e: Either<X, Y>,
    f: Fun<Y, Either<X, Z>>,
) -> Either<X, Z> {
    match e {
        Either::Left(x) => Either::Left(x),
        Either::Right(y) => f.call(y),
    }
}

pub fn either<X: Value, Y: Value, Z: Value>(f: Fun<X, Z>, g: Fun<Y, Z>, e: Either<X, Y>) -> Z {
    match e {
        Either::Left(x) => f.call(x),
        Either::Right(y) => g.call(y),
    }
}

/// Stops at the first `Left`, as do the other functions over collections.
pub fn fold_list<X: Value, Y: Value, Z: Value>(
    f: Fun<X, Fun<Y, Either<Z, X>>>,
    init: X,
    ys: List<Y>,
) -> Either<Z, X> {
    let mut acc = init;
    for y in &ys {
        match f.call(acc).call(y.clone()) {
            Either::Left(z) => return Either::Left(z),
            Either::Right(x) => acc = x,
        }
    }
    Either::Right(acc)
}

pub fn map<X: Value, Y: Value, Z: Value>(f: Fun<X, Y>, e: Either<Z, X>) -> Either<Z, Y> {
    match e {
        Either::Left(z) => Either::Left(z),
        Either::Right(x) => Either::Right(f.call(x)),
    }
}

pub fn map_list<X: Value, Y: Value, Z: Value>(
    f: Fun<X, Either<Z, Y>>,
    xs: List<X>,
) -> Either<Z, List<Y>> {
    xs.iter()
        .map(|x| f.call(x.clone()).into())
        .collect::<Result<_, _>>()
        .into()
}

pub fn map_optional<X: Value, Y: Value, Z: Value>(
    f: Fun<X, Either<Z, Y>>,
    x: Option<X>,
) -> Either<Z, Option<Y>> {
    x.map(|x| f.call(x).into()).transpose().into()
}

pub fn map_set<X: Value, Y: Value, Z: Value>(
    f: Fun<X, Either<Z, Y>>,
    xs: Set<X>,
) -> Either<Z, Set<Y>> {
    xs.iter()
        .map(|x| f.call(x.clone()).into())
        .collect::<Result<_, _>>()
        .map(Set::new)
        .into()
}

pub fn is_left<X: Value, Y: Value>(e: Either<X, Y>) -> bool {
    matches!(e, Either::Left(_))
}
pub fn is_right<X: Value, Y: Value>(e: Either<X, Y>) -> bool {
    matches!(e, Either::Right(_))
}
pub fn left<X: Value, Y: Value>(x: X) -> Either<X, Y> {
    Either::Left(x)
}
pub fn right<X: Value, Y: Value>(y: Y) -> Either<X, Y> {
    Either::Right(y)
}
pub fn lefts<X: Value, Y: Value>(xs: List<Either<X, Y>>) -> List<X> {
    xs.iter()
        .filter_map(|e| {
            if let Either::Left(x) = e {
                Some(x.clone())
            } else {
                None
            }
        })
        .collect()
}
pub fn rights<X: Value, Y: Value>(xs: List<Either<X, Y>>) -> List<Y> {
    xs.iter()
        .filter_map(|e| {
            if let Either::Right(y) = e {
                Some(y.clone())
            } else {
                None
            }
        })
        .collect()
}
pub fn partition<X: Value, Y: Value>(xs: List<Either<X, Y>>) -> (List<X>, List<Y>) {
    (lefts(xs.clone()), rights(xs))
}
