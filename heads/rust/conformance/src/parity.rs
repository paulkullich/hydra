//! Exercise both execution engines on the *actual* i64 calls seen by the common suite.
use hydra_kernel::hydra::core::{
    model::{IntegerValue, Literal, Term},
    packaging::{Definition, Module},
    parse::packaging::parse_modules,
};
use hydra_native::{Engine, Host};
use hydra_rt::list;
use hydra_wire::Expr;
use hydra_wire::{MAX_FUEL, Value};
use std::cell::RefCell;

// Only the shapes in the i64 probe are admitted across this boundary.
fn lower(term: &Term) -> Expr {
    match term {
        Term::Variable(n) => Expr::Ref(n.0.to_string()),
        Term::Application(a) => {
            Expr::Apply(Box::new(lower(&a.function)), Box::new(lower(&a.argument)))
        }
        Term::Lambda(l) => Expr::Lambda(l.parameter.0.to_string(), Box::new(lower(&l.body))),
        Term::Literal(Literal::Integer(IntegerValue::Int64(v))) => {
            Expr::Lit(Value::Int64(v.to_string()))
        }
        Term::Annotated(a) => lower(&a.body),
        other => panic!("unexpected arithmetic term: {other:?}"),
    }
}
thread_local! {static CASES:RefCell<Vec<(&'static str,i64,i64)>>=const{RefCell::new(Vec::new())};}

pub fn check(op: &str, x: i64, y: i64) {
    let key = match op {
        "add" => "add",
        "sub" => "sub",
        "mul" => "mul",
        _ => unreachable!(),
    };
    CASES.with(|calls| calls.borrow_mut().push((key, x, y)));
}
pub fn verify(math: Module) -> usize {
    let calls = CASES.with(|cases| cases.take());
    for op in ["add", "sub", "mul"] {
        assert!(
            calls.iter().any(|c| c.0 == op),
            "no official cases for {op}"
        );
    }
    for chunk in calls.chunks(64) {
        let mut source = "module parity\nimport hydra.core.lib.math\n".to_owned();
        for (i, (op, _, y)) in chunk.iter().enumerate() {
            source.push_str(&format!(
                "term f{i} : int64 → int64 = λx. {op} x ({y}:int64)\n"
            ));
        }
        let related = (1..chunk.len())
            .map(|i| format!("parity.f{i}"))
            .collect::<Vec<_>>();
        let parsed = Result::from(parse_modules(
            list([math.clone()]),
            list([("parity.hydra".into(), source.clone().into())]),
        ))
        .expect("generated Hydra parser");
        let bundle = hydra_frontend::compile(&[source], "parity.f0", &related).unwrap();
        assert_eq!(parsed.len(), 1);
        let defs = &parsed.first().unwrap().definitions;
        assert_eq!(defs.len(), chunk.len());
        for def in defs {
            let Definition::Term(d) = def else {
                panic!("expected scalar function")
            };
            assert_eq!(
                lower(&d.body),
                bundle.terms[d.name.0.as_str()].body,
                "parser mismatch for {}",
                d.name.0
            );
        }
        let pin = bundle.id();
        let mut host = Host::prepare(bundle, &pin).unwrap();
        host.warm_scalar().unwrap();
        for (i, &(op, x, y)) in chunk.iter().enumerate() {
            let name = format!("parity.f{i}");
            let args = [Value::Int64(x.to_string())];
            let expected = Value::Int64(
                match op {
                    "add" => hydra_rt::lib::math::add(x, y),
                    "sub" => hydra_rt::lib::math::sub(x, y),
                    "mul" => hydra_rt::lib::math::mul(x, y),
                    _ => unreachable!(),
                }
                .to_string(),
            );
            assert_eq!(
                host.run(Engine::Rust, &name, &args, MAX_FUEL).unwrap(),
                expected
            );
            let (value, hits) = host.run_warmed(&name, &args, MAX_FUEL).unwrap();
            assert_eq!(hits, 1, "{name} silently fell back");
            assert_eq!(value, expected, "{op} {x} {y}");
        }
    }
    calls.len()
}
