//! `hydra.core.lib.lists`

use std::collections::BTreeSet;

use crate::{Fun, List, Value};

// Hydra counts are signed; a negative one means none.
fn count(n: i32) -> usize {
    usize::try_from(n).unwrap_or(0)
}

pub fn at<X: Value>(i: i32, xs: List<X>) -> Option<X> {
    xs.get(usize::try_from(i).ok()?).cloned()
}

pub fn concat<X: Value>(xss: List<List<X>>) -> List<X> {
    xss.iter().flatten().cloned().collect()
}

pub fn concat2<X: Value>(a: List<X>, b: List<X>) -> List<X> {
    a.concat(b)
}

pub fn cons<X: Value>(x: X, xs: List<X>) -> List<X> {
    xs.cons(x)
}

/// Keeps the first of equal elements.
pub fn distinct<X: Value>(xs: List<X>) -> List<X> {
    let mut seen = BTreeSet::new();
    xs.iter().filter(|x| seen.insert(*x)).cloned().collect()
}

pub fn drop<X: Value>(n: i32, xs: List<X>) -> List<X> {
    xs.drop(count(n))
}

pub fn drop_while<X: Value>(f: Fun<X, bool>, xs: List<X>) -> List<X> {
    let n = prefix(&f, &xs);
    xs.drop(n)
}

pub fn filter<X: Value>(f: Fun<X, bool>, xs: List<X>) -> List<X> {
    xs.iter().filter(|x| f.call((*x).clone())).cloned().collect()
}

pub fn find<X: Value>(f: Fun<X, bool>, xs: List<X>) -> Option<X> {
    xs.iter().find(|x| f.call((*x).clone())).cloned()
}

pub fn foldl<Y: Value, X: Value>(f: Fun<Y, Fun<X, Y>>, init: Y, xs: List<X>) -> Y {
    xs.iter().cloned().fold(init, |acc, x| f.call(acc).call(x))
}

pub fn foldr<X: Value, Y: Value>(f: Fun<X, Fun<Y, Y>>, init: Y, xs: List<X>) -> Y {
    let xs: Vec<&X> = xs.iter().collect();
    xs.into_iter().rev().cloned().fold(init, |acc, x| f.call(x).call(acc))
}

pub fn head<X: Value>(xs: List<X>) -> Option<X> {
    xs.first().cloned()
}

pub fn init<X: Value>(xs: List<X>) -> Option<List<X>> {
    let n = xs.len().checked_sub(1)?;
    Some(xs.take(n))
}

pub fn intersperse<X: Value>(sep: X, xs: List<X>) -> List<X> {
    let mut out = Vec::with_capacity(2 * xs.len());
    for (i, x) in xs.iter().enumerate() {
        if i > 0 {
            out.push(sep.clone());
        }
        out.push(x.clone());
    }
    List::new(out)
}

pub fn is_empty<X: Value>(xs: List<X>) -> bool {
    xs.is_empty()
}

pub fn join<X: Value>(sep: List<X>, xss: List<List<X>>) -> List<X> {
    let mut out = Vec::new();
    for (i, xs) in xss.iter().enumerate() {
        if i > 0 {
            out.extend(sep.iter().cloned());
        }
        out.extend(xs.iter().cloned());
    }
    List::new(out)
}

pub fn last<X: Value>(xs: List<X>) -> Option<X> {
    xs.last().cloned()
}

pub fn length<X: Value>(xs: List<X>) -> i32 {
    xs.len() as i32
}

pub fn map<X: Value, Y: Value>(f: Fun<X, Y>, xs: List<X>) -> List<Y> {
    xs.iter().map(|x| f.call(x.clone())).collect()
}

pub fn member<X: Value>(x: X, xs: List<X>) -> bool {
    xs.iter().any(|y| *y == x)
}

/// The elements which satisfy the predicate, and the others.
pub fn partition<X: Value>(f: Fun<X, bool>, xs: List<X>) -> (List<X>, List<X>) {
    let (yes, no) = xs.iter().cloned().partition::<Vec<X>, _>(|x| f.call(x.clone()));
    (List::new(yes), List::new(no))
}

// The number of leading elements which satisfy a predicate.
fn prefix<X: Value>(f: &Fun<X, bool>, xs: &List<X>) -> usize {
    xs.iter().take_while(|x| f.call((*x).clone())).count()
}

pub fn replicate<X: Value>(n: i32, x: X) -> List<X> {
    List::new(vec![x; count(n)])
}

pub fn reverse<X: Value>(xs: List<X>) -> List<X> {
    let mut out: Vec<X> = xs.iter().cloned().collect();
    out.reverse();
    List::new(out)
}

pub fn singleton<X: Value>(x: X) -> List<X> {
    List::new(vec![x])
}

pub fn sort<X: Value>(xs: List<X>) -> List<X> {
    let mut out: Vec<X> = xs.iter().cloned().collect();
    out.sort();
    List::new(out)
}

/// Stable.
pub fn sort_by<X: Value, Y: Value>(f: Fun<X, Y>, xs: List<X>) -> List<X> {
    let mut out: Vec<X> = xs.iter().cloned().collect();
    out.sort_by_cached_key(|x| f.call(x.clone()));
    List::new(out)
}

pub fn span<X: Value>(f: Fun<X, bool>, xs: List<X>) -> (List<X>, List<X>) {
    let n = prefix(&f, &xs);
    (xs.clone().take(n), xs.drop(n))
}

pub fn take<X: Value>(n: i32, xs: List<X>) -> List<X> {
    xs.take(count(n))
}

pub fn uncons<X: Value>(xs: List<X>) -> Option<(X, List<X>)> {
    xs.uncons()
}

pub fn zip<X: Value, Y: Value>(xs: List<X>, ys: List<Y>) -> List<(X, Y)> {
    xs.iter().cloned().zip(ys.iter().cloned()).collect()
}

pub fn zip_with<X: Value, Y: Value, Z: Value>(f: Fun<X, Fun<Y, Z>>, xs: List<X>, ys: List<Y>) -> List<Z> {
    xs.iter().zip(&ys).map(|(x, y)| f.call(x.clone()).call(y.clone())).collect()
}
