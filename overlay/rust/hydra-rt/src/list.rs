use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;
use std::slice;

/// A Hydra list: an immutable sequence which shares its storage.
///
/// Most kernel lists are built in one go and then mapped, folded, measured or
/// indexed; some are built by a fold with `cons` and then reversed; parsers walk
/// one long list from the front. So a list is a view (`start..end`) of a shared
/// buffer, preceded by a chain of the elements prepended since the buffer was
/// built:
///
/// - `clone`, `cons`, `first`, `len` and `uncons` take constant time;
/// - `drop`, `get` and `take` take constant time when nothing was prepended, and
///   otherwise step over the prepended elements they pass (`take` copies them);
/// - an operation which visits every element leaves a flat list.
///
/// A view keeps the whole of its buffer alive.
pub struct List<T> {
    // Prepended elements, nearest first; `cells` is the length of the chain.
    front: Option<Rc<Cell<T>>>,
    cells: u32,
    // The rest: `buffer[start..end]`. No buffer means no further elements.
    start: u32,
    end: u32,
    buffer: Option<Rc<Vec<T>>>,
}

struct Cell<T> {
    head: T,
    next: Option<Rc<Cell<T>>>,
}

// Without this, dropping a long chain would recurse once per cell.
impl<T> Drop for Cell<T> {
    fn drop(&mut self) {
        let mut next = self.next.take();
        while let Some(mut cell) = next.and_then(Rc::into_inner) {
            next = cell.next.take();
        }
    }
}

// Hydra lengths are int32, so a longer list is not a Hydra list.
fn index(n: usize) -> u32 {
    i32::try_from(n).expect("list too long") as u32
}

impl<T> List<T> {
    pub fn new(xs: Vec<T>) -> Self {
        if xs.is_empty() {
            return List::default();
        }
        List {
            front: None,
            cells: 0,
            start: 0,
            end: index(xs.len()),
            buffer: Some(Rc::new(xs)),
        }
    }

    pub fn len(&self) -> usize {
        (self.cells + (self.end - self.start)) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn iter(&self) -> Iter<'_, T> {
        Iter {
            front: self.front.as_deref(),
            cells: self.cells as usize,
            rest: self.flat().iter(),
        }
    }

    // The elements after the prepended ones.
    fn flat(&self) -> &[T] {
        match &self.buffer {
            Some(xs) => &xs[self.start as usize..self.end as usize],
            None => &[],
        }
    }

    pub fn first(&self) -> Option<&T> {
        match &self.front {
            Some(cell) => Some(&cell.head),
            None => self.flat().first(),
        }
    }

    pub fn last(&self) -> Option<&T> {
        self.flat().last().or_else(|| self.iter().last())
    }

    pub fn get(&self, i: usize) -> Option<&T> {
        match i.checked_sub(self.cells as usize) {
            Some(i) => self.flat().get(i),
            None => self.iter().nth(i),
        }
    }

    /// The list with one more element in front.
    pub fn cons(self, x: T) -> Self {
        index(self.len() + 1);
        List {
            front: Some(Rc::new(Cell { head: x, next: self.front.clone() })),
            cells: self.cells + 1,
            ..self
        }
    }

    /// All but the first `n` elements.
    pub fn drop(mut self, mut n: usize) -> Self {
        if n >= self.len() {
            return List::default();
        }
        while n > 0 && self.cells > 0 {
            self.front = self.front.and_then(|cell| cell.next.clone());
            self.cells -= 1;
            n -= 1;
        }
        self.start += n as u32;
        self
    }

    /// Whether two lists are the same view of the same storage.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        fn same<U>(a: &Option<Rc<U>>, b: &Option<Rc<U>>) -> bool {
            match (a, b) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            }
        }
        (self.cells, self.start, self.end) == (other.cells, other.start, other.end)
            && same(&self.front, &other.front)
            && same(&self.buffer, &other.buffer)
    }
}

impl<T: Clone> List<T> {
    /// The first element and the others.
    pub fn uncons(self) -> Option<(T, Self)> {
        let x = self.first()?.clone();
        Some((x, self.drop(1)))
    }

    /// The first `n` elements.
    pub fn take(mut self, n: usize) -> Self {
        if n >= self.len() {
            return self;
        }
        if n == 0 {
            return List::default();
        }
        if self.cells > 0 {
            return self.iter().take(n).cloned().collect();
        }
        self.end = self.start + n as u32;
        self
    }

