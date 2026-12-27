//! `hydra.core.lib.maps`

use crate::{Fun, List, Map, Value};

pub fn alter<V: Value, K: Value>(f: Fun<Option<V>, Option<V>>, k: K, m: Map<K, V>) -> Map<K, V> {
    let old = lookup(k.clone(), m.clone());
    match f.call(old) {
        Some(v) => insert(k, v, m),
        None => delete(k, m),
    }
}

/// If two keys become equal, the binding of the greater one is kept.
pub fn bimap<K1: Value, K2: Value, V1: Value, V2: Value>(
    f: Fun<K1, K2>,
    g: Fun<V1, V2>,
    m: Map<K1, V1>,
) -> Map<K2, V2> {
    Map::new(
        m.iter()
            .map(|(k, v)| (f.call(k.clone()), g.call(v.clone())))
            .collect(),
    )
}

pub fn delete<K: Value, V: Value>(k: K, m: Map<K, V>) -> Map<K, V> {
    if !m.contains_key(&k) {
        return m;
    }
    let mut out = (*m).clone();
    out.remove(&k);
    Map::new(out)
}

pub fn elems<K: Value, V: Value>(m: Map<K, V>) -> List<V> {
    m.values().cloned().collect()
}

pub fn empty<K: Value, V: Value>() -> Map<K, V> {
    Map::default()
}

pub fn filter<V: Value, K: Value>(f: Fun<V, bool>, m: Map<K, V>) -> Map<K, V> {
    select(m, |_, v| f.call(v.clone()))
}

pub fn filter_with_key<K: Value, V: Value>(f: Fun<K, Fun<V, bool>>, m: Map<K, V>) -> Map<K, V> {
    select(m, |k, v| f.call(k.clone()).call(v.clone()))
}

pub fn find_with_default<V: Value, K: Value>(default: impl FnOnce() -> V, k: K, m: Map<K, V>) -> V {
    m.get(&k).cloned().unwrap_or_else(default)
}

/// The last of several bindings of one key is kept.
pub fn from_list<K: Value, V: Value>(kvs: List<(K, V)>) -> Map<K, V> {
    Map::new(kvs.iter().cloned().collect())
}

pub fn insert<K: Value, V: Value>(k: K, v: V, m: Map<K, V>) -> Map<K, V> {
    let mut out = (*m).clone();
    out.insert(k, v);
    Map::new(out)
}

pub fn is_empty<K: Value, V: Value>(m: Map<K, V>) -> bool {
    m.is_empty()
}

pub fn keys<K: Value, V: Value>(m: Map<K, V>) -> List<K> {
    m.keys().cloned().collect()
}

pub fn lookup<K: Value, V: Value>(k: K, m: Map<K, V>) -> Option<V> {
    m.get(&k).cloned()
}

pub fn map<V1: Value, V2: Value, K: Value>(f: Fun<V1, V2>, m: Map<K, V1>) -> Map<K, V2> {
    Map::new(
        m.iter()
            .map(|(k, v)| (k.clone(), f.call(v.clone())))
            .collect(),
    )
}

pub fn member<K: Value, V: Value>(k: K, m: Map<K, V>) -> bool {
    m.contains_key(&k)
}

fn select<K: Value, V: Value>(m: Map<K, V>, f: impl Fn(&K, &V) -> bool) -> Map<K, V> {
    Map::new(
        m.iter()
            .filter(|(k, v)| f(k, v))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    )
}

pub fn singleton<K: Value, V: Value>(k: K, v: V) -> Map<K, V> {
    Map::new([(k, v)].into())
}

pub fn size<K: Value, V: Value>(m: Map<K, V>) -> i32 {
    m.len() as i32
}

pub fn to_list<K: Value, V: Value>(m: Map<K, V>) -> List<(K, V)> {
    m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Left-biased.
pub fn union<K: Value, V: Value>(a: Map<K, V>, b: Map<K, V>) -> Map<K, V> {
    if a.is_empty() {
        return b;
    }
    let mut out = (*b).clone();
    out.extend(a.iter().map(|(k, v)| (k.clone(), v.clone())));
    Map::new(out)
}

pub fn map_keys<K: Value, L: Value, V: Value>(f: Fun<K, L>, m: Map<K, V>) -> Map<L, V> {
    m.iter()
        .map(|(k, v)| (f.call(k.clone()), v.clone()))
        .collect::<std::collections::BTreeMap<_, _>>()
        .into()
}
pub fn difference<K: Value, V: Value>(a: Map<K, V>, b: Map<K, V>) -> Map<K, V> {
    filter_with_key(
        Fun::new(move |k: K| {
            let keep = !b.contains_key(&k);
            Fun::new(move |_| keep)
        }),
        a,
    )
}
pub fn intersection<K: Value, V: Value>(a: Map<K, V>, b: Map<K, V>) -> Map<K, V> {
    filter_with_key(
        Fun::new(move |k: K| {
            let keep = b.contains_key(&k);
            Fun::new(move |_| keep)
        }),
        a,
    )
}
pub fn unions<K: Value, V: Value>(ms: List<Map<K, V>>) -> Map<K, V> {
    ms.iter().cloned().fold(empty(), union)
}
