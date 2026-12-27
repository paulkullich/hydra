use std::cmp::Ordering;

/// The result of `hydra.core.lib.ordering.compare`.
///
/// This is the kernel type `hydra.core.util.Comparison`, defined here because
/// the primitive returns it and this crate cannot depend on generated code. The
/// generated name is an alias of this type.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Comparison {
    LessThan,
    EqualTo,
    GreaterThan,
}

impl From<Ordering> for Comparison {
    fn from(o: Ordering) -> Self {
        match o {
            Ordering::Less => Comparison::LessThan,
            Ordering::Equal => Comparison::EqualTo,
            Ordering::Greater => Comparison::GreaterThan,
        }
    }
}
