use std::cell::{OnceCell, RefCell};
use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

type Thunk<T> = Box<dyn FnOnce() -> T>;

struct Cell<T> {
    value: OnceCell<T>,
    thunk: RefCell<Option<Thunk<T>>>,
}

/// A memoised, shared, deferred value. Clones share the result.
///
/// Comparing two lazy values forces both. `Debug` does not force.
pub struct Lazy<T>(Rc<Cell<T>>);

impl<T: 'static> Lazy<T> {
    pub fn new(f: impl FnOnce() -> T + 'static) -> Self {
        Lazy(Rc::new(Cell {
            value: OnceCell::new(),
            thunk: RefCell::new(Some(Box::new(f))),
        }))
    }
}

impl<T> Lazy<T> {
    /// Evaluate on first use, then return the stored value.
    ///
    /// Panics if the value depends on itself.
    pub fn force(&self) -> &T {
        self.0.value.get_or_init(|| {
            let thunk = self.0.thunk.borrow_mut().take();
            let thunk = thunk.expect("lazy value depends on itself, or its evaluation panicked");
            thunk()
        })
    }
}

impl<T> Clone for Lazy<T> {
    fn clone(&self) -> Self {
        Lazy(Rc::clone(&self.0))
    }
}

impl<T: fmt::Debug> fmt::Debug for Lazy<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.value.get() {
            Some(v) => fmt::Debug::fmt(v, f),
            None => f.write_str("<unevaluated>"),
        }
    }
}

impl<T: PartialEq> PartialEq for Lazy<T> {
    fn eq(&self, other: &Self) -> bool {
        self.force() == other.force()
    }
}

impl<T: Eq> Eq for Lazy<T> {}

impl<T: PartialOrd> PartialOrd for Lazy<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.force().partial_cmp(other.force())
    }
}

impl<T: Ord> Ord for Lazy<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.force().cmp(other.force())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell as Counter;

    #[test]
    fn evaluates_once_and_only_on_demand() {
        let runs = Rc::new(Counter::new(0));
        let seen = Rc::clone(&runs);
        let a = Lazy::new(move || {
            seen.set(seen.get() + 1);
            42
        });
        let b = a.clone();
        assert_eq!(format!("{a:?}"), "<unevaluated>");
        assert_eq!(runs.get(), 0);
        assert_eq!(*a.force(), 42);
        assert_eq!(*b.force(), 42);
        assert_eq!(runs.get(), 1);
        assert_eq!(format!("{b:?}"), "42");
    }
}
