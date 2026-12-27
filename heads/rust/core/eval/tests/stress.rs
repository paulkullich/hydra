//! Offline evaluator stress cases. Run the RSS test alone in a release build.
mod support;
use hydra_eval::{Fault, Limit, Program};
use hydra_wire::{Bundle, Definition, Expr, MAX_BYTES, MAX_FUEL, Value};
use std::process::Command;

fn fixture() -> Bundle {
    support::checked(
        r#"module stress
import hydra.core.lib.math
import hydra.core.lib.lists
term bump : int32 → int32 = λx. add x 1:int32
term captures : list<int32> → list<int32> = λxs.
    let fs := hydra.core.lib.lists.map (λx. (λn. add x n)) xs
    in hydra.core.lib.lists.map (λf. f 1:int32) fs
term total : list<int32> → int32 = λxs. foldl add 0:int32 xs
term identity : ∀a. a → a = λx. x
"#,
    )
}

fn healthy(program: &Program) {
    assert_eq!(
        program.run("stress.bump", &[Value::Int32(41)], 100),
        Ok(Value::Int32(42))
    );
}

fn expect_limit(p: &Program, entry: &str, args: &[Value], fuel: u64, limit: Limit) {
    let (answer, usage) = p.measured(entry, args, fuel);
    assert_eq!(answer, Err(Fault::Limit));
    assert_eq!(usage.limit, Some(limit));
    healthy(p);
}

// Build shallow portable definitions. The stack pressure comes from calls,
// independent of source parsing and the wire expression depth limit.
fn chain(b: &mut Bundle, tag: &str, count: usize, tail: bool) -> String {
    let mut previous = "stress.bump".to_string();
    for n in 0..count {
        let apply = |name, arg| Expr::Apply(Box::new(Expr::Ref(name)), Box::new(arg));
        let call = apply(previous, Expr::Ref("x".into()));
        let body = if tail {
            call
        } else {
            apply("stress.bump".into(), call)
        };
        previous = format!("stress.{tag}{n}");
        b.terms.insert(
            previous.clone(),
            Definition {
                signature: "int32 → int32".into(),
                body: Expr::Lambda("x".into(), Box::new(body)),
            },
        );
    }
    previous
}

#[test]
fn deep_calls_and_values() {
    let mut b = fixture();
    let tail = chain(&mut b, "tail", 4096, true);
    let deep = chain(&mut b, "nested", 512, false);
    let program = Program::prepare(&b, &b.id()).unwrap();
    let input = [Value::Int32(5)];
    let (answer, usage) = program.measured(&tail, &input, MAX_FUEL);
    assert_eq!(answer, Ok(Value::Int32(6)));
    eprintln!("4096 tail calls: {usage:?}");
    assert!(
        usage.peak_bytes < 2048,
        "retained tail arguments: {usage:?}"
    );
    expect_limit(&program, &tail, &input, 2000, Limit::Fuel);
    expect_limit(&program, &deep, &input, MAX_FUEL, Limit::Depth);
    let mut value = Value::Int32(1);
    for _ in 1..48 {
        value = Value::Right(Box::new(value));
    }
    let run = |x: &Value| program.run("stress.identity", std::slice::from_ref(x), MAX_FUEL);
    assert_eq!(run(&value), Ok(value.clone()));
    let beyond = Value::Right(Box::new(value));
    expect_limit(
        &program,
        "stress.identity",
        &[beyond],
        MAX_FUEL,
        Limit::Depth,
    );
}

