//! Runtime foundation types for Rust code generated from Hydra.
//!
//! Generated code names only these aliases and types, never `Box`, `Vec`,
//! `BTreeMap` or `BTreeSet`, so the pointer strategy can change here alone.
//! They are backed by `Rc`: Hydra data is immutable and acyclic, so a clone is a
//! counter increment and nothing can leak. `Rc` is not `Send`; a host which moves
//! values between threads needs `Arc` here instead.
//!
//! Every type here is `Clone + Debug + PartialEq + Eq + PartialOrd + Ord`
//! (given suitable arguments), so that generated types share one derive list.

mod comparison;
mod either;
mod float;
mod fun;
mod lazy;
mod list;
// The crate root is also called lib, so the file needs naming.
#[path = "lib/mod.rs"]
pub mod lib;
mod numeric;
mod str;

pub use comparison::Comparison;
pub use either::Either;
pub use float::{F32, F64};
pub use fun::Fun;
pub use lazy::Lazy;
pub use list::List;
pub use lib::math::{Integral, Numeric};
pub use numeric::{BigInt, Decimal, ParseNumberError};
pub use str::Str;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::rc::Rc;

/// The pointer used for recursive fields.
pub type P<T> = Rc<T>;

/// A Hydra map.
pub type Map<K, V> = Rc<BTreeMap<K, V>>;

/// A Hydra set.
pub type Set<T> = Rc<BTreeSet<T>>;

/// A list with the given elements.
pub fn list<T>(xs: impl Into<Vec<T>>) -> List<T> {
    List::new(xs.into())
}

/// A map with the given entries.
pub fn map<K: Ord, V>(kvs: impl Into<BTreeMap<K, V>>) -> Map<K, V> {
    Map::new(kvs.into())
}

/// A set with the given elements.
pub fn set<T: Ord>(xs: impl Into<BTreeSet<T>>) -> Set<T> {
    Set::new(xs.into())
}

/// A bigint literal. Panics if the text is not one, as do the functions for
/// other literals: generated code calls them with text its generator printed.
pub fn bigint(s: &str) -> BigInt {
    s.parse().expect("a bigint literal")
}

/// A binary literal, in base64.
pub fn binary(s: &str) -> List<u8> {
    lib::literals::base64_to_binary(s.into())
}

/// A decimal literal.
pub fn decimal(s: &str) -> Decimal {
    s.parse().expect("a decimal literal")
}

/// A float32 literal, which may be `NaN`, `Infinity` or `-Infinity`.
pub fn float32(s: &str) -> F32 {
    F32(s.parse().expect("a float32 literal"))
}

/// A float64 literal; see [`float32`].
pub fn float64(s: &str) -> F64 {
    F64(s.parse().expect("a float64 literal"))
}

/// The Hydra unit type.
pub type Unit = ();

/// The single bound placed on every type variable in generated code.
pub trait Value: Clone + Debug + Eq + Ord + 'static {}

impl<T: Clone + Debug + Eq + Ord + 'static> Value for T {}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_value<T: Value>() {}

    #[test]
    fn every_foundation_type_is_a_value() {
        assert_value::<P<i32>>();
        assert_value::<List<i32>>();
        assert_value::<Map<Str, i32>>();
        assert_value::<Set<i32>>();
        assert_value::<Fun<i32, i32>>();
        assert_value::<Lazy<i32>>();
        assert_value::<Either<i32, Str>>();
        assert_value::<Unit>();
        assert_value::<F32>();
        assert_value::<F64>();
        assert_value::<BigInt>();
        assert_value::<Decimal>();
    }

    #[test]
    fn cloning_a_container_shares_it() {
        let list: List<i32> = List::new(vec![1, 2, 3]);
        let map: Map<i32, i32> = Map::new(BTreeMap::from([(1, 2)]));
        let set: Set<i32> = Set::new(BTreeSet::from([1]));
        assert!(list.ptr_eq(&list.clone()));
        assert!(Rc::ptr_eq(&map, &map.clone()));
        assert!(Rc::ptr_eq(&set, &set.clone()));
    }
}

/// An effect stays suspended until a host explicitly runs it.
pub type Effect<T> = Fun<(), T>;
