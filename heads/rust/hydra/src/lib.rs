//! Pure Hydra evaluation shared by the language CLI and embedding runtimes.
pub mod kernel;
pub mod repl;
pub mod sources;

use anyhow::{Context, Result};
use hydra_wire::{Bundle, MAX_FUEL, Value as V};
use serde_json::{Value as Json, json};

pub fn compile(snapshot: &[String], name: &str, related: &[String]) -> Result<Bundle> {
    hydra_frontend::compile(snapshot, name, related)
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("checking {name}"))
}

pub fn prepare(bundle: &Bundle, name: &str) -> Result<hydra_eval::Program> {
    hydra_eval::Program::prepare(bundle, &bundle.id())
        .map_err(|e| anyhow::anyhow!("checking {name}: {e:?}"))
}

pub fn execute(program: &hydra_eval::Program, name: &str, args: &[V]) -> Result<V> {
    program
        .run(name, args, MAX_FUEL)
        .map_err(|e| anyhow::anyhow!("evaluating {name}: {e:?}"))
}

pub fn evaluate(bundle: &Bundle, name: &str, args: &[V]) -> Result<V> {
    execute(&prepare(bundle, name)?, name, args)
}
