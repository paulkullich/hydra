#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boolean_field_schema() {
        let schema = schemas(
            &["module exampleRows\ntype Row = record { flag: boolean }".into()],
            &["exampleRows.Row".into()],
        )
        .unwrap();
        assert_eq!(
            schema["exampleRows.Row"]["fields"][1]["fields"][0][0]["fields"][1],
            json!({"node":"TypeLiteral","fields":[{"node":"LiteralTypeBoolean","fields":[]}]})
        );
    }

    #[test]
    fn standalone() {
        let b = compile(
            &[r#"module standaloneTests
import hydra.core.lib.lists as L
import hydra.core.lib.math

term main : int64 = L.foldl add 0:int64 [1:int64, 2:int64, 3:int64]

# ---- Tests ----

term testPure = (main, 6:int64)"#
                .into()],
            "standaloneTests.main",
            &["standaloneTests.testPure".into()],
        )
        .unwrap();
        let p = hydra_eval::Program::prepare(&b, &b.id()).unwrap();
        assert_eq!(
            p.run("standaloneTests.main", &[], 1000).unwrap(),
            hydra_wire::Value::Int64("6".into())
        );
        assert!(p.check_pair("standaloneTests.testPure", None).unwrap());
    }
    #[test]
    fn reject() {
        for tail in [
            "= [1, true]",
            "= missing",
            "= λx. x x",
            "= (true",
            "= 1:int64 false",
            ": string = true",
            "= unknown.foo",
            "= 2147483648:int32",
            "= add true false",
            "= let x := false in x 3",
            "= 1 term main = 2",
        ] {
            assert!(
                compile(
                    &[format!(
                        "module m import hydra.core.lib.math term main {tail}"
                    )],
                    "m.main",
                    &[]
                )
                .is_err(),
                "{tail}"
            );
        }
    }
}