    /// This list followed by another.
    ///
    /// A short list is prepended to a much longer one without copying the latter.
    pub fn concat(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        if self.len() * 8 <= other.len() {
            let mut xs: Vec<T> = self.iter().cloned().collect();
            let mut out = other;
            while let Some(x) = xs.pop() {
                out = out.cons(x);
            }
            return out;
        }
        let mut xs = Vec::with_capacity(self.len() + other.len());
        xs.extend(self.iter().cloned());
        xs.extend(other.iter().cloned());
        List::new(xs)
    }
}

pub struct Iter<'a, T> {
    front: Option<&'a Cell<T>>,
    cells: usize,
    rest: slice::Iter<'a, T>,
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        match self.front {
            Some(cell) => {
                self.front = cell.next.as_deref();
                self.cells -= 1;
                Some(&cell.head)
            }
            None => self.rest.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.cells + self.rest.len();
        (n, Some(n))
    }
}

impl<T> ExactSizeIterator for Iter<'_, T> {}

impl<'a, T> IntoIterator for &'a List<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

impl<T> FromIterator<T> for List<T> {
    fn from_iter<I: IntoIterator<Item = T>>(xs: I) -> Self {
        List::new(xs.into_iter().collect())
    }
}

impl<T> Default for List<T> {
    fn default() -> Self {
        List { front: None, cells: 0, start: 0, end: 0, buffer: None }
    }
}

impl<T> Clone for List<T> {
    fn clone(&self) -> Self {
        List {
            front: self.front.clone(),
            buffer: self.buffer.clone(),
            ..*self
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for List<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self).finish()
    }
}

impl<T: Eq> PartialEq for List<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && (self.ptr_eq(other) || self.iter().eq(other.iter()))
    }
}

impl<T: Eq> Eq for List<T> {}

impl<T: Ord> PartialOrd for List<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Lexicographic; a proper prefix comes first.
impl<T: Ord> Ord for List<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.ptr_eq(other) {
            Ordering::Equal
        } else {
            self.iter().cmp(other.iter())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The same elements stored in every way: flat, prepended, mixed, and as a view.
    fn forms(xs: &[i32]) -> Vec<List<i32>> {
        let mut out = vec![List::new([&[7, 8], xs, &[9]].concat()).drop(2).take(xs.len())];
        for n in 0..=xs.len() {
            let tail = List::new(xs[n..].to_vec());
            out.push(xs[..n].iter().rev().fold(tail, |acc, x| acc.cons(*x)));
        }
        out
    }

    #[test]
    fn every_form_behaves_alike() {
        for n in 0..6 {
            let xs: Vec<i32> = (0..n).collect();
            let v = |l: &List<i32>| l.iter().copied().collect::<Vec<_>>();
            for l in forms(&xs) {
                assert_eq!(v(&l), xs);
                assert_eq!(l.len(), xs.len());
                assert_eq!(l.iter().len(), xs.len());
                assert_eq!(l.first(), xs.first());
                assert_eq!(l.last(), xs.last());
                for i in 0..=xs.len() + 1 {
                    assert_eq!(l.get(i), xs.get(i));
                    assert_eq!(v(&l.clone().drop(i)), xs.iter().copied().skip(i).collect::<Vec<_>>());
                    assert_eq!(v(&l.clone().take(i)), xs.iter().copied().take(i).collect::<Vec<_>>());
                }
                let split = l.clone().uncons().map(|(x, rest)| (x, v(&rest)));
                assert_eq!(split, xs.split_first().map(|(x, rest)| (*x, rest.to_vec())));
                for m in forms(&xs) {
                    assert_eq!(l, m);
                    assert_eq!(l.cmp(&m), Ordering::Equal);
                    assert_eq!(v(&l.clone().concat(m)), [&xs[..], &xs[..]].concat());
                }
                assert!(l < l.clone().concat(List::new(vec![0])));
            }
        }
    }

    #[test]
    fn a_short_list_before_a_long_one() {
        let long: List<i32> = (0..100).collect();
        let both = List::new(vec![-2, -1]).concat(long.clone());
        assert_eq!(both, (-2..100).collect());
        assert!(both.drop(2).ptr_eq(&long));
    }

    #[test]
    fn cons_leaves_the_original_alone() {
        let a = List::new(vec![1]);
        let b = a.clone().cons(2);
        let c = a.clone().cons(3);
        assert_eq!((a, b, c), (List::new(vec![1]), List::new(vec![2, 1]), List::new(vec![3, 1])));
    }

    #[test]
    fn a_long_chain_does_not_overflow_the_stack() {
        let long = (0..1_000_000).fold(List::default(), |acc: List<i32>, x| acc.cons(x));
        let shared = long.clone();
        drop(long);
        assert_eq!(shared.first(), Some(&999_999));
        assert_eq!(shared.last(), Some(&0));
    }
}
