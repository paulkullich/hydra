//! Source checkpoints and checked edits shared by language clients. The caller
//! owns persistence and supplies the exact new pin only after its commit.
mod edit;
mod snapshot;
use super::{Json, V, evaluate, json};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, Write},
    rc::Rc,
};

pub(crate) struct Snapshot {
    pub(crate) checked: hydra_frontend::Inspection,
    sources: Vec<Rc<String>>,
    symbols: BTreeMap<String, std::sync::Arc<hydra_frontend::SymbolInfo>>,
    imports: Rc<snapshot::Imports>,
}

#[derive(Default)]
pub(crate) struct Session {
    #[cfg(test)]
    preparations: usize,
    revisions: BTreeMap<String, Rc<Snapshot>>,
    pending: Option<Rc<Snapshot>>,
    passed: BTreeSet<String>,
    // Least recently used first. Never retain arguments or results.
    active: Option<Rc<Snapshot>>,
    programs: Vec<(String, hydra_eval::Program)>,
}

fn field<'a>(msg: &'a Json, key: &str) -> Result<&'a str> {
    msg[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .with_context(|| format!("expected {key}"))
}

fn restore(snapshot: &Json) -> Result<Rc<Snapshot>> {
    let sources = if snapshot["format"] == "hydra.source.1" {
        serde_json::from_value(snapshot["sources"].clone())?
    } else {
        // Older graph imports kept originals alongside a Python-specific AST.
        // Only those original texts are portable. Never execute the stored AST.
        snapshot
            .get(2)
            .and_then(Json::as_object)
            .context("no source checkpoint, reimport source")?
            .values()
            .map(|v| {
                v.as_str()
                    .map(String::from)
                    .context("expected module source")
            })
            .collect::<Result<_>>()?
    };
    Snapshot::check(sources)
}

impl Session {
    fn open(&mut self, msg: &Json, pin: &str) -> Result<Json> {
        let edits = msg["edits"].as_array().context("expected edit history")?;
        let parents: Vec<String> = serde_json::from_value(msg["parents"].clone())?;
        ensure!(edits.len() == parents.len(), "history length mismatch");
        let mut seen = BTreeSet::from([pin]);
        for parent in &parents {
            ensure!(
                !parent.is_empty() && seen.insert(parent.as_str()),
                "invalid revision history"
            );
        }
        let (start, mut state) = match parents
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, p)| self.revisions.get(p).map(|s| (i, s.clone())))
        {
            Some(found) => found,
            None => (0, restore(&msg["snapshot"])?),
        };
        let mut restored = Vec::new();
        for (parent, batch) in parents.iter().zip(edits).skip(start) {
            restored.push((parent.clone(), state.clone()));
            state = state.edit(batch)?.0;
        }
        if let Some(existing) = self.revisions.get(pin) {
            ensure!(
                existing.sources == state.sources,
                "conflicting revision {pin}"
            );
        }
        self.revisions.extend(restored);
        self.revisions
            .entry(pin.to_owned())
            .or_insert_with(|| state.clone());
        Ok(json!(state.list()))
    }

    fn reduce(&mut self, state: &Rc<Snapshot>, op: &str, msg: &Json) -> Result<Json> {
        let name = field(msg, "name")?;
        let args: Vec<V> = if op == "render" {
            vec![]
        } else {
            serde_json::from_value(msg["args"].clone())?
        };
        ensure!(args.iter().all(V::valid), "invalid argument");
        let result = self.evaluate_entry(state, name, &args)?;
        if op == "render" {
            let V::Text(text) = result else {
                bail!("expected a text result")
            };
            return Ok(json!(text));
        }
        Ok(edit::show(&hydra_wire::Expr::Lit(result)))
    }

    pub(crate) fn evaluate_entry(
        &mut self,
        state: &Rc<Snapshot>,
        name: &str,
        args: &[V],
    ) -> Result<V> {
        const ENTRIES: usize = 4;
        let same = self.active.as_ref().is_some_and(|s| Rc::ptr_eq(s, state));
        if let Some(index) = self.programs.iter().position(|(n, _)| same && n == name) {
            self.programs[index..].rotate_left(1);
        } else {
            let program = super::prepare(&state.compile(name, &[])?, name)?;
            #[cfg(test)]
            {
                self.preparations += 1;
            }
            if !same {
                self.programs.clear();
                self.active = Some(state.clone());
            } else if self.programs.len() == ENTRIES {
                self.programs.remove(0);
            }
            self.programs.push((name.to_owned(), program));
        }
        let (_, program) = self.programs.last().context("missing prepared entry")?;
        super::execute(program, name, args)
    }

    fn unit(&mut self, state: &Snapshot, base: &Snapshot, module: &str) -> Result<Json> {
        let tests = state.checked.tests(module).map_err(anyhow::Error::msg)?;
        ensure!(!tests.is_empty(), "no test terms");
        let mut unchanged = 0;
        let (mut executed, mut reused, mut failed) = (vec![], vec![], vec![]);
        for name in tests {
            let bundle = state.compile(&name, &[])?;
            let receipt = |b: &hydra_wire::Bundle| -> Result<String> {
                Ok(hydra_wire::digest(&serde_json::to_vec(&(
                    &name,
                    &b.kernel,
                    &b.primitives,
                    &b.terms,
                    &b.types,
                    &b.imports,
                ))?))
            };
            let id = receipt(&bundle)?;
            if base.symbols.contains_key(&name) && receipt(&base.compile(&name, &[])?)? == id {
                unchanged += 1;
            } else if self.passed.contains(&id) {
                reused.push(name);
            } else {
                let V::Pair(actual, expected) = evaluate(&bundle, &name, &[])? else {
                    bail!("expected test pair {name}")
                };
                executed.push(name.clone());
                if actual == expected {
                    self.passed.insert(id);
                } else {
                    failed.push(name)
                }
            }
        }
        Ok(json!({"executed":executed,"unchanged":unchanged,"reused":reused,"failed":failed}))
    }

    fn request(&mut self, msg: &Json) -> Result<Json> {
        let op = field(msg, "op")?;
        if matches!(op, "import" | "prepare" | "open") {
            self.pending = None
        }
        if op == "import" {
            let state = Snapshot::check(serde_json::from_value(msg["sources"].clone())?)?;
            let texts = state.sources.iter().map(|s| s.as_str()).collect::<Vec<_>>();
            let result = json!({"symbols":state.list(),"modules":state.checked.modules(),"snapshot":{"format":"hydra.source.1","sources":texts}});
            self.pending = Some(state);
            return Ok(result);
        }
        if op == "previewExport" {
            self.pending
                .as_ref()
                .context("no pending edit")?
                .export(field(msg, "module")?)?;
            return Ok(json!(true));
        }
        let pin = field(msg, "revision")?;
        if op == "accept" {
            let state = self.pending.take().context("no pending edit")?;
            ensure!(!self.revisions.contains_key(pin), "revision already exists");
            self.revisions.insert(pin.to_owned(), state);
            return Ok(json!(true));
        }
        if op == "open" {
            return self.open(msg, pin);
        }
        let state = self.revisions.get(pin).context("unknown revision")?.clone();
        match op {
            "prepare" => {
                let (candidate, names) = state.edit(&msg["changes"])?;
                let modules = candidate.affected(&names);
                if !names.is_empty() {
                    self.pending = Some(candidate)
                }
                Ok(json!({"names":names,"modules":modules}))
            }
            "hasSources" => Ok(json!(true)),
            "referenceReduce" | "render" => self.reduce(&state, op, msg),
            "export" => Ok(json!(state.export(field(msg, "module")?)?)),
            "unit" => {
                let base = self
                    .revisions
                    .get(field(msg, "base")?)
                    .context("unknown base")?
                    .clone();
                self.unit(&state, &base, field(msg, "module")?)
            }
            _ => state.read(op, msg),
        }
    }
}