use hydra_wire::{Bundle, Definition, Expr as E, Value as V, digest};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
mod batch;
mod infer;
pub use batch::{Compiler, compile_entries, compile_tests, with_compiler};
/// Discover declarations with the same lexer that ignores comments and
/// consumes string literals. Full validation still happens in the compiler.
pub fn declares_tests(source: &str) -> Result<bool, String> {
    Ok(lex(source)?
        .windows(2)
        .any(|pair| pair[0] == "term" && pair[1].starts_with("test")))
}
mod inspect;
pub use inspect::{Inspection, SymbolInfo, inspect};
mod parser;
mod primitives;
pub mod reflection;
mod validate;
use infer::Infer;
use parser::Parser;
pub use parser::lex;
use primitives::{pin, scheme};
pub use validate::{Case, check_signatures, validate, variants};
type R<A> = Result<A, String>;
fn insert<A>(m: &mut Map<String, A>, k: String, v: A) -> R<()> {
    if m.insert(k.clone(), v).is_some() {
        Err(format!("duplicate {k}"))
    } else {
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct T(String, Vec<T>);
fn base(s: &str) -> T {
    T(s.into(), vec![])
}
fn one(s: &str, a: T) -> T {
    T(s.into(), vec![a])
}
fn two(s: &str, a: T, b: T) -> T {
    T(s.into(), vec![a, b])
}
impl T {
    fn subst(&self, m: &Map<String, T>) -> T {
        if let Some(t) = m.get(&self.0) {
            return t.clone();
        }
        T(self.0.clone(), self.1.iter().map(|a| a.subst(m)).collect())
    }
    fn show(&self) -> String {
        let args = self.1.iter().map(T::show).collect::<Vec<_>>();
        match self.0.as_str() {
            "→" => format!(
                "{} → {}",
                if self.1[0].0 == "→" {
                    format!("({})", args[0])
                } else {
                    args[0].clone()
                },
                args[1]
            ),
            "pair" => format!("({}, {})", args[0], args[1]),
            _ if args.is_empty() => self.0.clone(),
            _ => format!("{}<{}>", self.0, args.join(", ")),
        }
    }
}
#[derive(Default)]
struct Module<'a> {
    syntax_two: bool,
    aliases: Map<String, String>,
    open: Set<String>,
    imports: Set<String>,
    terms: Map<String, Vec<&'a str>>,
    types: Map<String, Vec<&'a str>>,
}
#[derive(Clone)]
struct Schema {
    params: Vec<String>,
    kind: String,
    order: Vec<String>,
    fields: Map<String, T>,
}
#[derive(Default)]
struct Graph<'a> {
    // Reflection can hand exhaustiveness to the kernel's validation pass.
    // Execution and ordinary compilation always enforce it here.
    defer_coverage: bool,
    inventory: Option<inspect::Inventory>,
    cases: Option<Vec<Case>>,
    modules: Map<String, Module<'a>>,
    schemas: Map<String, Schema>,
    signatures: Map<String, T>,
    pending: Vec<(String, E, T)>,
    active: Set<String>,
    terms: Map<String, Definition>,
    types: Map<String, String>,
    libs: Map<String, String>,
}
impl<'a> Graph<'a> {
    fn index(&mut self, source: &'a str) -> R<()> {
        let ts = lex(source)?;
        let mut p = Parser(&ts);
        p.need("module")?;
        let name = p.path()?;
        if let Some(report) = &mut self.inventory {
            report.modules.push(name.clone());
        }
        if name.starts_with("hydra.core.lib.") {
            return Err("reserved module".into());
        }
        let mut m = Module {
            syntax_two: source.trim_start().starts_with("# hydra-syntax: 2\n"),
            ..Default::default()
        };
        while p.eat("import") {
            let dep = p.path()?;
            if pin(&dep).is_err()
                && !matches!(dep.as_str(), "hydra.core.model" | "hydra.core.packaging")
                && !self.modules.contains_key(&dep)
            {
                return Err(format!("{name}: missing dependency {dep}"));
            }
            m.imports.insert(dep.clone());
            if p.eat("as") {
                insert(&mut m.aliases, p.id()?, dep)?
            } else {
                m.open.insert(dep);
            }
        }
        while !p.0.is_empty() {
            let keyword = p.peek();
            let definitions = if p.eat("term") {
                &mut m.terms
            } else {
                p.need("type")?;
                &mut m.types
            };
            let n = p.id()?;
            // Syntax 2 allows fields called type and term, including Field/term.
            let mut depth = 0;
            let len =
                p.0.iter()
                    .enumerate()
                    .position(|(i, s)| {
                        match *s {
                            "(" | "{" | "[" => depth += 1,
                            ")" | "}" | "]" => depth -= 1,
                            "type" | "term" if depth == 0 && (i == 0 || p.0[i - 1] != "/") => {
                                return true;
                            }
                            _ => {}
                        }
                        false
                    })
                    .unwrap_or(p.0.len());
            if let Some(report) = &mut self.inventory {
                report.declaration(source, keyword, format!("{name}.{n}"), &p.0[..len])?;
            }
            insert(definitions, n, p.0[..len].to_vec()).map_err(|e| format!("{name}: {e}"))?;
            p.0 = &p.0[len..];
        }
        insert(&mut self.modules, name, m)
    }
    fn resolve(&mut self, module: &str, n: &str, is_type: bool) -> R<String> {
        let target = self.lookup(module, n, is_type)?;
        if let Some(report) = &mut self.inventory {
            report.reference(&target, is_type);
        }
        Ok(target)
    }
    fn lookup(&self, module: &str, n: &str, is_type: bool) -> R<String> {
        let m = &self.modules[module];
        let has = |d: &str, k: &str| {
            self.modules.get(d).map_or_else(
                || !is_type && scheme(&format!("{d}.{k}")).is_some(),
                |m| {
                    if is_type {
                        m.types.contains_key(k)
                    } else {
                        m.terms.contains_key(k)
                    }
                },
            )
        };
        if let Some((d, k)) = n.rsplit_once('.') {
            let d = m.aliases.get(d).map_or(d, String::as_str);
            if (module == d || m.imports.contains(d)) && has(d, k) {
                return Ok(format!("{d}.{k}"));
            }
        } else {
            if has(module, n) {
                return Ok(format!("{module}.{n}"));
            }
            let mut options = m.open.iter().filter(|d| has(d, n));
            if let Some(d) = options.next() {
                if options.next().is_some() {
                    return Err(format!("ambiguous {n}"));
                }
                return Ok(format!("{d}.{n}"));
            }
            // Core imports also expose unqualified primitives when the
            // source uses an alias. Deduplicate multiple aliases per library.
            let mut core = m
                .imports
                .iter()
                .filter(|d| d.starts_with("hydra.core.lib.") && has(d, n));
            if let Some(d) = core.next() {
                if core.next().is_some() {
                    return Err(format!("ambiguous {n}"));
                }
                return Ok(format!("{d}.{n}"));
            }
        }
        Err(format!("unknown name {n} in {module}"))
    }
    fn qualify(&mut self, module: &str, t: &mut T, params: &[String]) -> R<()> {
        for a in &mut t.1 {
            self.qualify(module, a, params)?
        }
        let arity = match t.0.as_str() {
            "int8" | "int16" | "uint8" | "uint16" | "uint32" | "uint64" | "int32" | "int64"
            | "bigint" | "string" | "boolean" | "unit" | "binary" | "float32" | "float64"
            | "decimal" => 0,
            "list" | "optional" | "set" => 1,
            "pair" | "→" | "either" | "map" => 2,
            _ if params.contains(&t.0) => 0,
            _ => {
                t.0 = self.resolve(module, &t.0, true)?;
                self.schema(&t.0)?;
                let s = &self.schemas[&t.0];
                if s.params.len() != t.1.len() {
                    return Err(format!("bad type arguments for {}", t.0));
                }
                if s.kind == "alias" {
                    let body = s.fields.get("").ok_or("recursive alias")?;
                    *t = body.subst(&s.params.iter().cloned().zip(t.1.clone()).collect())
                }
                return Ok(());
            }
        };
        if t.1.len() != arity {
            return Err(format!("bad type arguments for {}", t.0));
        }
        Ok(())
    }
    fn schema(&mut self, n: &str) -> R<()> {
        if self.schemas.contains_key(n) {
            return Ok(());
        }
        if let Some(report) = &mut self.inventory {
            report.enter(n, true);
        }
        let (module, k) = n.rsplit_once('.').ok_or("unqualified type")?;
        let tokens = self.modules[module].types[k].clone();
        let mut p = Parser(&tokens);
        let mut params = vec![];
        while !p.eat("=") {
            let a = p.id()?;
            if params.contains(&a) {
                return Err(format!("duplicate parameter {a}"));
            }
            params.push(a)
        }
        let kind = if p.eat("record") {
            "record"
        } else if p.eat("union") {
            "union"
        } else if p.eat("wrap") {
            "wrap"
        } else {
            "alias"
        };
        let mut s = Schema {
            params,
            kind: kind.into(),
            order: Vec::new(),
            fields: Map::new(),
        };
        self.schemas.insert(n.into(), s.clone());
        if kind == "wrap" {
            let mut inner = p.ty()?;
            self.qualify(module, &mut inner, &s.params)?;
            s.fields.insert("$value".into(), inner);
            s.order.push("$value".into());
        } else if kind == "alias" {
            let mut a = p.ty()?;
            self.qualify(module, &mut a, &s.params)?;
            s.fields.insert("".into(), a);
        } else {
            p.need("{")?;
            if !p.eat("}") {
                loop {
                    let key = p.id()?;
                    p.need(":")?;
                    let mut a = p.ty()?;
                    self.qualify(module, &mut a, &s.params)?;
                    s.order.push(key.clone());
                    insert(&mut s.fields, key, a)?;
                    if !p.eat(",") {
                        break;
                    }
                }
                p.need("}")?
            }
        }
        p.end()?;
        self.schemas.insert(n.into(), s);
        self.types.insert(n.into(), tokens.join(" "));
        if let Some(report) = &mut self.inventory {
            report.leave();
        }
        Ok(())
    }
    fn term(&mut self, n: &str) -> R<T> {
        let sig = self.signature(n)?;
        // An annotation breaks an inference cycle even when its unannotated
        // caller is the entry. Check every deferred body before returning.
        while let Some((name, body, annotation)) = self.pending.pop() {
            if let Some(report) = &mut self.inventory {
                report.enter(&name, false);
            }
            self.check_body(&name, body, Some(annotation))
                .map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(sig)
    }
    fn signature(&mut self, n: &str) -> R<T> {
        if let Some(sig) = self.signatures.get(n) {
            return Ok(sig.clone());
        }
        if !self.active.insert(n.into()) {
            return Err(format!("recursive term needs signature {n}"));
        }
        if let Some(report) = &mut self.inventory {
            report.enter(n, false);
        }
        let (module, k) = n.rsplit_once('.').ok_or("expected qualified entry")?;
        let tokens = self
            .modules
            .get(module)
            .and_then(|m| m.terms.get(k))
            .ok_or_else(|| format!("missing term {n}"))?
            .clone();
        let mut p = Parser(&tokens);
        let annotated = if p.eat(":") {
            let params = if p.eat("∀") { p.names()? } else { vec![] };
            p.equality_constraint(&params)?;
            let mut t = p.ty()?;
            self.qualify(module, &mut t, &params)?;
            let t = t.subst(
                &params
                    .iter()
                    .map(|s| (s.clone(), base(&format!("!{s}"))))
                    .collect(),
            );
            self.signatures.insert(n.into(), t.clone());
            Some(t)
        } else {
            None
        };
        p.need("=")?;
        let body = p.expr()?;
        p.end()?;
        if let Some(sig) = annotated {
            self.pending.push((n.into(), body, sig.clone()));
            if let Some(report) = &mut self.inventory {
                report.leave();
            }
            return Ok(sig);
        }
        self.check_body(n, body, None)
    }
    fn check_body(&mut self, n: &str, mut body: E, annotated: Option<T>) -> R<T> {
        let (module, _) = n.rsplit_once('.').ok_or("expected qualified entry")?;
        let mut i = Infer::default();
        let t = i.expr(self, module, &mut body, &Map::new())?;
        let sig = if let Some(a) = annotated {
            i.unify(&t, &a)?;
            a
        } else {
            i.normalize(&t)
        };
        self.active.remove(n);
        if let Some(report) = &mut self.inventory {
            report.leave();
        }
        self.terms.insert(
            n.into(),
            Definition {
                signature: sig.show(),
                body,
            },
        );
        self.signatures.insert(n.into(), sig.clone());
        Ok(sig)
    }
}

/// Compile the selected term closure. Inputs are complete module texts in dependency order.
pub fn compile(sources: &[String], entry: &str, related: &[String]) -> Result<Bundle, String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn_scoped(scope, || {
                let mut g = Graph::default();
                for s in sources {
                    g.index(s)?
                }
                for n in std::iter::once(entry).chain(related.iter().map(String::as_str)) {
                    g.term(n).map_err(|e| format!("{n}: {e}"))?;
                }
                let b = Bundle {
                    kernel: "0.18.2".into(),
                    primitives: pin("hydra.core.lib.math")?.into(),
                    source: digest(&serde_json::to_vec(sources).map_err(|e| e.to_string())?),
                    imports: g.libs,
                    types: g.types,
                    terms: g.terms,
                };
                b.verify(&b.id())
                    .map_err(|e| format!("invalid bundle {e:?}"))?;
                Ok(b)
            })
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|_| "frontend failed".to_string())?
    })
}

