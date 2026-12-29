//! Reflect checked definitions as Hydra 0.18.2 model and packaging values.
//! Keep the declaration order and the written signature across module boundaries.
use super::*;

fn core(t: &str) -> String {
    let module = match t {
        "Definition" | "Module" | "ModuleName" | "ModuleDependency" | "TermDefinition"
        | "TypeDefinition" | "EntityMetadata" => "packaging",
        "Parameter" | "TermSignature" | "TypeParameter" | "Result" => "typing",
        _ => "model",
    };
    format!("hydra.core.{module}.{t}")
}
fn rec<const N: usize>(t: &str, pairs: [(&str, V); N]) -> V {
    V::Record(
        core(t),
        pairs.into_iter().map(|(k, v)| (k.into(), v)).collect(),
    )
}
fn arm(t: &str, k: &str, x: V) -> V {
    V::Union(core(t), k.into(), Box::new(x))
}
fn some(x: V) -> V {
    V::Union("hydra.optional".into(), "given".into(), Box::new(x))
}
fn none() -> V {
    V::Union("hydra.optional".into(), "none".into(), Box::new(V::Unit))
}
fn empty() -> V {
    V::List(vec![])
}
fn name(n: &str) -> V {
    rec("Name", [("$value", V::Text(n.into()))])
}
pub fn module_name(n: &str) -> V {
    rec("ModuleName", [("$value", V::Text(n.into()))])
}
fn meta(doc: &str) -> V {
    if doc.is_empty() {
        return none();
    }
    some(rec(
        "EntityMetadata",
        [
            ("description", some(V::Text(doc.into()))),
            ("comments", empty()),
            ("seeAlso", empty()),
            ("lifecycle", none()),
            ("provisions", empty()),
        ],
    ))
}
fn typ(t: &T) -> V {
    let k = t.0.as_str();
    let args = &t.1;
    let ty = |k: &str, x| arm("Type", k, x);
    let binary = |n: &str, a: &str, b: &str| rec(n, [(a, typ(&args[0])), (b, typ(&args[1]))]);
    match k {
        "string" | "boolean" | "binary" | "decimal" => {
            ty("literal", arm("LiteralType", k, V::Unit))
        }
        "int8" | "int16" | "uint8" | "uint16" | "uint32" | "uint64" | "int32" | "int64"
        | "bigint" => ty(
            "literal",
            arm("LiteralType", "integer", arm("IntegerType", k, V::Unit)),
        ),
        "float32" | "float64" => ty(
            "literal",
            arm("LiteralType", "float", arm("FloatType", k, V::Unit)),
        ),
        "unit" => ty("unit", V::Unit),
        "list" | "set" | "optional" => ty(k, typ(&args[0])),
        "either" => ty(k, binary("EitherType", "left", "right")),
        "map" => ty(k, binary("MapType", "keys", "values")),
        "pair" => ty(k, binary("PairType", "first", "second")),
        "→" => ty("function", binary("FunctionType", "domain", "codomain")),
        _ => args
            .iter()
            .fold(ty("variable", name(k.trim_start_matches('!'))), |f, x| {
                ty(
                    "application",
                    rec("ApplicationType", [("function", f), ("argument", typ(x))]),
                )
            }),
    }
}
fn signature(mut t: &T, params: Vec<String>, equality: Option<&str>) -> V {
    let mut inputs = vec![];
    while t.0 == "→" {
        inputs.push(rec(
            "Parameter",
            [
                ("name", none()),
                ("description", none()),
                ("type", typ(&t.1[0])),
                ("isLazy", V::Bool(false)),
                ("annotations", none()),
            ],
        ));
        t = &t.1[1];
    }
    let params = params
        .iter()
        .map(|p| {
            let constraints = if equality == Some(p.as_str()) {
                V::List(vec![arm("TypeClassConstraint", "simple", name("equality"))])
            } else {
                empty()
            };
            rec(
                "TypeParameter",
                [("name", name(p)), ("constraints", constraints)],
            )
        })
        .collect();
    some(rec(
        "TermSignature",
        [
            ("typeParameters", V::List(params)),
            ("parameters", V::List(inputs)),
            (
                "result",
                rec(
                    "Result",
                    [
                        ("description", none()),
                        ("type", typ(t)),
                        ("annotations", none()),
                    ],
                ),
            ),
        ],
    ))
}

