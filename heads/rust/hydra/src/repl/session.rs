use super::value::show;
use crate::{
    V,
    kernel::{Session, Snapshot},
    sources,
};
use anyhow::{Context, Result, bail, ensure};
use std::{path::Path, rc::Rc, time::Instant};

const LOCAL: &str = "replLocal";
const RESULT: &str = "replLocal.replResult";
const PRELUDE: &str = "module replLocal\nimport hydra.core.lib.math\nimport hydra.core.lib.logic\nimport hydra.core.lib.equality\n";

#[derive(Clone, Default)]
struct Scope {
    imports: Vec<(String, String)>,
    declarations: String,
}

impl Scope {
    fn include(&mut self, input: &str) -> Result<()> {
        let words = input.split_whitespace().collect::<Vec<_>>();
        let (module, alias) = match words.as_slice() {
            [name] => (*name, *name),
            [name, "as", alias] => (*name, *alias),
            _ => bail!("expected MODULE or MODULE as ALIAS"),
        };
        ensure!(
            module != LOCAL && alias != LOCAL,
            "reserved module name {LOCAL}"
        );
        if self.imports.iter().any(|(m, a)| m == module && a == alias) {
            return Ok(());
        }
        ensure!(
            !self.imports.iter().any(|(_, a)| a == alias),
            "alias {alias} already in use"
        );
        self.imports.push((module.into(), alias.into()));
        Ok(())
    }

    fn header(&self) -> String {
        let mut text = PRELUDE.to_owned();
        for (name, alias) in &self.imports {
            text.push_str(&format!("import {name}"));
            if name != alias {
                text.push_str(&format!(" as {alias}"));
            }
            text.push('\n');
        }
        text
    }

    fn check(&self, resolve: &Loader, reload: bool) -> Result<Rc<Snapshot>> {
        let mut header = self.header();
        let roots = sources::imports(LOCAL, &header)?
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut texts = resolve(&roots, reload)?;
        header.push_str(&self.declarations);
        texts.push(header);
        Snapshot::check(texts)
    }

    fn module<'a>(&'a self, alias: &'a str) -> &'a str {
        self.imports
            .iter()
            .find(|(_, a)| a == alias)
            .map_or(alias, |(m, _)| m)
    }
}

type Loader = Rc<dyn Fn(&[String], bool) -> Result<Vec<String>>>;

pub struct Console {
    resolve: Loader,
    scope: Scope,
    snapshot: Rc<Snapshot>,
    kernel: Session,
    last: Option<(String, Rc<Snapshot>)>,
}

impl Console {
    pub fn new(modules: &[String], resolve: super::Resolver) -> Result<Self> {
        Self::with_loader(modules, move |roots, _| {
            if roots.is_empty() {
                Ok(vec![])
            } else {
                resolve(Path::new("."), roots)
            }
        })
    }
    /// Keep a source provider alive for a session. Only :reload requests
    /// a fresh source generation, imports use the existing generation.
    pub fn with_loader(
        modules: &[String],
        load: impl Fn(&[String], bool) -> Result<Vec<String>> + 'static,
    ) -> Result<Self> {
        Self::open(modules, Rc::new(load))
    }
    fn open(modules: &[String], resolve: Loader) -> Result<Self> {
        let mut scope = Scope::default();
        for name in modules {
            scope.include(name)?;
        }
        Ok(Self {
            snapshot: scope.check(&resolve, false)?,
            resolve,
            scope,
            kernel: Session::default(),
            last: None,
        })
    }

    pub fn completions(&self) -> Vec<String> {
        let mut names = Vec::new();
        for s in self.snapshot.checked.symbols() {
            let Some((module, name)) = s.name.rsplit_once('.') else {
                continue;
            };
            if module == LOCAL {
                names.push(name.to_owned());
            }
            for (m, alias) in &self.scope.imports {
                if module == m {
                    names.push(format!("{alias}.{name}"));
                }
            }
        }
        names
    }

    fn replace(&mut self, scope: Scope, reload: bool) -> Result<()> {
        let checked = scope.check(&self.resolve, reload)?;
        self.snapshot = checked;
        self.scope = scope;
        self.last = None;
        self.kernel = Session::default();
        Ok(())
    }

    fn declare(&mut self, text: &str, rebind: bool) -> Result<String> {
        let header = self.scope.header();
        let mut source = header.clone() + &self.scope.declarations;
        if rebind {
            let tokens = hydra_frontend::lex(text).map_err(anyhow::Error::msg)?;
            let local = tokens.get(1).context("expected :let NAME = EXPR")?;
            ensure!(
                !tokens[2..].iter().any(|s| matches!(*s, "term" | "type")),
                "use term declarations for a block"
            );
            let name = format!("{LOCAL}.{local}");
            if let Some(old) = self
                .snapshot
                .checked
                .symbols()
                .find(|s| s.kind == "term" && s.name == name)
            {
                source.replace_range(old.start..old.end, "");
            }
        }
        let start = source.len();
        source.push_str(text);
        source.push('\n');
        let candidate = self.snapshot.local_source(source.clone())?;
        let mut signatures = vec![];
        for symbol in candidate
            .checked
            .symbols()
            .filter(|s| s.name.starts_with("replLocal.") && s.start >= start)
        {
            ensure!(symbol.name != RESULT, "reserved name replResult");
            signatures.push(format!(
                "{} : {}",
                symbol.name.trim_start_matches("replLocal."),
                symbol.signature
            ));
        }
        ensure!(!signatures.is_empty(), "expected a declaration");
        self.scope.declarations = source.split_off(header.len());
        self.snapshot = candidate;
        self.last = None;
        self.kernel = Session::default();
        Ok(signatures.join("\n"))
    }

