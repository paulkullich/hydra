use super::*;

pub fn lex(mut s: &str) -> R<Vec<&str>> {
    let mut out = vec![];
    while !s.is_empty() {
        let start = s;
        let c = s.chars().next().unwrap();
        s = &s[c.len_utf8()..];
        match c {
            '#' => {
                s = s.split_once('\n').map_or("", |(_, r)| r);
                continue;
            }
            c if c.is_whitespace() => continue,
            '`' => {
                let (name, rest) = s.split_once('`').ok_or("unfinished quoted identifier")?;
                if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Err("invalid quoted identifier".into());
                }
                s = rest;
            }
            '"' => loop {
                let ch = s.chars().next().ok_or("unclosed string")?;
                s = &s[ch.len_utf8()..];
                if ch == '"' {
                    break;
                }
                if ch == '\\' {
                    s = &s[s.chars().next().ok_or("unfinished escape")?.len_utf8()..]
                }
            },
            ':' if s.starts_with('=') => s = &s[1..],
            'λ' | '∀' | '→' => (),
            '-' | '0'..='9' => {
                s = s.trim_start_matches(|x: char| x.is_ascii_digit());
                if s.starts_with('.') && s[1..].starts_with(|x: char| x.is_ascii_digit()) {
                    s = s[1..].trim_start_matches(|x: char| x.is_ascii_digit());
                }
                if s.starts_with(['e', 'E']) {
                    let exponent = s[1..].strip_prefix(['+', '-']).unwrap_or(&s[1..]);
                    if exponent.starts_with(|x: char| x.is_ascii_digit()) {
                        s = exponent.trim_start_matches(|x: char| x.is_ascii_digit());
                    }
                }
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                s = s.trim_start_matches(|x: char| x.is_ascii_alphanumeric() || x == '_')
            }
            _ => (),
        }
        out.push(&start[..start.len() - s.len()]);
    }
    Ok(out)
}