pub fn tests(sources: &[String], module: &str) -> Result<Vec<String>, String> {
    let prefix = format!("{module}.test");
    Ok(terms(sources, module)?
        .into_iter()
        .filter(|k| k.starts_with(&prefix))
        .collect())
}

pub fn terms(sources: &[String], module: &str) -> Result<Vec<String>, String> {
    let mut g = Graph::default();
    for s in sources {
        g.index(s)?
    }
    let m = g
        .modules
        .get(module)
        .ok_or_else(|| format!("missing module {module}"))?;
    Ok(m.terms.keys().map(|k| format!("{module}.{k}")).collect())
}

use serde_json::{Value as Json, json};
fn shape(t: &T) -> R<Json> {
    Ok(match t.0.as_str() {
        "boolean" => {
            json!({"node":"TypeLiteral","fields":[{"node":"LiteralTypeBoolean","fields":[]}]})
        }
        "string" => {
            json!({"node":"TypeLiteral","fields":[{"node":"LiteralTypeString","fields":[]}]})
        }
        "int64" => {
            json!({"node":"TypeLiteral","fields":[{"node":"LiteralTypeInteger","fields":[{"enum":"IntegerType","key":"INT64"}]}]})
        }
        "list" => json!({"node":"TypeList","fields":[shape(&t.1[0])?]}),
        n if n.contains('.') && t.1.is_empty() => {
            json!({"node":"TypeVariable","fields":[{"node":"Name","fields":[n]}]})
        }
        _ => return Err(format!("unsupported service type {}", t.show())),
    })
}
pub fn schemas(sources: &[String], names: &[String]) -> Result<Json, String> {
    let mut g = Graph::default();
    for s in sources {
        g.index(s)?
    }
    schema_descriptors(g, names)
}