pub fn serve() -> Result<()> {
    // Checked expressions survive across requests. Clone and drop them on
    // the same stack size used to parse large source closures.
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(serve_requests)?
        .join()
        .map_err(|_| anyhow::anyhow!("kernel failed"))?
}

fn serve_requests() -> Result<()> {
    let mut session = Session::default();
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let answer = serde_json::from_str(&line)
            .map_err(anyhow::Error::from)
            .and_then(|m| session.request(&m));
        let response = match answer {
            Ok(value) => json!({"ok":value}),
            Err(err) => json!({"error":format!("{err:#}")}),
        };
        serde_json::to_writer(&mut out, &response)?;
        writeln!(out)?;
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_entries_reuses_checked_code_within_a_revision() -> Result<()> {
        let mut session = Session::default();
        let state = Snapshot::check(vec![
            "module page\nterm a = \"A\"\nterm b = \"B\"\nterm c = \"C\"\nterm d = \"D\"\nterm e = \"E\"\n".into(),
        ])?;
        let render = |s: &mut Session, pin: &Rc<Snapshot>, term: &str| {
            s.reduce(pin, "render", &json!({"name":format!("page.{term}")}))
        };
        for name in ["a", "b", "c", "d", "a", "b"] {
            assert_eq!(render(&mut session, &state, name)?, name.to_uppercase());
        }
        assert_eq!(session.preparations, 4);
        assert!(render(&mut session, &state, "unknown").is_err());
        assert_eq!(render(&mut session, &state, "e")?, "E");
        assert_eq!(render(&mut session, &state, "a")?, "A");
        assert_eq!(session.preparations, 5);
        assert_eq!(render(&mut session, &state, "c")?, "C");
        assert_eq!(session.preparations, 6);
        let edits = json!([{"name":"page.c","body":{"string":"new"}}]);
        let next = state.edit(&edits)?.0;
        assert_eq!(render(&mut session, &next, "c")?, "new");
        assert_eq!(render(&mut session, &state, "c")?, "C");
        assert_eq!(session.preparations, 8);
        Ok(())
    }
}