pub struct Parser<'tokens, 'a>(pub &'tokens [&'a str]);
impl<'a> Parser<'_, 'a> {
    pub fn peek(&self) -> &'a str {
        self.0.first().copied().unwrap_or("")
    }
    fn pop(&mut self) -> R<&'a str> {
        let (t, rest) = self.0.split_first().ok_or("unexpected end")?;
        self.0 = rest;
        Ok(t)
    }
    pub fn eat(&mut self, t: &str) -> bool {
        if self.peek() == t {
            self.0 = &self.0[1..];
            true
        } else {
            false
        }
    }
    pub fn need(&mut self, t: &str) -> R<()> {
        if self.eat(t) {
            Ok(())
        } else {
            Err(format!("expected {t}, got {:?}", self.peek()))
        }
    }
    pub fn id(&mut self) -> R<String> {
        let t = self.pop()?.trim_matches('`');
        if !t.starts_with(|x: char| x.is_ascii_alphabetic() || x == '_') {
            return Err(format!("expected name, got {t}"));
        }
        Ok(t.into())
    }
    pub fn path(&mut self) -> R<String> {
        let mut s = self.id()?;
        while self.eat(".") {
            s.push('.');
            s += &self.id()?
        }
        Ok(s)
    }
    pub fn names(&mut self) -> R<Vec<String>> {
        let mut ns = vec![];
        loop {
            let n = self.id()?;
            if ns.contains(&n) {
                return Err(format!("duplicate {n}"));
            }
            ns.push(n);
            if !self.eat(",") {
                break;
            }
        }
        self.need(".")?;
        Ok(ns)
    }
    pub fn equality_constraint(&mut self, params: &[String]) -> R<Option<&'a str>> {
        if let ["(", "equality", arg, ")", "⇒", tail @ ..] = self.0 {
            if !params.iter().any(|p| p == arg) {
                return Err(format!("unknown equality parameter {arg}"));
            }
            self.0 = tail;
            Ok(Some(*arg))
        } else {
            Ok(None)
        }
    }
    pub fn ty(&mut self) -> R<T> {
        let mut t = self.type_atom()?;
        while self.peek() == "("
            || self
                .peek()
                .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '`')
        {
            t.1.push(self.type_atom()?);
        }
        if self.eat("→") {
            t = two("→", t, self.ty()?)
        }
        Ok(t)
    }
    fn type_atom(&mut self) -> R<T> {
        Ok(if self.eat("(") {
            let a = self.ty()?;
            let t = if self.eat(",") {
                two("pair", a, self.ty()?)
            } else {
                a
            };
            self.need(")")?;
            t
        } else {
            let name = self.path()?;
            let mut args = vec![];
            if self.eat("<") {
                loop {
                    args.push(self.ty()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.need(">")?
            }
            T(name, args)
        })
    }
    pub fn end(&self) -> R<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(format!("unexpected {}", self.peek()))
        }
    }
    pub fn expr(&mut self) -> R<E> {
        let mut x = self.atom()?;
        while !matches!(self.peek(), "" | "," | ")" | "]" | "}" | "in" | "{") {
            x = E::Apply(x.into(), self.atom()?.into());
        }
        Ok(x)
    }
    fn atom(&mut self) -> R<E> {
        let t = self.peek();
        match t {
            "λ" => {
                self.pop()?;
                let ns = self.names()?;
                let mut x = self.expr()?;
                for n in ns.into_iter().rev() {
                    x = E::Lambda(n, x.into())
                }
                Ok(x)
            }
            "let" => {
                self.pop()?;
                let mut map = Map::new();
                loop {
                    let n = self.id()?;
                    self.need(":=")?;
                    insert(&mut map, n, self.expr()?)?;
                    if !self.eat(",") {
                        break;
                    }
                }
                self.need("in")?;
                Ok(E::Let(map, self.expr()?.into()))
            }
            "(" => {
                self.pop()?;
                let a = self.expr()?;
                let x = if self.eat(",") {
                    E::Pair(a.into(), self.expr()?.into())
                } else {
                    a
                };
                self.need(")")?;
                Ok(x)
            }
            "[" => {
                self.pop()?;
                let mut xs = vec![];
                if !self.eat("]") {
                    loop {
                        xs.push(self.expr()?);
                        if !self.eat(",") {
                            break;
                        }
                    }
                    self.need("]")?
                }
                Ok(E::List(xs))
            }
            "record" | "inject" | "project" | "wrap" if self.0.get(1) == Some(&"(") => {
                self.pop()?;
                self.need("(")?;
                let n = self.path()?;
                self.need(")")?;
                self.need("{")?;
                let x = match t {
                    "wrap" => E::Record(n, Map::from([("$value".into(), self.expr()?)])),
                    "project" => E::Project(n, self.id()?),
                    "inject" => {
                        let k = self.id()?;
                        self.need("=")?;
                        E::Inject(n, k, self.expr()?.into())
                    }
                    _ => {
                        let mut fields = Map::new();
                        if self.peek() != "}" {
                            loop {
                                let k = self.id()?;
                                self.need("=")?;
                                insert(&mut fields, k, self.expr()?)?;
                                if !self.eat(",") {
                                    break;
                                }
                            }
                        }
                        E::Record(n, fields)
                    }
                };
                self.need("}")?;
                Ok(x)
            }
            "case" => {
                self.pop()?;
                let n = self.path()?;
                let arg = self.expr()?;
                self.need("{")?;
                let mut fields = Map::new();
                let mut default = None;
                loop {
                    let k = self.id()?;
                    if k == "_" {
                        self.need("=")?;
                        default = Some(self.expr()?.into());
                        break;
                    }
                    let v = self.id()?;
                    self.need("=")?;
                    insert(&mut fields, k, E::Lambda(v, self.expr()?.into()))?;
                    if !self.eat(",") {
                        break;
                    }
                }
                self.need("}")?;
                let cases = match default {
                    Some(d) => E::CasesWithDefault(n, fields, d),
                    None => E::Cases(n, fields),
                };
                Ok(E::Apply(cases.into(), arg.into()))
            }
            "left" | "right" | "given"
                if t == "given"
                    || !matches!(
                        self.0.get(1).copied(),
                        None | Some(")" | "]" | "}" | "," | "in" | "{")
                    ) =>
            {
                self.pop()?;
                let a = self.atom()?.into();
                Ok(match t {
                    "left" => E::Left(a),
                    "right" => E::Right(a),
                    _ => E::Inject("hydra.optional".into(), "given".into(), a),
                })
            }
            "none" => {
                self.pop()?;
                Ok(E::Inject(
                    "hydra.optional".into(),
                    "none".into(),
                    E::Lit(V::Unit).into(),
                ))
            }
            "unit" | "true" | "false" => {
                self.pop()?;
                Ok(E::Lit(if t == "unit" {
                    V::Unit
                } else {
                    V::Bool(t == "true")
                }))
            }
            _ if t.starts_with('"') => {
                self.pop()?;
                Ok(E::Lit(V::Text(
                    serde_json::from_str(t).map_err(|e| e.to_string())?,
                )))
            }
            _ if t.starts_with(|c: char| c.is_ascii_digit() || c == '-') => {
                self.pop()?;
                let width = if self.eat(":") { self.pop()? } else { "int32" };
                let err = || format!("bad {width} literal {t}");
                let v = match width {
                    "int32" => V::Int32(t.parse().map_err(|_| err())?),
                    "int64" => V::Int64(t.parse::<i64>().map_err(|_| err())?.to_string()),
                    "bigint" => V::Bigint(t.into()),
                    "float64" => {
                        V::Float64(hydra_wire::Float64::try_from(t.to_owned()).map_err(|_| err())?)
                    }
                    _ => return Err(err()),
                };
                if !v.valid() {
                    return Err(err());
                }
                Ok(E::Lit(v))
            }
            _ => {
                let name = self.path()?;
                if self.peek() == "/" {
                    let slash = self.pop()?;
                    let field = if self
                        .peek()
                        .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                        && self.peek().as_ptr() == slash.as_ptr().wrapping_add(1)
                    {
                        self.id()?
                    } else {
                        "$value".to_string()
                    };
                    return Ok(E::Project(name, field));
                }
                if !name
                    .rsplit('.')
                    .next()
                    .unwrap()
                    .starts_with(|c: char| c.is_ascii_uppercase())
                    || !self.eat("{")
                {
                    return Ok(E::Ref(name));
                }
                // The schema distinguishes a unit alternative from a wrapped variable.
                let mut fields = Map::new();
                if self.0.get(1) == Some(&"=") {
                    loop {
                        let field = self.id()?;
                        self.need("=")?;
                        insert(&mut fields, field, self.expr()?)?;
                        if !self.eat(",") {
                            break;
                        }
                    }
                } else if self.peek() != "}" {
                    fields.insert("$value".into(), self.expr()?);
                }
                self.need("}")?;
                Ok(E::Record(name, fields))
            }
        }
    }
}
