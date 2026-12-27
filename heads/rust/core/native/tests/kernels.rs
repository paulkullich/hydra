//! Run with cargo test --release -p hydra-native --test kernels -- --ignored --nocapture
use hydra_native::{Engine, Host};
use hydra_wire::{MAX_FUEL, Value};
use std::time::Instant;

fn fixture() -> Host {
    let source = r#"module bench
import hydra.core.lib.math
term aCold : int64 → int64 = λx. add x 1:int64
term zScale : int64 → int64 = λx. add (mul x 17:int64) 3:int64
term work : int64 → int64 = λx. zScale (zScale (zScale (zScale (aCold x))))"#;
    let bundle = hydra_frontend::compile(&[source.into()], "bench.work", &[]).unwrap();
    let id = bundle.id();
    Host::prepare(bundle, &id).unwrap()
}

#[test]
#[ignore = "release timing probe, requires clang"]
fn mixed_calls() {
    let mut host = fixture();
    let start = Instant::now();
    let selected = host.warm_scalar().unwrap();
    eprintln!("warm {:?}, first {selected:?}", start.elapsed());
    for name in ["bench.aCold", "bench.zScale", "bench.work"] {
        let samples: Vec<_> = (-128..128).map(|x| [Value::Int64(x.to_string())]).collect();
        let expected: Vec<_> = samples
            .iter()
            .map(|a| host.run(Engine::Rust, name, a, MAX_FUEL).unwrap())
            .collect();
        let mut hits = 0;
        for (args, value) in samples.iter().zip(&expected) {
            let (actual, count) = host.run_warmed(name, args, MAX_FUEL).unwrap();
            assert_eq!(&actual, value);
            hits += count;
        }
        let mut timings = Vec::new();
        for round in 0..103 {
            let start = Instant::now();
            for args in &samples {
                std::hint::black_box(host.run_warmed(name, args, MAX_FUEL).unwrap());
            }
            if round >= 3 {
                timings.push(start.elapsed().as_nanos() / samples.len() as u128);
            }
        }
        timings.sort_unstable();
        eprintln!(
            "{name} native calls/input {} median/p95/p99 ns {}/{}/{} digest {}",
            hits / samples.len(),
            timings[49],
            timings[94],
            timings[98],
            hydra_wire::digest(&serde_json::to_vec(&expected).unwrap())
        );
    }
}

#[test]
fn warmup_accelerates_both_helpers_once_and_preserves_the_reference() {
    let mut host = fixture();
    let mut cache = hydra_native::ScalarCache::default();
    host.warm_scalar_cached(&mut cache).unwrap();
    assert_eq!(
        host.warmed_names().collect::<Vec<_>>(),
        ["bench.zScale", "bench.aCold"]
    );
    assert_eq!(host.builds(), 1);
    for x in [i64::MIN, -1, 0, 1, 123, i64::MAX] {
        let args = [Value::Int64(x.to_string())];
        let expected = host
            .run(Engine::Rust, "bench.work", &args, MAX_FUEL)
            .unwrap();
        let (answer, first, hits) = host.accelerated("bench.work", &args, MAX_FUEL).unwrap();
        assert_eq!((answer, first.as_str(), hits), (expected, "bench.aCold", 5));
        let direct = host
            .run(Engine::Llvm, "bench.zScale", &args, MAX_FUEL)
            .unwrap();
        assert_eq!(
            host.run_warmed("bench.zScale", &args, MAX_FUEL),
            Ok((direct, 1))
        );
    }
    assert_eq!(host.builds(), 1);
    let args = [Value::Int64("1".into())];
    assert_eq!(
        host.run_warmed("bench.work", &args, 12),
        Err(hydra_wire::Error::Limit)
    );
    let mut other = fixture();
    other.warm_scalar_cached(&mut cache).unwrap();
    assert_eq!(other.builds(), 0);
    drop(host);
    drop(cache);
    assert_eq!(
        other.run_warmed("bench.work", &args, MAX_FUEL).unwrap().1,
        5
    );
}

#[test]
fn slots_are_private_to_one_prepared_program() {
    let src = "module m import hydra.core.lib.math term f : int64 → int64 = λx. add x 1:int64";
    let b = hydra_frontend::compile(&[src.into()], "m.f", &[]).unwrap();
    let first = hydra_eval::Program::prepare(&b, &b.id()).unwrap();
    let other = hydra_eval::Program::prepare(&b, &b.id()).unwrap();
    let slots = first.scalar_slots([("m.f", 1)]).unwrap();
    let wrong = hydra_eval::Kernels::Batch(&slots, &|_, _| panic!("foreign kernel"));
    assert_eq!(
        other.run_with_kernels("m.f", &[Value::Int64("2".into())], MAX_FUEL, Some(wrong)),
        Err(hydra_eval::Fault::Pin)
    );
}

#[test]
fn bounded_selection_and_fallback() {
    let mut source = String::from("module m import hydra.core.lib.math\n");
    for i in 0..65 {
        source.push_str(&format!(
            "term f{i:02} : int64 → int64 = λx. add x 1:int64\n"
        ));
    }
    source.push_str("term z : int64 → int64 = λx. mul (add x 1:int64) 2:int64\n");
    let names: Vec<_> = (0..65).map(|i| format!("m.f{i:02}")).collect();
    let b = hydra_frontend::compile(&[source], "m.z", &names).unwrap();
    let id = b.id();
    let mut host = Host::prepare(b, &id).unwrap();
    assert_eq!(host.warm_scalar().unwrap().as_deref(), Some("m.z"));
    assert_eq!(host.warmed_names().count(), 64);
    let args = [Value::Int64("7".into())];
    assert_eq!(
        host.run_warmed("m.f64", &args, MAX_FUEL),
        Ok((Value::Int64("8".into()), 0))
    );
    assert_eq!(
        host.run_warmed("m.z", &args, MAX_FUEL),
        Ok((Value::Int64("16".into()), 1))
    );
    assert_eq!(host.builds(), 1);
}
