//! `hydra.core.lib.functions`

use crate::Value;

pub fn identity<X: Value>(x: X) -> X {
    x
}
