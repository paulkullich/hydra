//! Recognize a complete fold, including how it handles either and notifications.
//! Any different shape stays on the interpreter. No user text enters the IR.
use hydra_wire::{Bundle, Expr as E, Value};

// Only closed unary int64 expressions are eligible. Emit canonical numeric
// operands and fixed opcodes, never graph strings or user-supplied IR.
pub(crate) fn scalar(bundle: &Bundle, entry: &str) -> Option<(String, u64)> {
    let def = bundle.terms.get(entry)?;
    let E::Lambda(parameter, body) = &def.body else {
        return None;
    };
    if def.signature != "int64 → int64" || parameter.contains('.') {
        return None;
    }
    if let Some(base) = product_base(entry, parameter, body) {
        return Some((product_ir(base), 640));
    }
    let negative = call2(
        "hydra.core.lib.ordering.lt",
        r(parameter),
        E::Lit(Value::Int64("0".into())),
    );
    let negate = app(r("hydra.core.lib.math.negate"), r(parameter));
    if **body
        == app(
            call2("hydra.core.lib.logic.ifElse", negative, negate),
            r(parameter),
        )
    {
        return Some(("define i64 @hydra_scalar(i64 %x) {\n  %neg = sub i64 0, %x\n  %test = icmp slt i64 %x, 0\n  %v = select i1 %test, i64 %neg, i64 %x\n  ret i64 %v\n}\n".into(), 32));
    }
    fn emit(e: &E, param: &str, ir: &mut String, count: &mut usize) -> Option<String> {
        match e {
            E::Ref(s) if s == param => Some("%x".into()),
            E::Lit(Value::Int64(n)) => Some(n.parse::<i64>().ok()?.to_string()),
            E::Apply(f, b) => {
                let E::Apply(op, a) = &**f else { return None };
                let instruction = match reference(op)? {
                    "hydra.core.lib.math.add" => "add",
                    "hydra.core.lib.math.sub" => "sub",
                    "hydra.core.lib.math.mul" => "mul",
                    _ => return None,
                };
                let l = emit(a, param, ir, count)?;
                let r = emit(b, param, ir, count)?;
                *count += 1;
                if *count > 128 {
                    return None;
                }
                let dest = format!("%v{count}");
                ir.push_str(&format!("  {dest} = {instruction} i64 {l}, {r}\n"));
                Some(dest)
            }
            _ => None,
        }
    }
    let mut ir = String::from("define i64 @hydra_scalar(i64 %x) {\n");
    let mut count = 0;
    let result = emit(body, parameter, &mut ir, &mut count)?;
    ir.push_str(&format!("  ret i64 {result}\n}}\n"));
    (count > 0).then_some((ir, 8 + count as u64 * 10))
}

fn r(name: &str) -> E {
    E::Ref(name.into())
}

// Match the whole recurrence. A different guard, step, accumulator or recursive
// target must retain its original meaning in the evaluator.
fn product_base(entry: &str, param: &str, body: &E) -> Option<i64> {
    let E::Apply(branch, _) = body else {
        return None;
    };
    let E::Apply(_, otherwise) = &**branch else {
        return None;
    };
    let E::Lambda(x, step) = &**otherwise else {
        return None;
    };
    let E::Apply(left, _) = &**step else {
        return None;
    };
    let E::Apply(_, constant) = &**left else {
        return None;
    };
    let E::Lit(Value::Int64(raw)) = &**constant else {
        return None;
    };
    if entry == x || entry == param || x.contains('.') {
        return None;
    }
    let int = |n: i64| E::Lit(Value::Int64(n.to_string()));
    let guard = call2("hydra.core.lib.ordering.lte", r(param), int(0));
    let previous = call2("hydra.core.lib.math.sub", r(x), int(1));
    let step = call2(
        "hydra.core.lib.math.mul",
        *constant.clone(),
        app(r(entry), previous),
    );
    let expected = app(
        app(
            call2("hydra.core.lib.logic.ifElse", guard, lam(&[x], int(1))),
            lam(&[x], step),
        ),
        r(param),
    );
    if *body != expected {
        return None;
    }
    raw.parse().ok()
}

#[test]
fn product_requires_the_exact_guard_step_and_target() {
    let int = |n: i64| E::Lit(Value::Int64(n.to_string()));
    let recurrence = |limit, decrement, name: &str| {
        let guard = call2("hydra.core.lib.ordering.lte", r("n"), int(limit));
        let previous = call2("hydra.core.lib.math.sub", r("x"), int(decrement));
        let step = call2("hydra.core.lib.math.mul", int(10), app(r(name), previous));
        app(
            app(
                call2("hydra.core.lib.logic.ifElse", guard, lam(&["x"], int(1))),
                lam(&["x"], step),
            ),
            r("n"),
        )
    };
    let check = |body| product_base("a.power", "n", &body);
    assert_eq!(check(recurrence(0, 1, "a.power")), Some(10));
    assert_eq!(check(recurrence(1, 1, "a.power")), None);
    assert_eq!(check(recurrence(0, 2, "a.power")), None);
    assert_eq!(check(recurrence(0, 1, "b.power")), None);
}

