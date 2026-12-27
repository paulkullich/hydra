//! Test the real language frontend with no worker process or Python caches.
use hydra_wire::Bundle;

pub fn checked(source: &str) -> Bundle {
    let sources = [source.to_owned()];
    let inventory = hydra_frontend::inspect(&sources).expect("invalid test module");
    let symbols = inventory["symbols"].as_array().unwrap();
    let entries: Vec<_> = symbols
        .iter()
        .filter(|s| s["kind"] == "term")
        .map(|s| s["name"].as_str().unwrap().to_owned())
        .collect();
    let (first, related) = entries.split_first().expect("no test definitions");
    let bundle = hydra_frontend::compile(&sources, first, related).expect("test compilation");
    assert_eq!(bundle.terms.len(), entries.len());
    bundle.verify(&bundle.id()).unwrap();
    bundle
}
