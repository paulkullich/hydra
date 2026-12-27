use super::*;
use std::sync::Arc;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_edit_shares_unaffected_modules_and_keeps_both_pins() -> R<()> {
        let mut sources: Vec<_> = (0..70)
            .map(|i| format!("module part{i}\nterm f = 1:int64"))
            .collect();
        let before = Inspection::check(&sources, None)?;
        sources[34] = "module part34\nterm f = 2:int64".into();
        let after = Inspection::check(&sources, Some(&before))?;
        for name in &before.order {
            assert_eq!(
                Arc::ptr_eq(&before.modules[name], &after.modules[name]),
                name != "part34"
            );
        }
        for (pin, expected) in [(&before, "1"), (&after, "2")] {
            let b = pin.compile("part34.f", &[])?;
            let p = hydra_eval::Program::prepare(&b, &b.id()).unwrap();
            assert_eq!(
                p.run("part34.f", &[], 1000).unwrap(),
                V::Int64(expected.into())
            );
        }
        Ok(())
    }

    #[test]
    fn changed_exports_invalidate_followers_and_order_is_rechecked() -> R<()> {
        let mut sources: Vec<String> = [
            "module a term f = 1",
            "module b import a term f = a.f",
            "module c term f = 1",
            "module d term f = 1",
        ]
        .map(String::from)
        .into();
        let before = Inspection::check(&sources, None)?;
        sources[1] = "module b import a term other = a.f".into();
        let after = Inspection::check(&sources, Some(&before))?;
        for name in &before.order {
            assert_eq!(
                Arc::ptr_eq(&before.modules[name], &after.modules[name]),
                name == "a"
            );
        }
        sources.swap(0, 1);
        assert!(Inspection::check(&sources, Some(&after)).is_err());
        Ok(())
    }

    #[test]
    fn imported_types_and_transitive_callers_match_cold_compilation() -> R<()> {
        let mut sources: Vec<String> = [
            "module a import hydra.core.lib.math type X = record { n: int32 } term X = λn. record(X){n = add n 1}",
            "module b import a as A term g = λn. project(A.X){n} (A.X n)",
            "module c import b term f : int32 = b.g 1",
            "module d term f = true",
        ].map(String::from).into();
        let before = Inspection::check(&sources, None)?;
        sources[1] = sources[1].replace("A.X n", "A.X 2");
        let after = Inspection::check(&sources, Some(&before))?;
        for name in &before.order {
            assert_eq!(
                Arc::ptr_eq(&before.modules[name], &after.modules[name]),
                matches!(name.as_str(), "a" | "d")
            );
        }
        assert_eq!(after.report(), inspect(&sources)?);
        assert_eq!(after.compile("c.f", &[])?, compile(&sources, "c.f", &[])?);
        sources[0] =
            "module a type X = record { n: boolean } term X = λn. record(X){n = true}".into();
        assert!(Inspection::check(&sources, Some(&after)).is_err());
        Ok(())
    }
}

struct Declaration {
    name: String,
    kind: String,
    start: usize,
    end: usize,
    body: usize,
}

// A term and a type can have the same qualified spelling.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Symbol {
    pub name: String,
    pub is_type: bool,
}

#[derive(Default)]
pub(super) struct Inventory {
    pub modules: Vec<String>,
    declarations: Vec<Declaration>,
    owners: Vec<Symbol>,
    pub references: Map<Symbol, Set<Symbol>>,
}