// Repeated squaring. At most 63 rounds, with the same wrapping i64 arithmetic
// as the pure evaluator. The only interpolated operand is a parsed integer.
pub(super) fn product_ir(base: i64) -> String {
    format!(
        "define i64 @hydra_scalar(i64 %x) {{
entry:
  %stop = icmp sle i64 %x, 0
  br i1 %stop, label %one, label %loop
one:
  ret i64 1
loop:
  %n = phi i64 [ %x, %entry ], [ %next, %loop ]
  %factor = phi i64 [ {base}, %entry ], [ %square, %loop ]
  %acc = phi i64 [ 1, %entry ], [ %value, %loop ]
  %odd = trunc i64 %n to i1
  %product = mul i64 %factor, %acc
  %value = select i1 %odd, i64 %product, i64 %acc
  %square = mul i64 %factor, %factor
  %next = lshr i64 %n, 1
  %done = icmp eq i64 %next, 0
  br i1 %done, label %end, label %loop
end:
  ret i64 %value
}}"
    )
}
fn app(f: E, x: E) -> E {
    E::Apply(Box::new(f), Box::new(x))
}
fn call2(name: &str, a: E, b: E) -> E {
    app(app(r(name), a), b)
}
fn lam(names: &[&str], body: E) -> E {
    names
        .iter()
        .rev()
        .fold(body, |body, n| E::Lambda((*n).into(), Box::new(body)))
}
fn reference(e: &E) -> Option<&str> {
    if let E::Ref(k) = e { Some(k) } else { None }
}
fn rebuild(fold: &str) -> E {
    let bound = call2(
        "hydra.core.lib.eithers.bind",
        r("acc"),
        lam(&["s"], call2("step", r("s"), r("e"))),
    );
    let initial = E::Right(Box::new(r("seed")));
    lam(
        &["step", "seed", "events"],
        app(call2(fold, lam(&["acc", "e"], bound), initial), r("events")),
    )
}
fn projector(fold: &str) -> E {
    let first = call2(
        "hydra.core.lib.eithers.map",
        r("hydra.core.lib.pairs.first"),
        call2("step", r("view"), r("event")),
    );
    lam(
        &["step", "seed", "events"],
        app(
            call2(fold, lam(&["view", "event"], first), r("seed")),
            r("events"),
        ),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) code: String,
    pub(crate) per_input: u64,
}
impl Plan {
    pub(crate) fn lower(bundle: &Bundle, entry: &str) -> Option<Self> {
        let body = |k: &str| bundle.terms.get(k).map(|d| &d.body);
        let E::Apply(project, step) = body(entry)? else {
            return None;
        };
        let project = body(reference(project)?)?;
        // Match the complete expressions, including seed and argument order.
        // A shared fold alias is eligible only if its body is exactly foldl.
        fn head(mut e: &E) -> Option<&str> {
            for _ in 0..3 {
                let E::Lambda(_, next) = e else { return None };
                e = next;
            }
            for _ in 0..3 {
                let E::Apply(next, _) = e else { return None };
                e = next;
            }
            reference(e).filter(|k| !["step", "seed", "events"].contains(k))
        }
        let name = head(project)?;
        let rebuild_body = body(name)?;
        let fold = head(rebuild_body)?;
        let primitive = "hydra.core.lib.lists.foldl";
        if project != &projector(name)
            || rebuild_body != &rebuild(fold)
            || (fold != primitive && reference(body(fold)?)? != primitive)
        {
            return None;
        }
        let E::Lambda(state, y) = body(reference(step)?)? else {
            return None;
        };
        let E::Lambda(input, result) = &**y else {
            return None;
        };
        if input == state {
            return None;
        }
        let E::Right(pair) = &**result else {
            return None;
        };
        let E::Pair(value, notification) = &**pair else {
            return None;
        };
        if reference(notification)? != input {
            return None;
        }
        let mut plan = Self {
            code: String::new(),
            per_input: 1,
        };
        let v = plan.expression(value, state, input)?;
        plan.code += &format!("  %result = add i32 {v}, 0\n");
        Some(plan)
    }
    fn expression(&mut self, e: &E, state: &str, input: &str) -> Option<String> {
        match e {
            E::Ref(s) if s == state => Some("%state".into()),
            E::Ref(s) if s == input => Some("%x".into()),
            E::Lit(Value::Int32(n)) => Some(n.to_string()),
            E::Apply(left, b) => {
                let E::Apply(op, a) = &**left else {
                    return None;
                };
                let op = reference(op)?;
                if op == state || op == input {
                    return None;
                }
                let instruction = match op {
                    "hydra.core.lib.math.add" => "add",
                    "hydra.core.lib.math.sub" => "sub",
                    _ => return None,
                };
                let a = self.expression(a, state, input)?;
                let b = self.expression(b, state, input)?;
                if self.per_input > 128 {
                    return None;
                }
                let v = format!("%t{}", self.per_input);
                self.per_input += 1;
                self.code += &format!("  {v} = {instruction} i32 {a}, {b}\n");
                Some(v)
            }
            _ => None,
        }
    }
}
