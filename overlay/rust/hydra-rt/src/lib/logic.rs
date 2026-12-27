//! `hydra.core.lib.logic`

pub fn and(a: bool, b: impl FnOnce() -> bool) -> bool {
    a && b()
}

// Generated code uses a native `if` for a saturated call.
pub fn if_else<X>(c: bool, a: impl FnOnce() -> X, b: impl FnOnce() -> X) -> X {
    if c {
        a()
    } else {
        b()
    }
}

pub fn not(a: bool) -> bool {
    !a
}

pub fn or(a: bool, b: impl FnOnce() -> bool) -> bool {
    a || b()
}