#[test]
fn repeated_records_keep_their_fields_in_one_checked_layout() {
    let b = support::checked(
        r#"module packed
import hydra.core.lib.lists as L
import hydra.core.lib.math
import hydra.core.lib.equality
type Row = record { z: int32, a: int32 }
term row = λx. record(Row){z = add x 1:int32, a = x}
term same = λr. equal (row 7:int32) r
term total : list<int32> → int32 = λxs.
    L.foldl (λs, r. add s (sub (project(Row){z} r) (project(Row){a} r))) 0:int32 (L.map row xs)
"#,
    );
    let program = Program::prepare(&b, &b.id()).unwrap();
    let row = Value::Record(
        "packed.Row".into(),
        [("a".into(), Value::Int32(7)), ("z".into(), Value::Int32(8))].into(),
    );
    assert_eq!(
        program.run("packed.row", &[Value::Int32(7)], MAX_FUEL),
        Ok(row.clone())
    );
    assert_eq!(
        program.run("packed.same", &[row], MAX_FUEL),
        Ok(Value::Bool(true))
    );
    let rows = Value::List((0..20_000).map(Value::Int32).collect());
    let (answer, usage) = program.measured("packed.total", &[rows], MAX_FUEL);
    assert_eq!(answer, Ok(Value::Int32(20_000)), "{usage:?}");
}

#[test]
fn keyed_state_stays_inside_the_evaluator() {
    let b = support::checked(
        r#"module keyed
import hydra.core.lib.maps
term put : map<int32, int32> → int32 → either<string, map<int32, int32>> =
    λs, value. right(insert 7:int32 value s)
term read : map<int32, int32> → optional<int32> = λs. lookup 7:int32 s
"#,
    );
    let p = Program::prepare(&b, &b.id()).unwrap();
    for width in [16, 1024] {
        let mut wire = Value::Map(
            (0..width)
                .map(|i| (Value::Int32(i), Value::Int32(i)))
                .collect(),
        );
        let mut state = hydra_eval::AdapterState::restore(&wire).unwrap();
        let expected = |i| {
            Value::Union(
                "hydra.optional".into(),
                "given".into(),
                Box::new(Value::Int32(i)),
            )
        };
        let start = std::time::Instant::now();
        for i in 0..128 {
            let updated = p
                .run("keyed.put", &[wire.clone(), Value::Int32(i)], MAX_FUEL)
                .unwrap();
            let Value::Right(next) = updated else {
                panic!("refused update")
            };
            wire = *next;
            assert_eq!(
                p.run("keyed.read", &[wire.clone()], MAX_FUEL),
                Ok(expected(i))
            );
        }
        let copied = start.elapsed();
        let start = std::time::Instant::now();
        for i in 0..128 {
            state = p
                .state_fold("keyed.put", &[], &state, &[Value::Int32(i)])
                .unwrap();
            assert_eq!(
                p.state_query("keyed.read", &state, &[], None),
                Ok(expected(i))
            );
        }
        eprintln!(
            "128 updates and reads, {width} keys: copied {copied:?}, retained {:?}",
            start.elapsed()
        );
        assert_eq!(state.snapshot().unwrap(), wire);
    }
}

#[test]
fn retained_closures_and_wide_inputs() {
    let b = fixture();
    let p = Program::prepare(&b, &b.id()).unwrap();
    let xs = Value::List((0..4096).map(Value::Int32).collect());
    let expected = Value::List((1..=4096).map(Value::Int32).collect());
    assert_eq!(p.run("stress.captures", &[xs], MAX_FUEL), Ok(expected));
    let oversized = Value::Text("x".repeat(MAX_BYTES));
    expect_limit(&p, "stress.identity", &[oversized], MAX_FUEL, Limit::Space);
    let fanout = Value::List(vec![Value::Int32(1); 120_000]);
    expect_limit(&p, "stress.total", &[fanout], MAX_FUEL, Limit::Space);
    let args = vec![Value::Unit; hydra_wire::MAX_CALLS + 1];
    expect_limit(&p, "stress.bump", &args, MAX_FUEL, Limit::Arguments);
}