fn reflect_term(e: &E, schemas: &Map<String, Schema>) -> R<V> {
    let term = |x: &E| reflect_term(x, schemas);
    let node = |k: &str, x| arm("Term", k, x);
    let field =
        |k: &str, x: &E| -> R<V> { Ok(rec("Field", [("name", name(k)), ("term", term(x)?)])) };
    Ok(match e {
        E::Ref(n) => node("variable", name(n)),
        E::Lit(V::Unit) => node("unit", V::Unit),
        E::Lit(v) => node(
            "literal",
            match v {
                V::Text(_) => arm("Literal", "string", v.clone()),
                V::Bool(_) => arm("Literal", "boolean", v.clone()),
                V::Float64(_) => arm("Literal", "float", arm("FloatValue", "float64", v.clone())),
                V::Int32(_) | V::Int64(_) | V::Bigint(_) => arm(
                    "Literal",
                    "integer",
                    arm(
                        "IntegerValue",
                        match v {
                            V::Int32(_) => "int32",
                            V::Int64(_) => "int64",
                            _ => "bigint",
                        },
                        v.clone(),
                    ),
                ),
                _ => return Err("unsupported reflected literal".into()),
            },
        ),
        E::Lambda(p, b) => node(
            "lambda",
            rec(
                "Lambda",
                [
                    ("parameter", name(p)),
                    ("domain", none()),
                    ("body", term(b)?),
                ],
            ),
        ),
        E::Apply(f, x) => node(
            "application",
            rec(
                "Application",
                [("function", term(f)?), ("argument", term(x)?)],
            ),
        ),
        E::Let(bs, b) => node(
            "let",
            rec(
                "Let",
                [
                    (
                        "bindings",
                        V::List(
                            bs.iter()
                                .map(|(n, x)| {
                                    Ok(rec(
                                        "Binding",
                                        [
                                            ("name", name(n)),
                                            ("term", term(x)?),
                                            ("typeScheme", none()),
                                        ],
                                    ))
                                })
                                .collect::<R<_>>()?,
                        ),
                    ),
                    ("body", term(b)?),
                ],
            ),
        ),
        E::List(xs) => node("list", V::List(xs.iter().map(term).collect::<R<_>>()?)),
        E::Pair(a, b) => node("pair", V::Pair(Box::new(term(a)?), Box::new(term(b)?))),
        E::Project(n, k) if k == "$value" => node("unwrap", name(n)),
        E::Project(n, k) => node(
            "project",
            rec(
                "Projection",
                [("typeName", name(n)), ("fieldName", name(k))],
            ),
        ),
        E::Record(n, xs) if xs.contains_key("$value") => node(
            "wrap",
            rec(
                "WrappedTerm",
                [("typeName", name(n)), ("body", term(&xs["$value"])?)],
            ),
        ),
        E::Record(n, xs) => node(
            "record",
            rec(
                "Record",
                [
                    ("typeName", name(n)),
                    (
                        "fields",
                        V::List(xs.iter().map(|(k, x)| field(k, x)).collect::<R<_>>()?),
                    ),
                ],
            ),
        ),
        E::Inject(n, k, x) if n == "hydra.optional" => node(
            "optional",
            if k == "none" { none() } else { some(term(x)?) },
        ),
        E::Inject(n, k, x) => node(
            "inject",
            rec(
                "Injection",
                [("typeName", name(n)), ("field", field(k, x)?)],
            ),
        ),
        E::Cases(n, xs) | E::CasesWithDefault(n, xs, _) => {
            let fallback = if let E::CasesWithDefault(_, _, x) = e {
                some(term(x)?)
            } else {
                none()
            };
            // Executable cases use a sorted map. Reflect alternatives in the
            // union's declared order so charts follow the event definitions.
            let cases = schemas
                .get(n)
                .ok_or_else(|| format!("missing case schema {n}"))?
                .order
                .iter()
                .filter_map(|k| xs.get(k).map(|x| (k, x)))
                .map(|(k, x)| {
                    Ok(rec(
                        "CaseAlternative",
                        [("name", name(k)), ("handler", term(x)?)],
                    ))
                })
                .collect::<R<_>>()?;
            node(
                "cases",
                rec(
                    "CaseStatement",
                    [
                        ("typeName", name(n)),
                        ("default", fallback),
                        ("cases", V::List(cases)),
                    ],
                ),
            )
        }
        E::Left(x) => node("either", V::Left(Box::new(term(x)?))),
        E::Right(x) => node("either", V::Right(Box::new(term(x)?))),
    })
}

