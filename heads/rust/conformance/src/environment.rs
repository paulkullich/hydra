//! Load the same evaluator modules as the Python suite, through the generated decoder.
use hydra_kernel::hydra::core::{
    bootstrap, decode,
    graph::{Graph, Primitive},
    json, lexical,
    model::*,
    packaging::*,
    scoping, strip,
};
use hydra_rt::{Either, Fun, list};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

fn json_value(v: Value) -> json::model::Value {
    use json::model::Value as J;
    match v {
        Value::String(x) => J::String(x.into()),
        Value::Number(n) => J::Number(n.to_string().parse().unwrap()),
        Value::Null => J::Null,
        Value::Bool(b) => J::Boolean(b),
        Value::Array(xs) => J::Array(xs.into_iter().map(json_value).collect()),
        Value::Object(xs) => J::Object(
            xs.into_iter()
                .map(|(k, v)| (k.into(), json_value(v)))
                .collect(),
        ),
    }
}
fn right<E: std::fmt::Debug, T>(e: Either<E, T>) -> T {
    Result::from(e).unwrap()
}
const TERMS: &[&str] = &[
    "annotations",
    "constants",
    "decode.model",
    "dependencies",
    "encode.model",
    "extract.model",
    "lexical",
    "rewriting",
    "scoping",
    "print.model",
    "strip",
    "variables",
];
pub fn install() -> Module {
    let mut math = None;
    use hydra_kernel_tests::hydra::core::test::test_graph;
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../dist/json/hydra-kernel/src/main/json");
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let schema = bootstrap::types_by_name();
    let mut primitives = vec![];
    let mut bindings = vec![];
    for item in manifest["mainModules"].as_array().unwrap() {
        let name = item.as_str().unwrap();
        let Some(suffix) = name.strip_prefix("hydra.core.") else {
            continue;
        };
        if !suffix.starts_with("lib.") && !TERMS.contains(&suffix) {
            continue;
        }
        if suffix == "lib.defaults" {
            continue;
        }
        let data = std::fs::read(root.join(name.replace('.', "/") + ".json")).unwrap();
        let mut reader = serde_json::Deserializer::from_slice(&data);
        reader.disable_recursion_limit();
        let raw = json_value(Value::deserialize(&mut reader).unwrap());
        let ty = Name("hydra.core.packaging.Module".into());
        let term = right(json::decode::from_json(
            schema.clone(),
            false,
            ty.clone(),
            Type::Variable(ty),
            raw,
        ));
        let module = right(decode::packaging::module(lexical::empty_graph(), term));
        assert_eq!(module.name.0.as_str(), name);
        if suffix == "lib.math" {
            math = Some(module.clone());
        }
        for def in &module.definitions {
            match def {
                Definition::Primitive(p) => {
                    let key = p.name.0.clone();
                    primitives.push(Primitive {
                        definition: p.clone(),
                        implementation: Fun::new(move |graph: Graph| {
                            let key = key.clone();
                            Fun::new(move |args| crate::primitives::invoke(&key, &graph, args))
                        }),
                    });
                }
                Definition::Term(d) => bindings.push(Binding {
                    name: d.name.clone(),
                    term: strip::remove_types_from_term(d.body.clone()).into(),
                    type_scheme: d
                        .signature
                        .clone()
                        .map(scoping::term_signature_to_type_scheme)
                        .into(),
                }),
                _ => (),
            }
        }
    }
    assert!(!primitives.is_empty() && !bindings.is_empty());
    let base = hydra_test_rt::test_env::build(test_graph::test_types(), test_graph::test_terms());
    bindings.extend(base.bound_terms.iter().map(|(n, t)| Binding {
        name: n.clone(),
        term: t.clone().into(),
        type_scheme: None.into(),
    }));
    let parent = lexical::graph_with_primitives(list(primitives), list([]));
    hydra_test_rt::test_env::install(lexical::elements_to_graph(
        parent,
        base.schema_types,
        list(bindings),
    ));
    math.expect("missing canonical math declarations")
}
