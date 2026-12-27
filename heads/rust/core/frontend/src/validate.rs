use super::*;

/// Resolved names for language tooling. Rules about the names remain in Hydra.
pub struct Case {
    pub union: String,
    pub variants: Vec<String>,
    pub arms: Vec<String>,
    pub has_default: bool,
}

fn indexed(sources: &[String]) -> R<Graph<'_>> {
    let mut graph = Graph::default();
    for source in sources {
        graph.index(source)?;
    }
    Ok(graph)
}

/// Check sets of named functions against Hydra types. Expected type variables
/// are shared within a group. Each use of a polymorphic function stays fresh.
pub fn check_signatures(
    sources: &[String],
    variables: &[String],
    groups: &[Vec<(String, String)>],
) -> R<()> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn_scoped(scope, || {
                let mut g = indexed(sources)?;
                // The caller sees qualified names from the snapshot. Each term
                // body still resolves only through its own module's imports.
                let imports = g.modules.keys().cloned().collect();
                g.modules.insert(
                    String::new(),
                    Module {
                        imports,
                        ..Default::default()
                    },
                );
                for group in groups {
                    let mut infer = Infer::default();
                    let shared = variables
                        .iter()
                        .map(|n| (n.clone(), infer.fresh()))
                        .collect();
                    for (name, expected) in group {
                        let tokens = lex(expected)?;
                        let mut parser = Parser(&tokens);
                        let mut want = parser.ty()?;
                        parser.end()?;
                        g.qualify("", &mut want, variables)?;
                        let sig = g.term(name)?;
                        let actual = infer.instantiate(&sig, &mut Map::new(), true);
                        let want = want.subst(&shared);
                        let arity = |mut t: &T| {
                            let mut count = 0;
                            while t.0 == "→" {
                                t = &t.1[1];
                                count += 1;
                            }
                            count
                        };
                        if arity(&actual) != arity(&want) {
                            return Err(format!("{name}: expected {expected}, got {}", sig.show()));
                        }
                        infer.unify(&actual, &want).map_err(|error| {
                            format!("{name}: expected {expected}, got {}: {error}", sig.show())
                        })?;
                    }
                }
                Ok(())
            })
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|_| "signature check failed".to_string())?
    })
}

/// Allow a preview even when an old derived term mentions an obsolete arm.
pub fn variants(sources: &[String], name: &str) -> R<Vec<String>> {
    let mut g = indexed(sources)?;
    let (module, key) = name.rsplit_once('.').ok_or("expected qualified union")?;
    if !g
        .modules
        .get(module)
        .is_some_and(|m| m.types.contains_key(key))
    {
        return Err(format!("unknown type {name}"));
    }
    g.schema(name)?;
    let schema = &g.schemas[name];
    if schema.kind != "union" || !schema.params.is_empty() {
        return Err(format!("expected a concrete union for {name}"));
    }
    Ok(schema.order.clone())
}

/// The verification gate also checks declarations outside the test entry closure.
pub fn validate(sources: &[String]) -> R<Vec<Case>> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn_scoped(scope, || {
                let mut g = indexed(sources)?;
                g.cases = Some(Vec::new());
                let mut types = vec![];
                let mut terms = vec![];
                for (name, m) in &g.modules {
                    types.extend(m.types.keys().map(|t| format!("{name}.{t}")));
                    terms.extend(m.terms.keys().map(|t| format!("{name}.{t}")));
                }
                for name in types {
                    g.schema(&name).map_err(|e| format!("{name}: {e}"))?;
                }
                for name in terms {
                    g.term(&name).map_err(|e| format!("{name}: {e}"))?;
                }
                g.cases.ok_or_else(|| "missing case information".into())
            })
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|_| "validation failed".to_string())?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jointly_checked_signatures() {
        let sources = ["module m type Row = record { name: string }
            term id = λx. x
            term first = record(Row){name = \"ok\"}
            term wrong = λx. true
            term number = 1"
            .into()];
        let check = |name: &str, ty: &str| {
            check_signatures(
                &sources,
                &["s".into()],
                &[vec![
                    ("m.first".into(), "s".into()),
                    (name.into(), ty.into()),
                ]],
            )
        };
        check("m.id", "s → m.Row").unwrap();
        assert!(check("m.wrong", "s → s").is_err());
        assert!(check("m.id", "s → boolean").is_err());
        assert!(check("m.id", "m.Unknown → m.Unknown").is_err());
        assert!(check("m.missing", "s").is_err());
        assert!(check("m.id", "s").is_err());
        assert!(check("m.number", "boolean").is_err());
        check_signatures(
            &sources,
            &["s".into()],
            &[
                vec![("m.first".into(), "s".into())],
                vec![("m.number".into(), "s".into())],
            ],
        )
        .unwrap();
    }

    #[test]
    fn union_order_and_unused_cases() {
        let schema = "module a type State = union { z: unit, a: unit }";
        let source = |arms: &str| {
            vec![format!(
                "{schema} term unused = λs. case State s {{ {arms} }} term testOne = (1, 1)"
            )]
        };
        let stale = source("old x = 1, _ = 0");
        assert_eq!(variants(&stale, "a.State").unwrap(), ["z", "a"]);
        assert!(variants(&stale, "a.Missing").is_err());
        assert!(validate(&stale).is_err());
        assert!(validate(&source("a x = 1")).is_err());
        assert!(validate(&source("a x = 1, a y = 2")).is_err());
        let cases = validate(&source("a x = 1, _ = 0")).unwrap();
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].union, "a.State");
        assert_eq!(cases[0].variants, ["z", "a"]);
        assert_eq!(cases[0].arms, ["a"]);
        assert!(cases[0].has_default);
    }
}
