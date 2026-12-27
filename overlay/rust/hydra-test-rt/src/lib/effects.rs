use hydra_rt::{Effect, Fun, List, Value};
pub fn pure<X: Value>(x: X) -> Effect<X> {
    Fun::new(move |()| x.clone())
}
pub fn bind<X: Value, Y: Value>(e: Effect<X>, f: Fun<X, Effect<Y>>) -> Effect<Y> {
    Fun::new(move |()| f.call(e.call(())).call(()))
}
pub fn apply<X: Value, Y: Value>(f: Effect<Fun<X, Y>>, x: Effect<X>) -> Effect<Y> {
    Fun::new(move |()| f.call(()).call(x.call(())))
}
pub fn compose<X: Value, Y: Value, Z: Value>(
    f: Fun<X, Effect<Y>>,
    g: Fun<Y, Effect<Z>>,
    x: X,
) -> Effect<Z> {
    bind(f.call(x), g)
}
pub fn map<X: Value, Y: Value>(f: Fun<X, Y>, e: Effect<X>) -> Effect<Y> {
    Fun::new(move |()| f.call(e.call(())))
}
pub fn map_list<X: Value, Y: Value>(f: Fun<X, Effect<Y>>, xs: List<X>) -> Effect<List<Y>> {
    Fun::new(move |()| xs.iter().map(|x| f.call(x.clone()).call(())).collect())
}
pub fn map_optional<X: Value, Y: Value>(f: Fun<X, Effect<Y>>, x: Option<X>) -> Effect<Option<Y>> {
    Fun::new(move |()| x.clone().map(|v| f.call(v).call(())))
}
pub fn fold_list<X: Value, Y: Value>(
    f: Fun<X, Fun<Y, Effect<X>>>,
    init: X,
    xs: List<Y>,
) -> Effect<X> {
    Fun::new(move |()| {
        xs.iter()
            .fold(init.clone(), |a, x| f.call(a).call(x.clone()).call(()))
    })
}