fn scheme_value(s: &Schema) -> V {
    let body = match s.kind.as_str() {
        "alias" => typ(&s.fields[""]),
        "wrap" => arm("Type", "wrap", typ(&s.fields["$value"])),
        k => arm(
            "Type",
            k,
            V::List(
                s.order
                    .iter()
                    .map(|f| {
                        rec(
                            "FieldType",
                            [("name", name(f)), ("type", typ(&s.fields[f]))],
                        )
                    })
                    .collect(),
            ),
        ),
    };
    rec(
        "TypeScheme",
        [
            (
                "variables",
                V::List(s.params.iter().map(|p| name(p)).collect()),
            ),
            ("body", body),
            ("constraints", V::Map(vec![])),
        ],
    )
}
fn description(source: &str, token: &str) -> String {
    let start = token.as_ptr() as usize - source.as_ptr() as usize;
    let mut lines = source[..start]
        .trim_end()
        .lines()
        .rev()
        .map_while(|l| {
            l.trim_start()
                .strip_prefix("##")
                .map(|s| s.strip_prefix(' ').unwrap_or(s))
        })
        .collect::<Vec<_>>();
    lines.reverse();
    lines.join("\n")
}
/// Check types in source order. Run validation separately for case coverage.
/// Earlier modules expose exactly the signatures checked by Graph.
/// Only requested modules are materialised as values.
pub fn reflect(sources: &[String], select: &Set<String>) -> R<Vec<V>> {
    let mut checker = Reflector::default();
    let mut out = vec![];
    for source in sources {
        if let Some(m) = checker.add(source, |m| select.contains(m))? {
            out.push(m)
        }
    }
    Ok(out)
}

/// One ordered source snapshot. Discard it on the first error. Run
/// validate on the completed snapshot before publishing it.
#[derive(Default)]
pub struct Reflector<'a>(Graph<'a>);
impl<'a> Reflector<'a> {
    pub fn add(&mut self, source: &'a str, select: impl FnOnce(&str) -> bool) -> R<Option<V>> {
        let g = &mut self.0;
        g.defer_coverage = true;
        g.index(source)?;
        let tokens = lex(source)?;
        let mut p = Parser(&tokens);
        p.need("module")?;
        let m = p.path()?;
        let selected = select(&m);
        let mut deps = vec![];
        while p.eat("import") {
            deps.push(rec(
                "ModuleDependency",
                [("module", module_name(&p.path()?)), ("package", none())],
            ));
            if p.eat("as") {
                p.id()?;
            }
        }
        let mut defs = vec![];
        while !p.0.is_empty() {
            let keyword = p.peek();
            let doc = description(source, keyword);
            let is_type = p.eat("type");
            if !is_type {
                p.need("term")?;
            }
            let k = p.id()?;
            let full = format!("{m}.{k}");
            let module = &g.modules[&m];
            let tokens = if is_type {
                &module.types[&k]
            } else {
                &module.terms[&k]
            };
            let mut signature_tokens = Parser(&p.0[..tokens.len()]);
            p.0 = &p.0[tokens.len()..];
            if is_type {
                g.schema(&full).map_err(|e| format!("{full}: {e}"))?;
                if selected {
                    defs.push(arm(
                        "Definition",
                        "type",
                        rec(
                            "TypeDefinition",
                            [
                                ("name", name(&full)),
                                ("metadata", meta(&doc)),
                                ("body", scheme_value(&g.schemas[&full])),
                            ],
                        ),
                    ));
                }
            } else {
                let sig = g.term(&full).map_err(|e| format!("{full}: {e}"))?;
                if selected {
                    let written = if signature_tokens.eat(":") {
                        let params = if signature_tokens.eat("∀") {
                            signature_tokens.names()?
                        } else {
                            vec![]
                        };
                        let equality = signature_tokens.equality_constraint(&params)?;
                        signature(&sig, params, equality)
                    } else {
                        none()
                    };
                    let body = reflect_term(&g.terms[&full].body, &g.schemas)
                        .map_err(|e| format!("{full}: {e}"))?;
                    defs.push(arm(
                        "Definition",
                        "term",
                        rec(
                            "TermDefinition",
                            [
                                ("name", name(&full)),
                                ("metadata", meta(&doc)),
                                ("signature", written),
                                ("body", body),
                            ],
                        ),
                    ));
                }
            }
        }
        Ok(selected.then(|| {
            rec(
                "Module",
                [
                    ("name", module_name(&m)),
                    ("metadata", none()),
                    ("dependencies", V::List(deps)),
                    ("definitions", V::List(defs)),
                ],
            )
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflect_binary64_without_rounding() {
        let n = V::Float64(hydra_wire::Float64::new(2.5).unwrap());
        assert_eq!(
            reflect_term(&E::Lit(n.clone()), &Map::new()).unwrap(),
            arm(
                "Term",
                "literal",
                arm("Literal", "float", arm("FloatValue", "float64", n))
            )
        );
    }
}