impl Inventory {
    pub fn declaration(
        &mut self,
        source: &str,
        keyword: &str,
        name: String,
        tokens: &[&str],
    ) -> R<()> {
        // The lexer borrows every token directly from this source. Derive byte
        // offsets before removing quotes or qualifying any identifier.
        let offset = |token: &str| token.as_ptr() as usize - source.as_ptr() as usize;
        let body = tokens
            .iter()
            .position(|t| *t == "=")
            .and_then(|i| tokens.get(i + 1))
            .ok_or_else(|| format!("{name}: missing definition body"))?;
        let last = tokens.last().unwrap();
        self.declarations.push(Declaration {
            name,
            kind: keyword.into(),
            start: offset(keyword),
            end: offset(last) + last.len(),
            body: offset(body),
        });
        Ok(())
    }
    pub fn enter(&mut self, n: &str, is_type: bool) {
        self.owners.push(Symbol {
            name: n.into(),
            is_type,
        })
    }
    pub fn leave(&mut self) {
        self.owners.pop();
    }
    pub fn reference(&mut self, n: &str, is_type: bool) {
        if let Some(owner) = self.owners.last() {
            self.references
                .entry(owner.clone())
                .or_default()
                .insert(Symbol {
                    name: n.into(),
                    is_type,
                });
        }
    }
}

/// Check every declaration, preserving source order and per-module UTF-8 offsets.
pub fn inspect(sources: &[String]) -> Result<Json, String> {
    Ok(Inspection::check(sources, None)?.report())
}

/// A revision owns its checked modules independently of the editable source.
pub struct Inspection {
    source: String,
    order: Vec<String>,
    modules: Map<String, Arc<CheckedModule>>,
}

struct CheckedModule {
    digest: String,
    imports: Set<String>,
    signatures: Map<String, T>,
    schemas: Map<String, Schema>,
    terms: Map<String, Definition>,
    types: Map<String, String>,
    references: Map<Symbol, Set<Symbol>>,
    symbols: Vec<Arc<SymbolInfo>>,
}

pub struct SymbolInfo {
    pub name: String,
    pub kind: String,
    pub signature: String,
    pub references: Vec<String>,
    pub start: usize,
    pub body_start: usize,
    pub end: usize,
}

impl Inspection {
    pub fn check(sources: &[String], previous: Option<&Self>) -> R<Self> {
        Self::check_texts(
            &sources.iter().map(String::as_str).collect::<Vec<_>>(),
            previous,
        )
    }

    /// Borrow the texts of a revision without copying unchanged modules.
    pub fn check_texts(sources: &[&str], previous: Option<&Self>) -> R<Self> {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(32 * 1024 * 1024)
                .spawn_scoped(scope, || check_all(sources, previous))
                .map_err(|e| e.to_string())?
                .join()
                .map_err(|_| "frontend inspection failed".to_owned())?
        })
    }

    pub fn modules(&self) -> &[String] {
        &self.order
    }

    pub fn symbols(&self) -> impl Iterator<Item = &Arc<SymbolInfo>> {
        self.order.iter().flat_map(|n| &self.modules[n].symbols)
    }

    fn report(&self) -> Json {
        let symbols: Vec<_> = self
            .symbols()
            .map(|s| {
                json!({
                    "name":s.name,"kind":s.kind,"start":s.start,"end":s.end,
                    "bodyStart":s.body_start,"signature":s.signature,"references":s.references
                })
            })
            .collect();
        json!({"modules":self.order,"symbols":symbols})
    }

    pub fn definition(&self, name: &str) -> Option<&Definition> {
        self.modules.get(name.rsplit_once('.')?.0)?.terms.get(name)
    }

    pub fn tests(&self, module: &str) -> R<Vec<String>> {
        let m = self
            .modules
            .get(module)
            .ok_or_else(|| format!("missing module {module}"))?;
        let prefix = format!("{module}.test");
        Ok(m.terms
            .keys()
            .filter(|n| n.starts_with(&prefix))
            .cloned()
            .collect())
    }

    pub fn compile(&self, entry: &str, related: &[String]) -> R<Bundle> {
        let names: Vec<_> = std::iter::once(entry.to_owned())
            .chain(related.iter().cloned())
            .collect();
        for name in &names {
            self.definition(name)
                .ok_or_else(|| format!("missing term {name}"))?;
        }
        batch::suite(&self.source, &names, |module| {
            self.modules.get(module).map(|m| batch::Definitions {
                terms: &m.terms,
                types: &m.types,
                references: &m.references,
            })
        })
    }
}

