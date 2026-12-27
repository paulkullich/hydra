//! `hydra.core.lib.equality`

use crate::Value;

pub fn equal<X: Value>(a: X, b: X) -> bool {
    a == b
}
