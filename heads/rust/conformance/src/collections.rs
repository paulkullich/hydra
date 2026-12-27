//! Higher-order operations give Hydra callbacks back to the generated reducer.
use super::primitives::{apply, optional};
use Term::{List as Seq, Literal as Lit, Map, Set};
use hydra_kernel::hydra::core::{
    graph::Graph,
    lexical,
    model::{IntegerValue::*, Literal::*, Term},
    ordering::term_order_key,
    reduction, strip,
};
use hydra_rt::{
    Either, Fun, List,
    lib::{lists, maps, sets},
};
fn pair(a: Term, b: Term) -> Term {
    Term::Pair((a, b).into())
}
fn rows(xs: &List<Term>) -> Option<List<List<Term>>> {
    xs.iter()
        .map(|x| match x {
            Seq(row) => Some(row.clone()),
            _ => None,
        })
        .collect()
}
fn key(g: &Graph, x: Term) -> Term {
    Result::from(term_order_key(g.clone(), x)).expect("order key")
}
fn clean(x: &Term) -> Term {
    strip::remove_term_annotations(x.clone())
}
pub fn normalize(x: &Term) -> Term {
    match x {
        Map(m) => Map(maps::from_list(
            m.iter().map(|(k, v)| (clean(k), v.clone())).collect(),
        )),
        Set(s) => Set(sets::from_list(s.iter().map(clean).collect())),
        _ => x.clone(),
    }
}
fn call(g: &Graph, f: &Term, x: Term) -> Term {
    Result::from(reduction::reduce_term(
        lexical::empty_inference_context(),
        g.clone(),
        true,
        apply(f, x),
    ))
    .expect("callback reduction")
}
fn predicate(g: &Graph, f: &Term) -> Fun<Term, bool> {
    let g = g.clone();
    let f = f.clone();
    Fun::new(move |v| match call(&g, &f, v) {
        Lit(Boolean(b)) => b,
        _ => panic!("non-boolean predicate"),
    })
}
pub fn dispatch(g: &Graph, name: &str, args: &[Term]) -> Option<Term> {
    let ordered = |xs: List<Term>| {
        let mut v = xs.iter().cloned().collect::<Vec<_>>();
        v.sort_by_cached_key(|x| key(g, x.clone()));
        Seq(hydra_rt::list(v))
    };
    Some(match (name, args) {
        ("lists.at", [Lit(Integer(Int32(i))), Seq(xs)]) => optional(lists::at(*i, xs.clone())),
        ("lists.init", [Seq(xs)]) => optional(lists::init(xs.clone()).map(Seq)),
        ("lists.last", [Seq(xs)]) => optional(lists::last(xs.clone())),
        ("lists.tail", [Seq(xs)]) => optional(xs.clone().uncons().map(|(_, tail)| Seq(tail))),
        ("lists.uncons", [Seq(xs)]) => {
            optional(xs.clone().uncons().map(|(x, tail)| pair(x, Seq(tail))))
        }
        ("lists.drop", [Lit(Integer(Int32(n))), Seq(xs)]) => Seq(lists::drop(*n, xs.clone())),
        ("lists.take", [Lit(Integer(Int32(n))), Seq(xs)]) => Seq(lists::take(*n, xs.clone())),
        ("lists.replicate", [Lit(Integer(Int32(n))), x]) => Seq(lists::replicate(*n, x.clone())),
        ("lists.isEmpty", [Seq(xs)]) => Lit(Boolean(xs.is_empty())),
        ("lists.member", [x, Seq(xs)]) => Lit(Boolean(lists::member(x.clone(), xs.clone()))),
        ("lists.reverse", [Seq(xs)]) => Seq(lists::reverse(xs.clone())),
        ("lists.distinct", [Seq(xs)]) => Seq(lists::distinct(xs.clone())),
        ("lists.sort", [Seq(xs)]) => ordered(xs.clone()),
        ("lists.sortBy", [f, Seq(xs)]) => {
            let mut v = xs.iter().cloned().collect::<Vec<_>>();
            v.sort_by_cached_key(|x| key(g, call(g, f, x.clone())));
            Seq(hydra_rt::list(v))
        }
        ("lists.group", [Seq(xs)]) => {
            let v = xs.iter().cloned().collect::<Vec<_>>();
            Seq(v
                .chunk_by(|a, b| a == b)
                .map(|r| Seq(hydra_rt::list(r.to_vec())))
                .collect())
        }
        ("lists.transpose", [Seq(xs)]) => {
            let rs = rows(xs)?;
            Seq((0..rs.iter().map(List::len).max().unwrap_or(0))
                .map(|i| Seq(rs.iter().filter_map(|r| r.get(i).cloned()).collect()))
                .collect())
        }
        ("lists.concat", [Seq(xs)]) => Seq(lists::concat(rows(xs)?)),
        ("lists.join", [Seq(sep), Seq(xs)]) => Seq(lists::join(sep.clone(), rows(xs)?)),
        ("lists.intersperse", [sep, Seq(xs)]) => Seq(lists::intersperse(sep.clone(), xs.clone())),
        ("lists.zip", [Seq(xs), Seq(ys)]) => Seq(xs
            .iter()
            .zip(ys)
            .map(|(x, y)| pair(x.clone(), y.clone()))
            .collect()),
        ("lists.zipWith", [f, Seq(xs), Seq(ys)]) => Seq(xs
            .iter()
            .zip(ys)
            .map(|(x, y)| call(g, &apply(f, x.clone()), y.clone()))
            .collect()),
        ("lists.filter", [f, Seq(xs)]) => Seq(lists::filter(predicate(g, f), xs.clone())),
        ("lists.find", [f, Seq(xs)]) => optional(lists::find(predicate(g, f), xs.clone())),
        ("lists.takeWhile", [f, Seq(xs)]) => Seq(lists::span(predicate(g, f), xs.clone()).0),
        ("lists.dropWhile", [f, Seq(xs)]) => Seq(lists::drop_while(predicate(g, f), xs.clone())),
        ("lists.partition" | "lists.span", [f, Seq(xs)]) => {
            let op = if name == "lists.span" {
                lists::span
            } else {
                lists::partition
            };
            let (a, b) = op(predicate(g, f), xs.clone());
            pair(Seq(a), Seq(b))
        }
        ("lists.map", [f, Seq(xs)]) => Seq(xs.iter().map(|x| call(g, f, x.clone())).collect()),
        ("lists.apply", [Seq(fs), Seq(xs)]) => Seq(fs
            .iter()
            .flat_map(|f| xs.iter().map(move |x| call(g, f, x.clone())))
            .collect()),
        ("lists.bind", [Seq(xs), f]) => Seq(lists::concat(rows(
            &xs.iter().map(|x| call(g, f, x.clone())).collect(),
        )?)),
        ("lists.foldl", [f, init, Seq(xs)]) => xs
            .iter()
            .fold(init.clone(), |a, x| call(g, &apply(f, a), x.clone())),
        ("lists.foldr", [f, init, Seq(xs)]) => lists::reverse(xs.clone())
            .iter()
            .fold(init.clone(), |a, x| call(g, &apply(f, x.clone()), a)),
        ("optionals.match", [Term::Optional(m), default, f]) => match m.as_ref() {
            None => default.clone(),
            Some(x) => call(g, f, x.clone()),
        },
        ("optionals.given", [x]) => optional(Some(x.clone())),
        ("optionals.none", []) => optional(None),
        ("optionals.map", [f, Term::Optional(m)]) => {
            optional(m.as_ref().clone().map(|x| call(g, f, x)))
        }
        ("optionals.givens", [Seq(xs)]) => Seq(xs
            .iter()
            .filter_map(|x| {
                if let Term::Optional(v) = x {
                    v.as_ref().clone()
                } else {
                    None
                }
            })
            .collect()),
        ("maps.isEmpty", [Map(m)]) => Lit(Boolean(m.is_empty())),
        ("maps.alter", [f, k, Map(m)]) => {
            let k = clean(k);
            let Term::Optional(mv) = call(g, f, optional(m.get(&k).cloned())) else {
                return None;
            };
            Map(match mv.as_ref() {
                Some(v) => maps::insert(k, v.clone(), m.clone()),
                None => maps::delete(k, m.clone()),
            })
        }
        ("maps.empty", []) => Map(maps::empty()),
        ("maps.singleton", [k, v]) => Map(maps::singleton(clean(k), v.clone())),
        ("maps.fromList", [Seq(xs)]) => Map(maps::from_list(
            xs.iter()
                .map(|x| {
                    if let Term::Pair(p) = x {
                        Some((clean(&p.0), p.1.clone()))
                    } else {
                        None
                    }
                })
                .collect::<Option<_>>()?,
        )),
        ("maps.lookup", [k, Map(m)]) => optional(m.get(&clean(k)).cloned()),
        ("maps.insert", [k, v, Map(m)]) => Map(maps::insert(clean(k), v.clone(), m.clone())),
        ("maps.delete", [k, Map(m)]) => Map(maps::delete(clean(k), m.clone())),
        ("maps.keys", [Map(m)]) => ordered(maps::keys(m.clone())),
        ("maps.toList", [Map(m)]) => {
            Seq(m.iter().map(|(k, v)| pair(k.clone(), v.clone())).collect())
        }
        ("maps.size", [Map(m)]) => Lit(Integer(Int32(maps::size(m.clone())))),
        ("sets.fromList", [Seq(xs)]) => Set(sets::from_list(xs.iter().map(clean).collect())),
        ("sets.toList", [Set(s)]) => ordered(s.iter().cloned().collect()),
        ("sets.singleton", [x]) => Set(sets::from_list(hydra_rt::list([clean(x)]))),
        ("eithers.left", [x]) => Term::Either(Either::Left(x.clone()).into()),
        ("eithers.right", [x]) => Term::Either(Either::Right(x.clone()).into()),
        ("eithers.either", [l, r, Term::Either(e)]) => match e.as_ref() {
            Either::Left(x) => call(g, l, x.clone()),
            Either::Right(x) => call(g, r, x.clone()),
        },
        ("eithers.map", [f, Term::Either(e)]) => match e.as_ref() {
            Either::Left(_) => Term::Either(e.clone()),
            Either::Right(x) => Term::Either(Either::Right(call(g, f, x.clone())).into()),
        },
        _ => return None,
    })
}
