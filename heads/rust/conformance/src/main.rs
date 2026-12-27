mod arithmetic;
mod collections;
mod environment;
mod parity;
mod primitives;
use hydra_kernel::hydra::core::testing::{TestCase, TestGroup};
use hydra_kernel_tests::hydra::core::test::test_suite;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    time::Instant,
};

#[derive(Default)]
struct Counts {
    passed: usize,
    failed: usize,
    skipped: usize,
}

fn walk(group: &TestGroup, parent: &str, counts: &mut Counts) {
    let path = format!("{parent}/{}", group.name);
    for case in &group.cases {
        if case.tags.iter().any(|t| t.0.as_str() == "disabled") {
            counts.skipped += 1;
            continue;
        }
        let outcome = catch_unwind(AssertUnwindSafe(|| match &case.case {
            TestCase::Universal(t) => (t.actual.call(()), t.expected.call(())),
            TestCase::Effectful(t) => {
                hydra_test_rt::lib::files::prepare();
                (t.actual.call(()).call(()), t.expected.call(()))
            }
        }));
        match outcome {
            Ok((got, want)) if got == want => {
                counts.passed += 1;
                continue;
            }
            Ok((got, want)) => eprintln!(
                "FAIL {path}/{} expected {:.140?}, got {:.140?}",
                case.name, want, got
            ),
            Err(_) => eprintln!("PANIC {path}/{}", case.name),
        }
        counts.failed += 1;
    }
    for subgroup in &group.subgroups {
        walk(subgroup, &path, counts);
    }
}

fn run() -> bool {
    let start = Instant::now();
    let math = environment::install();
    let suite = test_suite::all_tests();
    let mut counts = Counts::default();
    walk(&suite, "", &mut counts);
    let comparisons = parity::verify(math);
    let result = serde_json::json!({"summary":{
        "totalPassed":counts.passed,"totalFailed":counts.failed,
        "totalSkipped":counts.skipped,"totalTimeMs":start.elapsed().as_millis(),
        "nativeComparisons":comparisons
    }});
    println!("{result}");
    counts.failed == 0 && counts.passed > 0
}
fn main() {
    let passed = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(run)
        .unwrap()
        .join()
        .unwrap();
    if !passed {
        std::process::exit(1)
    }
}
