//! Shapes the type coder has to emit which hydra.core.model does not contain:
//! type parameters, a phantom parameter, a stored function, an alias with
//! parameters, and a generic recursive type. Each uses the standard derive list.

use hydra_rt::{Either, Fun, List, Str, Value, P};
use std::marker::PhantomData;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Parser<A: Value>(pub Fun<List<u32>, ParseResult<A>>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParseResult<A: Value> {
    Success(P<ParseSuccess<A>>),
    Failure(Str),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ParseSuccess<A: Value> {
    pub value: A,
    // The pointer goes around the whole type of the field, not inside the Option.
    pub rest: P<Option<ParseResult<A>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TypedName<A: Value>(pub Str, pub PhantomData<A>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Adapter<S: Value, T: Value> {
    pub encode: Fun<S, Either<Str, T>>,
}

// Aliases carry no bounds: rustc does not check them and warns if they do.
pub type SymmetricAdapter<T> = Adapter<T, T>;

// An unused parameter of a union: an uninhabited variant carries the marker.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum InvalidFill<T: Value, V: Value> {
    TypeMismatch(T),
    Phantom_(std::convert::Infallible, PhantomData<V>),
}

fn assert_value<T: Value>() {}

#[test]
fn generic_shapes_are_values() {
    assert_value::<Parser<i32>>();
    assert_value::<ParseResult<i32>>();
    assert_value::<TypedName<i32>>();
    assert_value::<SymmetricAdapter<i32>>();
}

#[test]
fn the_phantom_variant_needs_no_match_arm() {
    let fill: InvalidFill<i32, Str> = InvalidFill::TypeMismatch(1);
    match fill {
        InvalidFill::TypeMismatch(t) => assert_eq!(t, 1),
    }
}

#[test]
fn a_parser_can_be_called() {
    let parser: Parser<usize> = Parser(Fun::new(|input: List<u32>| {
        ParseResult::Success(P::new(ParseSuccess {
            value: input.len(),
            rest: P::new(None),
        }))
    }));
    match parser.0.call(List::new(vec![1, 2])) {
        ParseResult::Success(s) => assert_eq!(s.value, 2),
        ParseResult::Failure(e) => panic!("{e}"),
    }
}