    fn expression(&mut self, expr: &str, type_only: bool) -> Result<String> {
        ensure!(!expr.is_empty(), "expected a Hydra expression");
        if self.last.as_ref().is_some_and(|(old, _)| old == expr) {
            return self.result(type_only);
        }
        let candidate = self.snapshot.local_source(format!(
            "{}{}term replResult = {expr}\n",
            self.scope.header(),
            self.scope.declarations
        ))?;
        ensure!(
            candidate.checked.symbols().count() == self.snapshot.checked.symbols().count() + 1,
            "enter a single expression, or paste declarations in a separate block"
        );
        self.last = Some((expr.into(), candidate));
        self.result(type_only)
    }

    fn result(&mut self, type_only: bool) -> Result<String> {
        let (_, state) = self.last.as_ref().context("missing expression")?;
        let signature = &state
            .checked
            .definition(RESULT)
            .context("missing result type")?
            .signature;
        if type_only {
            return Ok(signature.clone());
        }
        if signature.contains('→') {
            return Ok(format!("<function> : {signature}"));
        }
        Ok(show(&self.kernel.evaluate_entry(state, RESULT, &[])?))
    }

    fn browse(&self, input: &str) -> Result<String> {
        let module = if input.is_empty() {
            LOCAL
        } else {
            self.scope.module(input)
        };
        ensure!(
            self.snapshot.checked.modules().iter().any(|m| m == module),
            "module {module} is not loaded"
        );
        let prefix = format!("{module}.");
        let rows = self
            .snapshot
            .checked
            .symbols()
            .filter(|s| s.name.starts_with(&prefix))
            .map(|s| format!("{} : {}", s.name, s.signature))
            .collect::<Vec<_>>();
        Ok(if rows.is_empty() {
            "No declarations".into()
        } else {
            rows.join("\n")
        })
    }

    fn tests(&mut self, input: &str) -> Result<String> {
        let module = if input.is_empty() {
            LOCAL
        } else {
            self.scope.module(input)
        };
        let names = self
            .snapshot
            .checked
            .tests(module)
            .map_err(anyhow::Error::msg)?;
        ensure!(!names.is_empty(), "no test terms in {module}");
        let mut failed = vec![];
        for name in &names {
            let V::Pair(actual, expected) =
                self.kernel.evaluate_entry(&self.snapshot, name, &[])?
            else {
                bail!("{name} must return an (actual, expected) pair");
            };
            if actual != expected {
                failed.push(format!(
                    "{name} expected {}, got {}",
                    show(&expected),
                    show(&actual)
                ));
            }
        }
        ensure!(
            failed.is_empty(),
            "{} failed\n{}",
            failed.len(),
            failed.join("\n")
        );
        Ok(format!("{} passed", names.len()))
    }

    pub fn submit(&mut self, input: &str) -> Result<String> {
        let mut line = input.trim_start();
        while line.starts_with('#') {
            line = line
                .split_once('\n')
                .map_or("", |(_, next)| next.trim_start());
        }
        let (op, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let arg = rest.trim();
        if matches!(op, ":reload" | ":reset" | ":imports") {
            ensure!(arg.is_empty(), "{op} takes no arguments");
        }
        match op {
            ":help" | ":h" => Ok(super::HELP.into()),
            ":imports" => Ok(self
                .scope
                .header()
                .lines()
                .skip(1)
                .collect::<Vec<_>>()
                .join("\n")),
            "import" | ":load" | ":import" => {
                let mut scope = self.scope.clone();
                scope.include(arg)?;
                self.replace(scope, false)?;
                Ok(format!("Loaded {arg}"))
            }
            ":reload" => {
                self.replace(self.scope.clone(), true)?;
                Ok("Reloaded".into())
            }
            ":reset" => {
                *self = Self::open(&[], self.resolve.clone())?;
                Ok("Session cleared".into())
            }
            ":browse" => self.browse(arg),
            ":test" => self.tests(arg),
            ":let" => self.declare(&format!("term {arg}"), true),
            "term" | "type" => self.declare(line, false),
            ":type" | ":t" => self.expression(arg, true),
            ":eval" => self.expression(arg, false),
            ":time" => {
                let start = Instant::now();
                let answer = self.expression(arg, false)?;
                Ok(format!(
                    "{answer}\nElapsed {:.3} ms",
                    start.elapsed().as_secs_f64() * 1000.0
                ))
            }
            _ if op.starts_with(':') => bail!("unknown command {op}, try :help"),
            _ => self.expression(line, false),
        }
    }
}
