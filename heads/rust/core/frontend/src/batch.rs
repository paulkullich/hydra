//! One immutable source snapshot. Reuse inference, then emit only the
//! reachable definitions of each suite or callback so limits stay per program.
use super::*;
use inspect::{Inventory, Symbol};

pub fn compile_tests(
    sources: &[String],
    modules: &[String],
    visit: impl FnMut(Vec<String>, Bundle) -> Result<(), String> + Send,
) -> Result<(), String> {
    if modules.is_empty() || modules.iter().collect::<Set<_>>().len() != modules.len() {
        return Err("empty selection or duplicate suite".into());
    }
    compile_groups(
        sources,
        modules,
        |g, module| {
            let names: Vec<_> = g
                .modules
                .get(module)
                .ok_or_else(|| format!("missing module {module}"))?
                .terms
                .keys()
                .filter(|name| name.starts_with("test"))
                .map(|name| format!("{module}.{name}"))
                .collect();
            if names.is_empty() {
                return Err(format!("no checks in {module}"));
            }
            Ok(names)
        },
        visit,
    )
}

/// Share inference across callbacks, with one independent bundle per entry.
pub fn compile_entries(
    sources: &[String],
    entries: &[String],
    mut visit: impl FnMut(&str, Bundle) -> R<()> + Send,
) -> R<()> {
    if entries.is_empty() {
        return Ok(());
    }
    compile_groups(
        sources,
        entries,
        |_, name| Ok(vec![name.to_owned()]),
        |names, bundle| visit(&names[0], bundle),
    )
}

fn compile_groups(
    sources: &[String],
    groups: &[String],
    select: impl Fn(&Graph<'_>, &str) -> R<Vec<String>> + Send,
    mut visit: impl FnMut(Vec<String>, Bundle) -> R<()> + Send,
) -> R<()> {
    with_compiler(sources, move |mut compiler| {
        for group in groups {
            let names = select(&compiler.graph, group)?;
            let bundle = compiler.bundle(&names)?;
            visit(names, bundle)?;
        }
        Ok(())
    })
}

/// A single pinned build. The host can evaluate main to discover more roots
/// without re-indexing sources or exposing the graph across revisions.
pub struct Compiler<'a> {
    graph: Graph<'a>,
    source: String,
}

impl Compiler<'_> {
    pub fn entry(&mut self, name: &str) -> R<Bundle> {
        self.bundle(&[name.to_owned()])
    }

    fn bundle(&mut self, names: &[String]) -> R<Bundle> {
        let g = &mut self.graph;
        for name in names {
            g.term(name).map_err(|e| format!("{name}: {e}"))?;
        }
        suite(&self.source, names, |_| {
            Some(Definitions {
                terms: &g.terms,
                types: &g.types,
                references: &g.inventory.as_ref().unwrap().references,
            })
        })
    }

    /// Reuse the module index but start schema discovery at the requested
    /// records only. Internal callback types may include unrelated unions.
    pub fn schemas(self, names: &[String]) -> R<Json> {
        schema_descriptors(
            Graph {
                modules: self.graph.modules,
                ..Graph::default()
            },
            names,
        )
    }
}

pub fn with_compiler<T: Send>(
    sources: &[String],
    build: impl FnOnce(Compiler<'_>) -> R<T> + Send,
) -> R<T> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn_scoped(scope, move || {
                let mut g = Graph {
                    inventory: Some(Inventory::default()),
                    ..Graph::default()
                };
                for text in sources {
                    g.index(text)?;
                }
                let source = digest(&serde_json::to_vec(sources).map_err(|e| e.to_string())?);
                build(Compiler { graph: g, source })
            })
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|_| "batch compilation failed".to_string())?
    })
}

pub(super) struct Definitions<'a> {
    pub terms: &'a Map<String, Definition>,
    pub types: &'a Map<String, String>,
    pub references: &'a Map<Symbol, Set<Symbol>>,
}

