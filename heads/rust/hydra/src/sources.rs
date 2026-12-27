//! Order imports once. The embedding runtime chooses where modules live and who can import them.
use anyhow::{Result, bail, ensure};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

pub fn identifier(name: &str) -> bool {
    !name.is_empty()
        && !name.as_bytes()[0].is_ascii_digit()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn builtin(name: &str) -> bool {
    matches!(name, "hydra.core.model" | "hydra.core.packaging")
        || matches!(
            name.strip_prefix("hydra.core.lib."),
            Some(
                "strings"
                    | "eithers"
                    | "lists"
                    | "logic"
                    | "math"
                    | "optionals"
                    | "pairs"
                    | "equality"
                    | "ordering"
                    | "literals"
                    | "regex"
                    | "maps"
                    | "sets"
            )
        )
}

pub fn imports<'a>(name: &str, source: &'a str) -> Result<Vec<&'a str>> {
    let mut lines = source
        .lines()
        .map(|s| s.split('#').next().unwrap().trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.split_whitespace().collect::<Vec<_>>());
    ensure!(
        lines.next().as_deref() == Some(&["module", name][..]),
        "expected module {name}"
    );
    let mut dependencies = Vec::new();
    for words in lines {
        let dep = match words.as_slice() {
            ["import", dep] => *dep,
            ["import", dep, "as", alias] if identifier(alias) => *dep,
            ["import", ..] => bail!("invalid import in {name}: {}", words.join(" ")),
            _ => break,
        };
        if !builtin(dep) {
            ensure!(
                !dep.starts_with("hydra.core.lib.") && dep.split('.').all(identifier),
                "unknown import {dep} in {name}"
            );
            dependencies.push(dep);
        }
    }
    Ok(dependencies)
}

enum Visit<Owner> {
    Import(String, Option<Owner>),
    Finish(String, PathBuf, String, bool),
}

pub fn select<Owner: Clone>(
    root: &Path,
    modules: &[String],
    locate: impl Fn(&str, Option<&Owner>) -> Result<(PathBuf, Owner, bool)>,
) -> Result<Vec<(PathBuf, String)>> {
    ensure!(!modules.is_empty(), "missing module");
    let mut done = BTreeSet::new();
    let mut active = BTreeSet::new();
    let mut sources = Vec::new();
    let mut tests = Vec::new();
    let mut pending: Vec<_> = modules
        .iter()
        .rev()
        .map(|m| Visit::Import(m.clone(), None))
        .collect();
    while let Some(visit) = pending.pop() {
        match visit {
            Visit::Import(name, caller) => {
                ensure!(identifier(&name), "unsupported module {name}");
                let (path, owner, test) = locate(&name, caller.as_ref())?;
                if done.contains(&name) {
                    continue;
                }
                ensure!(active.insert(name.clone()), "import cycle at {name}");
                let source = fs::read_to_string(&path)?;
                let deps: Vec<_> = imports(&name, &source)?
                    .into_iter()
                    .rev()
                    .map(|dep| Visit::Import(dep.to_owned(), Some(owner.clone())))
                    .collect();
                pending.push(Visit::Finish(name, path, source, test));
                pending.extend(deps);
            }
            Visit::Finish(name, path, source, test) => {
                let file = path.strip_prefix(root)?.to_owned();
                active.remove(&name);
                done.insert(name);
                if test {
                    tests.push((file, source));
                } else {
                    sources.push((file, source));
                }
            }
        }
    }
    sources.extend(tests);
    Ok(sources)
}

/// Standalone modules live next to each other in the supplied directory.
pub fn local(root: &Path, modules: &[String]) -> Result<Vec<String>> {
    let files = select(root, modules, |name, _: Option<&()>| {
        let file = root.join(format!("{name}.hydra"));
        ensure!(
            file.is_file(),
            "missing module {name} in {}",
            root.display()
        );
        Ok((file, (), false))
    })?;
    Ok(files.into_iter().map(|(_, text)| text).collect())
}
