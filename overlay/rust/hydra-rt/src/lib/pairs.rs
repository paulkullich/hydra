//! `hydra.core.lib.pairs`

use crate::{Fun, Value};

pub fn bimap<A: Value, B: Value, C: Value, D: Value>(
    f: Fun<A, C>,
    g: Fun<B, D>,
    p: (A, B),
) -> (C, D) {
    (f.call(p.0), g.call(p.1))
}

pub fn first<A: Value, B: Value>(p: (A, B)) -> A {
    p.0
}

pub fn second<A: Value, B: Value>(p: (A, B)) -> B {
    p.1
}

pub fn pair<A: Value, B: Value>(a: A, b: B) -> (A, B) {
    (a, b)
}
