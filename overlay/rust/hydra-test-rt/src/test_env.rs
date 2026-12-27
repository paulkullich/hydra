//! Host implementation of hydra.core.test.testEnv.
use hydra_kernel::hydra::core::{
    bootstrap, graph::Graph, lexical, model::*, scoping, typing::InferenceContext,
};
use hydra_rt::Map;
use std::{cell::OnceCell, collections::BTreeMap};

pub fn test_context() -> InferenceContext {
    lexical::empty_inference_context()
}
thread_local! {static GRAPH: OnceCell<Graph> = const { OnceCell::new() };}
pub fn install(graph: Graph) {
    GRAPH.with(|c| assert!(c.set(graph).is_ok()));
}
pub fn test_graph<T: Into<Map<Name, Type>>, U: Into<Map<Name, Term>>>(types: T, terms: U) -> Graph {
    GRAPH.with(|cell| {
        cell.get_or_init(|| build(types.into(), terms.into()))
            .clone()
    })
}
pub fn build(types: Map<Name, Type>, terms: Map<Name, Term>) -> Graph {
    let schema = bootstrap::types_by_name()
        .iter()
        .chain(types.iter())
        .map(|(n, t)| (n.clone(), scoping::f_type_to_type_scheme(t.clone())))
        .collect::<BTreeMap<_, _>>();
    let elements = terms
        .iter()
        .map(|(n, t)| Binding {
            name: n.clone(),
            term: t.clone().into(),
            type_scheme: None.into(),
        })
        .collect();
    lexical::elements_to_graph(lexical::empty_graph(), schema.into(), elements)
}
