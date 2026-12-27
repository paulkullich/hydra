//! Construct a single Hydra expression. No source fragments enter through edits.
use super::*;
use hydra_wire::Expr;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    name: String,
    #[serde(default)]
    create: bool,
    body: Body,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Body {
    String(String),
    Boolean(bool),
    Int64(String),
    Ref(String),
    Lambda(String, Box<Body>),
    Apply(Box<Body>, Box<Body>),
    List(Vec<Body>),
}

fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl Body {
    fn print(&self, bound: &mut Vec<String>) -> Result<String> {
        Ok(match self {
            Self::String(s) if !s.chars().any(char::is_control) => serde_json::to_string(s)?,
            Self::Boolean(b) => b.to_string(),
            Self::Int64(s) if V::Int64(s.clone()).valid() => format!("{s}:int64"),
            Self::Ref(n)
                if bound.contains(n) || (n.contains('.') && n.split('.').all(identifier)) =>
            {
                n.clone()
            }
            Self::Lambda(n, x) if identifier(n) => {
                bound.push(n.clone());
                let result = format!("(λ{n}. {})", x.print(bound)?);
                bound.pop();
                result
            }
            Self::Apply(f, x) => format!("({} {})", f.print(bound)?, x.print(bound)?),
            Self::List(xs) => format!(
                "[{}]",
                xs.iter()
                    .map(|x| x.print(bound))
                    .collect::<Result<Vec<_>>>()?
                    .join(", ")
            ),
            _ => bail!("invalid or unsupported expression constructor"),
        })
    }
}

pub(super) fn show(expr: &Expr) -> Json {
    match expr {
        Expr::Lit(V::Text(s)) => json!({"string":s}),
        Expr::Lit(V::Bool(b)) => json!({"boolean":b}),
        Expr::Lit(V::Int64(n)) => json!({"int64":n}),
        Expr::Lit(V::List(items)) => {
            json!({"list":items.iter().map(|v|show(&Expr::Lit(v.clone()))).collect::<Vec<_>>()})
        }
        Expr::Ref(n) => json!({"ref":n}),
        Expr::Lambda(n, x) => json!({"lambda":[n,show(x)]}),
        Expr::Apply(f, x) => json!({"apply":[show(f),show(x)]}),
        Expr::List(xs) => json!({"list":xs.iter().map(show).collect::<Vec<_>>()}),
        _ => json!({"native":expr}),
    }
}

impl Snapshot {
    pub(super) fn edit(self: &Rc<Self>, changes: &Json) -> Result<(Rc<Self>, Vec<String>)> {
        let edits: Vec<Change> = serde_json::from_value(changes.clone())?;
        ensure!(!edits.is_empty(), "empty edit");
        let mut seen = BTreeSet::new();
        let mut names = Vec::new();
        let mut sources = self.sources.clone();
        let mut spans = Vec::new();
        for (change, raw) in edits.into_iter().zip(changes.as_array().unwrap()) {
            let name = change.name;
            let (module, local) = name.rsplit_once('.').context("expected a qualified name")?;
            ensure!(
                identifier(local) && seen.insert(name.clone()),
                "invalid or duplicate term {name}"
            );
            let i = self.index(module)?;
            let expr = change.body.print(&mut vec![])?;
            match (self.symbols.get(&name), change.create) {
                (None, true) => {
                    Rc::make_mut(&mut sources[i]).push_str(&format!("\nterm {local} = {expr}\n"))
                }
                (Some(s), false) if s.kind == "term" => {
                    if self.sources[i][s.body_start..s.end] == expr
                        || self.body(&name).is_ok_and(|x| x == raw["body"])
                    {
                        continue;
                    }
                    spans.push((i, s.body_start, s.end, expr));
                }
                _ => bail!("create/update mismatch {name}"),
            }
            names.push(name);
        }
        if names.is_empty() {
            return Ok((self.clone(), names));
        }
        // Replace back to front so all offsets remain relative to the same pin.
        spans.sort_unstable();
        for (i, start, end, expr) in spans.into_iter().rev() {
            Rc::make_mut(&mut sources[i]).replace_range(start..end, &expr);
        }
        Ok((
            Self::recheck(sources, Some(self)).context("type checking edit")?,
            names,
        ))
    }
}
