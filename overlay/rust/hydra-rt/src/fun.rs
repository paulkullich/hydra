use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

/// A stored function value.
///
/// Functions cannot be compared by behaviour, so they compare by identity: a
/// value equals its clones and nothing else. The order between distinct
/// functions is by allocation address; it is consistent within one run and
/// differs between runs, so it must not reach any output.
pub struct Fun<A, B>(Rc<dyn Fn(A) -> B>);

impl<A, B> Fun<A, B> {
    pub fn new(f: impl Fn(A) -> B + 'static) -> Self {
        Fun(Rc::new(f))
    }

    pub fn call(&self, a: A) -> B {
        (self.0)(a)
    }

    // The data address only: vtable pointers for one type are not unique.
    fn address(&self) -> *const u8 {
        Rc::as_ptr(&self.0) as *const u8
    }
}

impl<A, B> Clone for Fun<A, B> {
    fn clone(&self) -> Self {
        Fun(Rc::clone(&self.0))
    }
}

impl<A, B> fmt::Debug for Fun<A, B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<function>")
    }
}

impl<A, B> PartialEq for Fun<A, B> {
    fn eq(&self, other: &Self) -> bool {
        self.address() == other.address()
    }
}

impl<A, B> Eq for Fun<A, B> {}

impl<A, B> PartialOrd for Fun<A, B> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<A, B> Ord for Fun<A, B> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.address().cmp(&other.address())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_and_compares_by_identity() {
        let k = 10;
        let f: Fun<i32, i32> = Fun::new(move |x| x + k);
        let g: Fun<i32, i32> = Fun::new(move |x| x + k);
        assert_eq!(f.call(1), 11);
        assert_eq!(f, f.clone());
        assert_ne!(f, g);
        assert_eq!(f.cmp(&g), g.cmp(&f).reverse());
        assert_eq!(format!("{f:?}"), "<function>");
    }
}