pub(super) fn suite<'a>(
    source: &str,
    names: &[String],
    lookup: impl Fn(&str) -> Option<Definitions<'a>>,
) -> R<Bundle> {
    let mut bundle = Bundle {
        kernel: "0.18.2".into(),
        primitives: pin("hydra.core.lib.math")?.into(),
        source: source.into(),
        imports: Map::new(),
        types: Map::new(),
        terms: Map::new(),
    };
    let mut pending: Vec<_> = names
        .iter()
        .map(|name| Symbol {
            name: name.clone(),
            is_type: false,
        })
        .collect();
    let mut seen = Set::new();
    while let Some(key) = pending.pop() {
        if !seen.insert(key.clone()) {
            continue;
        }
        let (module, _) = key.name.rsplit_once('.').ok_or("unqualified dependency")?;
        if module.starts_with("hydra.core.lib.") && !key.is_type {
            bundle.imports.insert(module.into(), pin(module)?.into());
            continue;
        }
        let g = lookup(module).ok_or_else(|| format!("missing module {module}"))?;
        if let Some(deps) = g.references.get(&key) {
            pending.extend(deps.iter().cloned());
        }
        let name = key.name;
        if key.is_type {
            let text = g
                .types
                .get(&name)
                .ok_or_else(|| format!("missing type {name}"))?;
            bundle.types.insert(name, text.clone());
        } else if let Some(term) = g.terms.get(&name) {
            bundle.terms.insert(name, term.clone());
        } else {
            return Err(format!("missing term {name}"));
        }
    }
    bundle
        .verify(&bundle.id())
        .map_err(|e| format!("invalid bundle {e:?}"))?;
    Ok(bundle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_checks_main_callbacks_and_only_requested_schemas() -> R<()> {
        let sources = vec![
            "module a import hydra.core.lib.math type A = record { x: int64 } type Tag = union { on: unit, off: unit } term inc = λn. add n 1 term main = (inc 1, inject(Tag){on = unit})".into(),
            "module b import a as A term callback = A.inc 2 term invalid : boolean = 1".into(),
        ];
        let requested = ["a.A".to_string()];
        with_compiler(&sources, |mut compiler| {
            for name in ["a.main", "b.callback", "a.main"] {
                assert_eq!(compiler.entry(name)?, compile(&sources, name, &[])?);
            }
            assert_eq!(
                compiler.schemas(&requested)?,
                schemas(&sources, &requested)?
            );
            Ok(())
        })?;
        assert!(
            with_compiler(&sources, |mut c| {
                c.entry("a.main")?;
                c.entry("b.invalid")
            })
            .is_err()
        );
        assert!(with_compiler(&sources, |c| c.schemas(&["b.Unknown".into()])).is_err());
        Ok(())
    }

    #[test]
    fn callbacks_are_identical_to_separate_builds() -> R<()> {
        let mut sources = vec![
            "module a import hydra.core.lib.math type A = record { x: int32 } term A = λn. record(A){x = add n 1} term get = λn. project(A){x} (A n) term unused : int32 = false".into(),
            "module b import a as F term first = F.get 1 term plain = 4 term next = F.A 3".into(),
        ];
        let mut names = ["b.first".into(), "b.plain".into(), "b.next".into()];
        for _ in 0..2 {
            let mut seen = Vec::new();
            compile_entries(&sources, &names, |name, bundle| {
                assert_eq!(bundle, compile(&sources, name, &[])?);
                seen.push(name.to_owned());
                Ok(())
            })?;
            assert_eq!(seen, names);
            names.reverse();
            sources[0] = sources[0].replace("add n 1", "add n 2");
        }
        for bad in ["a.unused", "b.missing", "c.unknown"] {
            assert!(
                compile_entries(&sources, &["b.first".into(), bad.into()], |_, _| Ok(())).is_err()
            );
        }
        Ok(())
    }

    #[test]
    fn discover_only_declarations() {
        assert!(
            !declares_tests("module a # term testComment\nterm label = \"term testText\"").unwrap()
        );
        assert!(declares_tests("module a term\ntestOne = (1, 1)").unwrap());
        assert!(declares_tests("module a term x = \"unfinished").is_err());
    }

    #[test]
    fn identical_to_compiling_separately_in_either_order() {
        let mut sources = vec![
            "module shared import hydra.core.lib.math type X = record { x: int32 } term X : int32 → X = λn. record(X){x = add n 1} term get = λn. project(X){x} (X n)".into(),
            "module first import shared as S term testOne = (S.get 1, 2) term testTwo = (S.get 2, 3)".into(),
            "module second import shared as S term testX = (S.X 2, S.X 2)".into(),
            "module third term testPure = (1, 1)".into(),
        ];
        let mut modules = ["first".into(), "second".into(), "third".into()];
        for pass in 0..2 {
            let mut count = 0;
            compile_tests(&sources, &modules, |names, bundle| {
                assert_eq!(names, super::super::tests(&sources, &modules[count])?);
                assert_eq!(bundle, compile(&sources, &names[0], &names[1..])?);
                count += 1;
                Ok(())
            })
            .unwrap();
            assert_eq!(count, 3);
            modules.reverse();
            if pass == 0 {
                sources[0] = sources[0].replace("add n 1", "add n 2");
            }
        }
    }

    #[test]
    fn invalid_selections_and_bad_shared_body_fail() {
        let src = [
            "module a term testBad : int32 = true".into(),
            "module b term x = 1".into(),
        ];
        for modules in [
            vec![],
            vec!["a".into()],
            vec!["b".into()],
            vec!["unknown".into()],
            vec!["a".into(), "a".into()],
        ] {
            assert!(
                compile_tests(&src, &modules, |_, _| panic!("invalid suite admitted")).is_err()
            );
        }
    }
}