impl CheckedModule {
    fn expose(&self, graph: &mut Graph, name: &str) -> R<()> {
        // Only exported names participate in lookup. Cached signatures and
        // schemas satisfy imports without borrowing tokens from the old pin.
        let mut exports = Module::default();
        for (key, sig) in &self.signatures {
            exports
                .terms
                .insert(key.rsplit_once('.').unwrap().1.into(), vec![]);
            graph.signatures.insert(key.clone(), sig.clone());
        }
        for (key, schema) in &self.schemas {
            exports
                .types
                .insert(key.rsplit_once('.').unwrap().1.into(), vec![]);
            graph.schemas.insert(key.clone(), schema.clone());
        }
        insert(&mut graph.modules, name.into(), exports)
    }
}

fn check_all(sources: &[&str], previous: Option<&Inspection>) -> R<Inspection> {
    let mut graph = Graph {
        inventory: Some(Inventory::default()),
        ..Graph::default()
    };
    let mut result = Inspection {
        source: digest(&serde_json::to_vec(sources).map_err(|e| e.to_string())?),
        order: Vec::with_capacity(sources.len()),
        modules: Map::new(),
    };
    let mut changed = Set::new();
    let mut same_context = previous.is_some();
    for (i, &source) in sources.iter().enumerate() {
        let hash = digest(source.as_bytes());
        let old = previous.and_then(|p| p.order.get(i).map(|n| (n, &p.modules[n])));
        if same_context
            && let Some((name, module)) = old
            && hash == module.digest
            && module.imports.is_disjoint(&changed)
        {
            module.expose(&mut graph, name)?;
            result.order.push(name.clone());
            result.modules.insert(name.clone(), module.clone());
            continue;
        }
        graph.index(source)?;
        let name = graph.inventory.as_mut().unwrap().modules.pop().unwrap();
        let symbols = check_declarations(&mut graph)?;
        let local = &graph.modules[&name];
        let module = CheckedModule {
            digest: hash,
            imports: local.imports.clone(),
            signatures: graph
                .terms
                .keys()
                .map(|k| (k.clone(), graph.signatures[k].clone()))
                .collect(),
            schemas: graph
                .types
                .keys()
                .map(|k| (k.clone(), graph.schemas[k].clone()))
                .collect(),
            terms: std::mem::take(&mut graph.terms),
            types: std::mem::take(&mut graph.types),
            references: std::mem::take(&mut graph.inventory.as_mut().unwrap().references),
            symbols,
        };
        same_context &= old.is_some_and(|(n, m)| {
            *n == name
                && m.terms.keys().eq(module.terms.keys())
                && m.types.keys().eq(module.types.keys())
        });
        changed.insert(name.clone());
        result.order.push(name.clone());
        result.modules.insert(name, Arc::new(module));
    }
    Ok(result)
}

fn check_declarations(graph: &mut Graph) -> R<Vec<Arc<SymbolInfo>>> {
    let declarations = std::mem::take(&mut graph.inventory.as_mut().unwrap().declarations);
    let mut symbols = Vec::with_capacity(declarations.len());
    for d in declarations {
        let name = d.name;
        let signature = if d.kind == "term" {
            graph
                .term(&name)
                .map_err(|e| format!("{name}: {e}"))?
                .show()
        } else {
            graph.schema(&name).map_err(|e| format!("{name}: {e}"))?;
            graph.types[&name].trim_start_matches("= ").to_owned()
        };
        let refs = graph
            .inventory
            .as_ref()
            .unwrap()
            .references
            .get(&Symbol {
                name: name.clone(),
                is_type: d.kind == "type",
            })
            .into_iter()
            .flatten()
            .map(|symbol| &symbol.name)
            .collect::<Set<_>>();
        symbols.push(Arc::new(SymbolInfo {
            name,
            kind: d.kind,
            start: d.start,
            end: d.end,
            body_start: d.body,
            signature,
            references: refs.into_iter().cloned().collect(),
        }));
    }
    Ok(symbols)
}
