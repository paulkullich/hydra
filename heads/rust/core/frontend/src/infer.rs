use super::*;

#[derive(Default)]
pub struct Infer {
    next: usize,
    bindings: Map<String, T>,
}
impl Infer {
    pub(super) fn fresh(&mut self) -> T {
        self.var("t")
    }
    fn var(&mut self, kind: &str) -> T {
        self.next += 1;
        base(&format!("?{kind}{}", self.next))
    }
    pub fn normalize(&self, t: &T) -> T {
        if let Some(a) = self.bindings.get(&t.0) {
            return self.normalize(a);
        }
        T(t.0.clone(), t.1.iter().map(|a| self.normalize(a)).collect())
    }
    fn occurs(n: &str, t: &T) -> bool {
        t.0 == n || t.1.iter().any(|a| Self::occurs(n, a))
    }
    pub fn unify(&mut self, a: &T, b: &T) -> R<()> {
        let (a, b) = (self.normalize(a), self.normalize(b));
        if a == b {
            return Ok(());
        }
        if a.0.starts_with('?') || b.0.starts_with('?') {
            // Preserve the tighter bound when two unknowns meet.
            let (v, t) = if !a.0.starts_with('?')
                || b.0.starts_with("?t")
                || (a.0.starts_with("?n") && b.0.starts_with("?r"))
            {
                (b, a)
            } else {
                (a, b)
            };
            if Self::occurs(&v.0, &t) {
                return Err("infinite type".into());
            }
            let integer =
                t.0.starts_with("?n") || matches!(t.0.as_str(), "int32" | "int64" | "bigint");
            if !integer {
                if v.0.starts_with("?n") {
                    return Err(format!("expected integer, got {}", t.show()));
                }
                if v.0.starts_with("?r") && !t.0.starts_with("?r") && t.0 != "float64" {
                    return Err(format!("expected numeric type, got {}", t.show()));
                }
            }
            self.bindings.insert(v.0, t);
            return Ok(());
        }
        if a.0 != b.0 || a.1.len() != b.1.len() {
            return Err(format!("cannot unify {} and {}", a.show(), b.show()));
        }
        for (x, y) in a.1.iter().zip(&b.1) {
            self.unify(x, y)?
        }
        Ok(())
    }
    pub(super) fn instantiate(&mut self, t: &T, vars: &mut Map<String, T>, global: bool) -> T {
        if t.0.starts_with('!') || (global && t.0.starts_with('?')) {
            return vars
                .entry(t.0.clone())
                .or_insert_with(|| {
                    self.var(match t.0.trim_start_matches('!') {
                        name if name.starts_with("?n") => "n",
                        name if name.starts_with("?r") => "r",
                        _ => "t",
                    })
                })
                .clone();
        }
        T(
            t.0.clone(),
            t.1.iter()
                .map(|a| self.instantiate(a, vars, global))
                .collect(),
        )
    }
    // Variables shared with a captured argument remain monomorphic.
    fn generalize(t: &mut T, captured: &[T]) {
        if t.0.starts_with('?') && !captured.iter().any(|outer| Self::occurs(&t.0, outer)) {
            t.0.insert(0, '!');
        }
        for a in &mut t.1 {
            Self::generalize(a, captured)
        }
    }
    fn fields(
        &mut self,
        g: &mut Graph,
        module: &str,
        n: &mut String,
        kind: &str,
    ) -> R<(T, Map<String, T>)> {
        *n = g.resolve(module, n, true)?;
        g.schema(n)?;
        let s = &g.schemas[n];
        if s.kind != kind && !(s.kind == "wrap" && kind == "record") {
            return Err(format!("{n} is not a {kind}"));
        }
        let args: Vec<_> = s.params.iter().map(|_| self.fresh()).collect();
        let vars = s.params.iter().cloned().zip(args.clone()).collect();
        Ok((
            T(n.clone(), args),
            s.fields
                .iter()
                .map(|(k, v)| (k.clone(), v.subst(&vars)))
                .collect(),
        ))
    }
    pub fn expr(&mut self, g: &mut Graph, m: &str, e: &mut E, env: &Map<String, T>) -> R<T> {
        if let E::Record(name, fields) = e {
            let full = g.lookup(m, name, true)?;
            g.schema(&full)?;
            if g.schemas[&full].kind == "union" {
                if fields.len() != 1 {
                    return Err(format!("expected one alternative for {full}"));
                }
                let (key, value) = fields.pop_first().unwrap();
                let (key, value) = if key == "$value" {
                    let E::Ref(arm) = value else {
                        return Err(format!("expected alternative for {full}"));
                    };
                    (arm, E::Lit(V::Unit))
                } else {
                    (key, value)
                };
                *e = E::Inject(name.clone(), key, Box::new(value));
            }
        }
        let exhaustive = matches!(e, E::Cases(..));
        Ok(match e {
            E::Ref(n) => {
                if let Some(t) = env.get(n) {
                    return Ok(self.instantiate(t, &mut Map::new(), false));
                }
                *n = g.resolve(m, n, false)?;
                if let Some(text) = scheme(n) {
                    let lib = n.rsplit_once('.').unwrap().0;
                    if g.inventory.is_none() {
                        g.libs.insert(lib.into(), pin(lib)?.into());
                    }
                    let tokens = lex(text)?;
                    let mut p = Parser(&tokens);
                    let t = p.ty()?;
                    p.end()?;
                    t.subst(
                        &["a", "b", "c", "d", "n", "r"]
                            .into_iter()
                            .map(|x| {
                                (
                                    x.into(),
                                    self.var(if matches!(x, "n" | "r") { x } else { "t" }),
                                )
                            })
                            .collect(),
                    )
                } else {
                    let sig = g.signature(n).map_err(|error| format!("{n}: {error}"))?;
                    self.instantiate(&sig, &mut Map::new(), true)
                }
            }
            E::Lit(v) => base(match v {
                V::Unit => "unit",
                V::Text(_) => "string",
                V::Bool(_) => "boolean",
                V::Int32(_) => "int32",
                V::Int64(_) => "int64",
                V::Bigint(_) => "bigint",
                V::Float64(_) => "float64",
                _ => return Err("unsupported literal".into()),
            }),
            E::Lambda(n, b) => {
                let mut scope = env.clone();
                let a = self.fresh();
                scope.insert(n.clone(), a.clone());
                two("→", a, self.expr(g, m, b, &scope)?)
            }
            E::Apply(f, x) => {
                let t = self.expr(g, m, f, env)?;
                let a = self.expr(g, m, x, env)?;
                let b = self.fresh();
                self.unify(&t, &two("→", a, b.clone()))?;
                b
            }
            E::Let(bs, b) => {
                let mut scope = env.clone();
                for k in bs.keys() {
                    scope.insert(k.clone(), self.fresh());
                }
                for (k, v) in bs.iter_mut() {
                    let t = self.expr(g, m, v, &scope)?;
                    self.unify(&scope[k], &t)?
                }
                let captured = env.values().map(|t| self.normalize(t)).collect::<Vec<_>>();
                for k in bs.keys() {
                    let mut t = self.normalize(&scope[k]);
                    Self::generalize(&mut t, &captured);
                    scope.insert(k.clone(), t);
                }
                self.expr(g, m, b, &scope)?
            }
            E::Pair(a, b) => two("pair", self.expr(g, m, a, env)?, self.expr(g, m, b, env)?),
            E::List(xs) => {
                let a = self.fresh();
                for x in xs {
                    let b = self.expr(g, m, x, env)?;
                    self.unify(&a, &b)?
                }
                one("list", a)
            }
            E::Left(x) => two("either", self.expr(g, m, x, env)?, self.fresh()),
            E::Right(x) => two("either", self.fresh(), self.expr(g, m, x, env)?),
            E::Inject(n, k, x) if n == "hydra.optional" => one(
                "optional",
                if k == "none" {
                    self.fresh()
                } else {
                    self.expr(g, m, x, env)?
                },
            ),
            E::Inject(n, k, x) => {
                let (t, fs) = self.fields(g, m, n, "union")?;
                let v = self.expr(g, m, x, env)?;
                self.unify(field(&fs, n, k)?, &v)?;
                t
            }
            E::Project(n, k) => {
                let (t, fs) = self.fields(g, m, n, "record")?;
                two("→", t, field(&fs, n, k)?.clone())
            }
            E::Record(n, xs) => {
                let (t, fs) = self.fields(g, m, n, "record")?;
                if g.modules[m].syntax_two && xs.len() < fs.len() {
                    for (k, ty) in &fs {
                        if ty.0 == "optional" {
                            xs.entry(k.clone()).or_insert_with(|| {
                                E::Inject(
                                    "hydra.optional".into(),
                                    "none".into(),
                                    E::Lit(V::Unit).into(),
                                )
                            });
                        }
                    }
                }
                if xs.len() != fs.len() {
                    return Err(format!("wrong fields for {n}"));
                }
                for (k, x) in xs {
                    let v = self.expr(g, m, x, env)?;
                    self.unify(field(&fs, n, k)?, &v)
                        .map_err(|e| format!("{n}.{k}: {e}"))?
                }
                t
            }
            E::Cases(n, xs) | E::CasesWithDefault(n, xs, _) => {
                let (t, fs) = self.fields(g, m, n, "union")?;
                if exhaustive && !g.defer_coverage && xs.len() != fs.len() {
                    return Err(format!("incomplete case {n}"));
                }
                if let Some(cases) = &mut g.cases {
                    cases.push(crate::Case {
                        union: n.clone(),
                        variants: g.schemas[n].order.clone(),
                        arms: xs.keys().cloned().collect(),
                        has_default: !exhaustive,
                    });
                }
                let result = self.fresh();
                for (k, x) in xs {
                    let v = self.expr(g, m, x, env)?;
                    self.unify(&two("→", field(&fs, n, k)?.clone(), result.clone()), &v)?
                }
                if let E::CasesWithDefault(_, _, x) = e {
                    let v = self.expr(g, m, x, env)?;
                    self.unify(&result, &v)?
                }
                two("→", t, result)
            }
        })
    }
}
fn field<'a>(fs: &'a Map<String, T>, n: &str, k: &str) -> R<&'a T> {
    fs.get(k).ok_or_else(|| format!("unknown field {n}.{k}"))
}