fn schema_descriptors(mut g: Graph<'_>, names: &[String]) -> R<Json> {
    for n in names {
        let (m, k) = n.rsplit_once('.').ok_or("expected qualified type")?;
        if !g.modules.get(m).is_some_and(|x| x.types.contains_key(k)) {
            return Err(format!("unknown type {n}"));
        }
        g.schema(n)?;
    }
    let mut out = json!({});
    for (n, s) in g.schemas {
        if !s.params.is_empty() || s.kind != "record" {
            return Err(format!("unsupported service type {n}"));
        }
        let mut fields = vec![];
        for key in s.order {
            let t = &s.fields[&key];
            fields.push(
                json!({"node":"FieldType","fields":[{"node":"Name","fields":[key]},shape(t)?]}),
            )
        }
        out[n] = json!({"node":"TypeScheme","fields":[[],{"node":"TypeRecord","fields":[fields]}]});
    }
    Ok(out)
}

// Only boundary data crosses into the generated JavaScript codec. Helpers
// may be polymorphic or higher order without becoming exported types.
fn boundary(t: &T, graph: &Graph, out: &mut Json) -> R<Json> {
    let name = t.0.as_str();
    Ok(match name {
        "unit" | "int32" | "int64" | "boolean" | "string" => json!(name),
        "list" | "optional" | "set" => json!({(name):boundary(&t.1[0],graph,out)?}),
        "pair" | "either" | "map" => {
            json!({(name):[boundary(&t.1[0],graph,out)?,boundary(&t.1[1],graph,out)?]})
        }
        _ if t.1.is_empty() && graph.schemas.contains_key(name) => {
            if out.get(name).is_none() {
                out[name] = Json::Null;
                let s = &graph.schemas[name];
                let mut fields = json!({});
                for key in &s.order {
                    fields[key] = boundary(&s.fields[key], graph, out)?;
                }
                out[name] = json!({(s.kind.as_str()):fields});
            }
            json!(name)
        }
        _ => return Err(format!("unsupported export type {}", t.show())),
    })
}
pub fn exports(sources: &[String], names: &[String]) -> Result<Json, String> {
    let mut g = Graph::default();
    for source in sources {
        g.index(source)?
    }
    let mut schema = json!({});
    let mut signatures = json!({});
    for name in names {
        let signature = g.term(name).map_err(|e| format!("{name}: {e}"))?;
        let mut t = &signature;
        let mut parts = vec![];
        while t.0 == "→" {
            parts.push(boundary(&t.1[0], &g, &mut schema)?);
            t = &t.1[1]
        }
        parts.push(boundary(t, &g, &mut schema)?);
        signatures[name] = Json::Array(parts);
    }
    Ok(json!({"schema":schema,"signatures":signatures}))
}