#[test]
fn only_explicit_table_folds_receive_bounded_batch_space() {
    use hydra_eval::{AdapterState, FoldInput, Usage};
    let b = support::checked(
        r#"module batch
import hydra.core.lib.lists
term count : int32 → list<list<string>> → either<string, int32> =
    λs, rows. right(length rows)
"#,
    );
    let p = Program::prepare(&b, &b.id()).unwrap();
    let state = AdapterState::restore(&Value::Int32(0)).unwrap();
    let mut usage = Usage::default();
    let rows = [Value::List(vec![
        Value::List(vec![Value::Text(
            "x".repeat(8192)
        )]);
        600
    ])];
    let mut fold = |input| p.measured_fold("batch.count", &[], &state, input, None, &mut usage);
    assert!(matches!(fold(FoldInput::Call(&rows)), Err(Fault::Limit)));
    let next = fold(FoldInput::Table(&rows)).unwrap().unwrap();
    assert_eq!(next.snapshot().unwrap(), Value::Int32(600));
    assert!(usage.peak_bytes > MAX_BYTES && usage.peak_bytes <= 2 * MAX_BYTES);
    let oversized = [Value::List(vec![Value::List(vec![Value::Text(
        "x".repeat(MAX_BYTES),
    )])])];
    assert!(matches!(
        p.measured_fold(
            "batch.count",
            &[],
            &state,
            FoldInput::Table(&oversized),
            None,
            &mut usage
        ),
        Err(Fault::Limit)
    ));
    assert_eq!(usage.limit, Some(Limit::Space));
    assert_eq!(state.snapshot().unwrap(), Value::Int32(0));
}

#[test]
fn local_tables_have_a_bounded_budget_and_leave_scalar_calls_unchanged() {
    let b = support::checked(
        r#"module batch
import hydra.core.lib.lists
term count : list<list<list<string>>> → int32 = λtables. length (concat tables)
"#,
    );
    let p = Program::prepare(&b, &b.id()).unwrap();
    let table = Value::List(vec![Value::List(vec![Value::Text("1".into()); 4]); 24000]);
    let tables = Value::List(vec![table]);
    assert_eq!(
        p.run("batch.count", std::slice::from_ref(&tables), MAX_FUEL),
        Err(Fault::Limit)
    );
    let read = |x: &Value| p.run_tables("batch.count", &[], x, None);
    assert_eq!(read(&tables), Ok(Value::Int32(24000)));
    assert_eq!(read(&Value::List(vec![Value::Unit])), Err(Fault::Type));
    let row = Value::List(vec![Value::Text("x".repeat(MAX_BYTES))]);
    assert_eq!(
        read(&Value::List(vec![Value::List(vec![row])])),
        Err(Fault::Limit)
    );
    assert_eq!(p.run("batch.count", &[tables], MAX_FUEL), Err(Fault::Limit));
}

fn rss_kib() -> usize {
    let report = Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    assert!(report.status.success());
    std::str::from_utf8(&report.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

#[test]
#[ignore = "run in a dedicated process with ps available"]
fn steady_state() {
    let b = fixture();
    let p = Program::prepare(&b, &b.id()).unwrap();
    let args = [Value::List(vec![Value::Int32(1); 128])];
    let expected = Value::List(vec![Value::Int32(2); 128]);
    let batch = |count| {
        let mut peak = 0;
        for _ in 0..count {
            let (answer, usage) = p.measured("stress.captures", &args, MAX_FUEL);
            assert_eq!(answer.as_ref(), Ok(&expected));
            peak = peak.max(usage.peak_bytes);
            expect_limit(&p, "stress.total", &args, 256, Limit::Fuel);
            assert_eq!(
                p.run("stress.total", &args, MAX_FUEL),
                Ok(Value::Int32(128))
            );
        }
        (peak, rss_kib())
    };
    let warm = batch(1000);
    let middle = batch(10_000);
    let finish = batch(10_000);
    println!("(peak bytes, RSS KiB) warm={warm:?} middle={middle:?} finish={finish:?}");
    assert_eq!(warm.0, middle.0);
    assert_eq!(warm.0, finish.0);
    assert!(finish.1.max(middle.1) <= warm.1 + 16 * 1024);
}
