use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_share_unchanged_text_and_keep_checked_revisions() -> Result<()> {
        let mut sources = vec![
            "module base\nterm label = \"initial\"\n".to_owned(),
            "module view\nimport base\nterm render = base.label\n".to_owned(),
        ];
        for i in 0..64 {
            sources.push(format!(
                "module sample{i}\n# {}\nterm n = 1\n",
                "x".repeat(4096)
            ));
        }
        let mut pins = vec![Snapshot::check(sources)?];
        for i in 0..16 {
            let edits = json!([{"name":"base.label","body":{"string":format!("label{i}")}}]);
            let (next, names) = pins.last().unwrap().edit(&edits)?;
            assert_eq!(next.affected(&names), ["base", "view"]);
            pins.push(next);
        }
        let mut buffers = BTreeMap::new();
        for pin in &pins {
            for source in &pin.sources {
                buffers.insert(source.as_ptr(), source.len());
            }
        }
        eprintln!(
            "{} revisions retain {} source buffers, {} bytes",
            pins.len(),
            buffers.len(),
            buffers.values().sum::<usize>()
        );
        assert_eq!(buffers.len(), pins[0].sources.len() + pins.len() - 1);
        assert_eq!(
            pins[0].export("base")?,
            "module base\nterm label = \"initial\"\n"
        );
        for (i, pin) in pins.iter().skip(1).enumerate() {
            assert_eq!(
                pin.export("base")?,
                format!("module base\nterm label = \"label{i}\"\n")
            );
            let bundle = pin.compile("view.render", &[])?;
            assert_eq!(
                crate::evaluate(&bundle, "view.render", &[])?,
                V::Text(format!("label{i}"))
            );
        }
        Ok(())
    }
}

pub(super) struct Imports {
    direct: BTreeMap<String, Vec<String>>,
    callers: BTreeMap<String, BTreeSet<String>>,
}

impl Imports {
    fn new(modules: &[String], sources: &[&str]) -> Result<Self> {
        let mut direct = BTreeMap::new();
        let mut callers: BTreeMap<_, BTreeSet<_>> = modules
            .iter()
            .cloned()
            .map(|m| (m, BTreeSet::new()))
            .collect();
        for (module, source) in modules.iter().zip(sources) {
            let refs = crate::sources::imports(module, source)?
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>();
            for dep in &refs {
                callers
                    .get_mut(dep)
                    .with_context(|| format!("unknown import {dep} in {module}"))?
                    .insert(module.clone());
            }
            direct.insert(module.clone(), refs);
        }
        Ok(Self { direct, callers })
    }
}

impl Snapshot {
    pub(crate) fn check(sources: Vec<String>) -> Result<Rc<Self>> {
        Self::recheck(sources.into_iter().map(Rc::new).collect(), None)
    }

    // The REPL owns the last module. Its header is fixed until a full reload.
    pub(crate) fn local_source(&self, source: String) -> Result<Rc<Self>> {
        let mut sources = self.sources.clone();
        let last = sources.last_mut().context("missing interactive module")?;
        *last = Rc::new(source);
        Self::recheck(sources, Some(self))
    }

    pub(super) fn recheck(sources: Vec<Rc<String>>, previous: Option<&Self>) -> Result<Rc<Self>> {
        ensure!(!sources.is_empty(), "empty source snapshot");
        let texts = sources.iter().map(|s| s.as_str()).collect::<Vec<_>>();
        let checked = hydra_frontend::Inspection::check_texts(&texts, previous.map(|p| &p.checked))
            .map_err(anyhow::Error::msg)?;
        ensure!(
            sources.len() == checked.modules().len(),
            "module count mismatch"
        );
        // Structured edits can only change a term body or append a term.
        // Full source imports always build a fresh dependency index.
        let imports = match previous {
            Some(old) => {
                ensure!(
                    checked.modules() == old.checked.modules(),
                    "edit changed module order"
                );
                old.imports.clone()
            }
            None => Rc::new(Imports::new(checked.modules(), &texts)?),
        };
        let symbols = checked
            .symbols()
            .map(|s| (s.name.clone(), s.clone()))
            .collect();
        Ok(Rc::new(Self {
            checked,
            sources,
            symbols,
            imports,
        }))
    }

    pub(super) fn index(&self, module: &str) -> Result<usize> {
        self.checked
            .modules()
            .iter()
            .position(|n| n == module)
            .with_context(|| format!("unknown module {module}"))
    }

    pub(super) fn export(&self, module: &str) -> Result<&str> {
        Ok(&self.sources[self.index(module)?])
    }

    pub(super) fn list(&self) -> Vec<Json> {
        self.symbols
            .values()
            .map(|s| json!({"name":s.name,"kind":s.kind}))
            .collect()
    }

    pub(super) fn compile(&self, name: &str, related: &[String]) -> Result<hydra_wire::Bundle> {
        self.checked
            .compile(name, related)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("checking {name}"))
    }

    pub(super) fn body(&self, name: &str) -> Result<Json> {
        let term = self
            .checked
            .definition(name)
            .context("missing checked term")?;
        Ok(edit::show(&term.body))
    }

    pub(super) fn affected(&self, names: &[String]) -> Vec<String> {
        let mut affected: BTreeSet<_> = names
            .iter()
            .filter_map(|n| n.rsplit_once('.').map(|p| p.0))
            .collect();
        let mut pending: Vec<_> = affected.iter().copied().collect();
        while let Some(module) = pending.pop() {
            for caller in &self.imports.callers[module] {
                if affected.insert(caller) {
                    pending.push(caller)
                }
            }
        }
        self.checked
            .modules()
            .iter()
            .filter(|n| affected.contains(n.as_str()))
            .cloned()
            .collect()
    }

    pub(super) fn read(&self, op: &str, msg: &Json) -> Result<Json> {
        if op == "moduleContext" {
            let module = field(msg, "module")?;
            let refs = self.imports.direct.get(module).context("unknown module")?;
            let callers = &self.imports.callers[module];
            return Ok(json!({"references":refs,"callers":callers}));
        }
        let name = field(msg, "name")?;
        let s = self
            .symbols
            .get(name)
            .with_context(|| format!("unknown definition {name}"))?;
        match op {
            "source" => {
                let (module, _) = name.rsplit_once('.').context("unqualified definition")?;
                Ok(json!(
                    self.export(module)?
                        .get(s.start..s.end)
                        .context("bad definition span")?
                ))
            }
            "context" => {
                let limit = msg["limit"].as_u64().unwrap_or(20) as usize;
                let callers = self
                    .symbols
                    .values()
                    .filter(|d| d.references.iter().any(|n| n == name))
                    .map(|d| &d.name)
                    .collect::<Vec<_>>();
                Ok(
                    json!({"signature":s.signature,"references":&s.references[..s.references.len().min(limit)],
                    "referenceCount":s.references.len(),"callers":&callers[..callers.len().min(limit)],"callerCount":callers.len()}),
                )
            }
            "read" if s.kind == "type" => Ok(json!({"type":s.signature})),
            "read" => Ok(
                json!({"body":self.body(name)?,"signature":s.signature,"references":s.references}),
            ),
            "compile" => {
                let related: Vec<String> =
                    serde_json::from_value(msg.get("related").cloned().unwrap_or(json!([])))?;
                let bundle = self.compile(name, &related)?;
                Ok(json!({"id":bundle.id(),"bundle":bundle}))
            }
            _ => bail!("unknown compiler operation {op}"),
        }
    }
}
