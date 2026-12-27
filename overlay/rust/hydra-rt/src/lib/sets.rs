//! `hydra.core.lib.sets`

use crate::{Fun, List, Set, Value};

pub fn delete<X: Value>(x: X, xs: Set<X>) -> Set<X> {
    if !xs.contains(&x) {
        return xs;
    }
    let mut out = (*xs).clone();
    out.remove(&x);
    Set::new(out)
}

pub fn difference<X: Value>(a: Set<X>, b: Set<X>) -> Set<X> {
    Set::new(a.difference(&b).cloned().collect())
}

pub fn empty<X: Value>() -> Set<X> {
    Set::default()
}

pub fn filter<X: Value>(f: Fun<X, bool>, xs: Set<X>) -> Set<X> {
    Set::new(
        xs.iter()
            .filter(|x| f.call((*x).clone()))
            .cloned()
            .collect(),
    )
}

pub fn from_list<X: Value>(xs: List<X>) -> Set<X> {
    Set::new(xs.iter().cloned().collect())
}

pub fn insert<X: Value>(x: X, xs: Set<X>) -> Set<X> {
    if xs.contains(&x) {
        return xs;
    }
    let mut out = (*xs).clone();
    out.insert(x);
    Set::new(out)
}

pub fn intersection<X: Value>(a: Set<X>, b: Set<X>) -> Set<X> {
    Set::new(a.intersection(&b).cloned().collect())
}

pub fn is_empty<X: Value>(xs: Set<X>) -> bool {
    xs.is_empty()
}

pub fn map<X: Value, Y: Value>(f: Fun<X, Y>, xs: Set<X>) -> Set<Y> {
    Set::new(xs.iter().map(|x| f.call(x.clone())).collect())
}

pub fn member<X: Value>(x: X, xs: Set<X>) -> bool {
    xs.contains(&x)
}

pub fn singleton<X: Value>(x: X) -> Set<X> {
    Set::new([x].into())
}

pub fn to_list<X: Value>(xs: Set<X>) -> List<X> {
    xs.iter().cloned().collect()
}

pub fn union<X: Value>(a: Set<X>, b: Set<X>) -> Set<X> {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    Set::new(a.union(&b).cloned().collect())
}

pub fn unions<X: Value>(xss: List<Set<X>>) -> Set<X> {
    Set::new(xss.iter().flat_map(|xs| xs.iter().cloned()).collect())
}

pub fn size<X: Value>(xs: Set<X>) -> i32 {
    xs.len().try_into().expect("set size exceeds int32")
}
