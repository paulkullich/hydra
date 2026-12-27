mod support;
use hydra_eval::{Fault, Program};
use hydra_wire::{Definition, Expr as E, Value as V};
use std::collections::BTreeMap;

#[test]
fn suspension_keeps_closures_in_the_evaluator() {
    let bundle = support::checked(
        r#"module suspended
import hydra.core.lib.math
type Step = union{ask: Ask, complete: int32}
type Ask = record{value: int32, resume: int32 → Step}
term start = let offset := 2:int32 in Step{ask = Ask{value=40:int32, resume=λx. Step{complete=add x offset}}}
"#,
    );
    let p = Program::prepare(&bundle, &bundle.id()).unwrap();
    let mut usage = hydra_eval::Usage::default();
    let mut s = p.suspend("suspended.start", &mut usage).unwrap();
    let (_, tag, fields) = s.request("resume").unwrap();
    assert_eq!(tag, "ask");
    assert_eq!(fields["value"], V::Int32(40));
    let mut end = s.resume(&fields["value"]).unwrap();
    assert_eq!(
        end.finish("suspended.Step", "complete").unwrap(),
        V::Int32(42)
    );
}

#[test]
fn snapshot_budget_only_accepts_records_of_lists() {
    let b = support::checked(
        r#"module snapshots
import hydra.core.lib.lists
type Rows = record{items: list int32}
term count : Rows → int32 = λr. length (Rows/items r)
"#,
    );
    let p = Program::prepare(&b, &b.id()).unwrap();
    let run = |x| {
        p.run_snapshot(
            "snapshots.count",
            &[],
            &V::Record(
                "snapshots.Rows".into(),
                BTreeMap::from([("items".into(), x)]),
            ),
        )
    };
    assert_eq!(run(V::List(vec![V::Int32(7); 513])), Ok(V::Int32(513)));
    assert_eq!(run(V::Int32(0)), Err(Fault::Type));
    assert_eq!(
        run(V::List(vec![V::Int64("invalid".into())])),
        Err(Fault::Type)
    );
}

#[test]
fn chosen_case_only_and_shared_lets() {
    let b = support::checked(
        r#"module branches
import hydra.core.lib.math
type Flag = union{yes: unit, no: unit}
term double : int32 → int32 = λn. add n n
term shared =
  let a := double 1:int32 in
  let b := add a a in
  let c := add b b in
  let d := add c c in
  let e := add d d in
  let f := add e e in
  let g := add f f in
  let h := add g g in
  add h h
term loopForever : int32 → int32 = λn. loopForever n
term choose : Flag → int32 = λflag. case Flag flag {
  yes _ = shared,
  no _ = loopForever 0:int32}
term fallback : Flag → int32 = λflag. case Flag flag {
  yes _ = shared,
  _ = loopForever 0:int32}
"#,
    );
    let p = Program::prepare(&b, &b.id()).unwrap();
    let flag = |name: &str| V::Union("branches.Flag".into(), name.into(), Box::new(V::Unit));
    // Recomputing the lets requires over 500 evaluations even before the additions.
    for name in ["branches.choose", "branches.fallback"] {
        assert_eq!(p.run(name, &[flag("yes")], 300), Ok(V::Int32(512)));
        assert_eq!(p.run(name, &[flag("no")], 300), Err(Fault::Limit));
    }
}

#[test]
fn compare_nested_maps_inside_the_invocation() {
    let b = support::checked(
        r#"module nativeMaps
import hydra.core.lib.math
import hydra.core.lib.maps
import hydra.core.lib.equality
term a = fromList [("x", 1:int32), ("y", 2:int32)]
term b = fromList [("y", 2:int32), ("x", 1:int32)]
term same = ([a], [b])
term differentKey = (a, fromList [("x", 1:int32), ("z", 2:int32)])
term differentValue = ([a], [insert "x" 3:int32 a])
term missing = (a, delete "x" a)
term matches = equal a b
"#,
    );
    let p = Program::prepare(&b, &b.id()).unwrap();
    assert_eq!(p.check_pair("nativeMaps.same", None), Ok(true));
    for name in ["differentKey", "differentValue", "missing"] {
        assert_eq!(p.check_pair(&format!("nativeMaps.{name}"), None), Ok(false));
    }
    assert_eq!(p.check_pair("nativeMaps.a", None), Err(Fault::Type));
    assert_eq!(
        p.run("nativeMaps.a", &[], 10000),
        Ok(V::Map(vec![
            (V::Text("x".into()), V::Int32(1)),
            (V::Text("y".into()), V::Int32(2)),
        ]))
    );
    assert_eq!(p.run("nativeMaps.matches", &[], 10000), Ok(V::Bool(true)));
}

#[test]
fn adapter_keeps_indexes_but_never_closures() {
    let b = support::checked(
        r#"module adapterTest
import hydra.core.lib.math
import hydra.core.lib.maps
import hydra.core.lib.pairs
term start : map<string, int32> = hydra.core.lib.maps.empty
term put : map<string, int32> → string → either<string, (map<string, int32>, int32)> =
	λs, k. right(pair (insert k 1:int32 s) (size s))
term closure : int32 → int32 = λn. n
"#,
    );
    let p = Program::prepare(&b, &b.id()).unwrap();
    let mut state = p.adapter_start("adapterTest.start").unwrap();
    for (key, size) in [("a", 0), ("b", 1), ("a", 2)] {
        let result = p.adapter_step("adapterTest.put", &mut state, &[V::Text(key.into())]);
        assert_eq!(result, Ok(V::Right(Box::new(V::Int32(size)))));
        let saved = state.snapshot().unwrap();
        state = hydra_eval::AdapterState::restore(&saved).unwrap();
        assert_eq!(state.snapshot().unwrap(), saved);
    }
    assert!(matches!(
        p.adapter_start("adapterTest.closure"),
        Err(Fault::Type)
    ));
}

#[test]
fn checked_collections_and_optionals() {
    let b = support::checked(
        r#"module nativeCollections
import hydra.core.lib.math
import hydra.core.lib.lists
import hydra.core.lib.optionals
import hydra.core.lib.pairs
import hydra.core.lib.strings
import hydra.core.lib.maps
import hydra.core.lib.sets
term parts = hydra.core.lib.strings.splitOn "|" "red||blue"
term upper = hydra.core.lib.strings.toUpper "straße é✓"
term lower = hydra.core.lib.strings.toLower "GoAL É✓"
term noText = hydra.core.lib.strings.toUpper ""
term rebuild = hydra.core.lib.lists.foldr hydra.core.lib.lists.cons [] parts
term ending = hydra.core.lib.optionals.withDefault "missing" (hydra.core.lib.lists.last rebuild)
term absent = hydra.core.lib.optionals.withDefault "empty" (hydra.core.lib.lists.head (hydra.core.lib.lists.drop 3:int32 parts))
term row = hydra.core.lib.maps.fromList [("b", 2:int64), ("a", 3:int64)]
term firstWins = hydra.core.lib.maps.union row (hydra.core.lib.maps.fromList [("a", 4:int64)])
term cost = mul 100:int64 (hydra.core.lib.maps.findWithDefault 0:int64 "a" firstWins)
term sorted = hydra.core.lib.sets.toList (hydra.core.lib.sets.fromList [2:int32,1:int32,2:int32])
"#,
    );
    let p = Program::prepare(&b, &b.id()).unwrap();
    let run = |name| {
        p.run(&format!("nativeCollections.{name}"), &[], 10000)
            .unwrap()
    };
    assert_eq!(run("ending"), V::Text("blue".into()));
    // Hydra uses simple Unicode casing, preserving the number of scalars.
    assert_eq!(run("upper"), V::Text("STRAßE É✓".into()));
    assert_eq!(run("lower"), V::Text("goal é✓".into()));
    assert_eq!(run("noText"), V::Text(String::new()));
    assert_eq!(run("absent"), V::Text("empty".into()));
    assert_eq!(run("cost"), V::Int64("300".into()));
    assert_eq!(run("sorted"), V::List(vec![V::Int32(1), V::Int32(2)]));
}

#[test]
fn checked_signed_remainder_and_ordered_entries() {
    let b = support::checked(
        r#"module nativeIntegral
import hydra.core.lib.math
import hydra.core.lib.maps
import hydra.core.lib.optionals
term narrow : int32 → int32 → int32 = λx, y. withDefault 99:int32 (rem x y)
term wide : int64 → int64 → int64 = λx, y. withDefault 99:int64 (rem x y)
term floorMod = withDefault 99:int32 (mod -7:int32 3:int32)
term entries = hydra.core.lib.maps.toList (hydra.core.lib.maps.fromList [(10:int32, "ten"), (-2:int32, "minus"), (2:int32, "two")])
term empty : list<(string, int32)> = hydra.core.lib.maps.toList hydra.core.lib.maps.empty
"#,
    );
    let p = Program::prepare(&b, &b.id()).unwrap();
    let run = |name: &str, args: &[V]| {
        p.run(&format!("nativeIntegral.{name}"), args, 10000)
            .unwrap()
    };
    let wide = |n: i64| V::Int64(n.to_string());
    for (x, y, expected) in [(7, 3, 1), (-7, 3, -1), (7, -3, 1), (-7, -3, -1), (5, 0, 99)] {
        assert_eq!(
            run("narrow", &[V::Int32(x), V::Int32(y)]),
            V::Int32(expected)
        );
        assert_eq!(
            run("wide", &[wide(x.into()), wide(y.into())]),
            wide(expected.into())
        );
    }
    assert_eq!(run("wide", &[wide(i64::MIN), wide(-1)]), wide(0));
    assert_eq!(
        run("narrow", &[V::Int32(i32::MIN), V::Int32(-1)]),
        V::Int32(0)
    );
    assert_eq!(run("floorMod", &[]), V::Int32(2));
    let pair = |k, v: &str| V::Pair(Box::new(V::Int32(k)), Box::new(V::Text(v.into())));
    assert_eq!(
        run("entries", &[]),
        V::List(vec![pair(-2, "minus"), pair(2, "two"), pair(10, "ten")])
    );
    assert_eq!(run("empty", &[]), V::List(vec![]));
}

#[test]
fn transient_frames_and_comparisons_do_not_accumulate() {
    let b = support::checked(
        r#"module temporary
import hydra.core.lib.math
import hydra.core.lib.lists
import hydra.core.lib.equality
term copy : list<int32> → list<int32> = λxs. hydra.core.lib.lists.map (λx. let y := x in y) xs
term matchRows : list<int32> → boolean = λxs. equal (equal xs xs) (member xs [xs])
term captured = let offset := 3:int32 in let f := (λn. (λx. add n x)) offset in f 4:int32
"#,
    );
    let program = Program::prepare(&b, &b.id()).unwrap();
    let run = |entry, args: &[V]| program.run(entry, args, hydra_wire::MAX_FUEL);
    let rows = V::List(vec![V::Int32(7); 18_000]);
    assert_eq!(run("temporary.copy", std::slice::from_ref(&rows)), Ok(rows));
    let compare = |count| {
        program.measured(
            "temporary.matchRows",
            &[V::List(vec![V::Int32(7); count])],
            hydra_wire::MAX_FUEL,
        )
    };
    let (result, peak) = compare(40_000);
    assert_eq!(result, Err(Fault::Limit));
    assert_eq!(peak.limit, Some(hydra_eval::Limit::Space));
    assert!(peak.peak_bytes > hydra_wire::MAX_BYTES);
    let (result, peak) = compare(25_000);
    assert_eq!(result, Ok(V::Bool(true)));
    assert_eq!(peak.limit, None);
    assert!(peak.peak_bytes < hydra_wire::MAX_BYTES);
    let (_, spent) = program.measured("temporary.captured", &[], 1);
    assert_eq!(spent.limit, Some(hydra_eval::Limit::Fuel));
    assert_eq!(spent.fuel_used, 1);
    let nested = (0..50).fold(V::Unit, |x, _| V::Right(Box::new(x)));
    let (_, depth) = program.measured("temporary.copy", &[nested], 100);
    assert_eq!(depth.limit, Some(hydra_eval::Limit::Depth));
    assert_eq!(run("temporary.captured", &[]), Ok(V::Int32(7)));
}

fn r(s: &str) -> E {
    E::Ref(s.into())
}
fn app(a: E, b: E) -> E {
    E::Apply(Box::new(a), Box::new(b))
}
fn n(i: i32) -> E {
    E::Lit(V::Int32(i))
}
fn lam(x: &str, b: E) -> E {
    E::Lambda(x.into(), Box::new(b))
}
fn bind(x: &str, a: E, b: E) -> E {
    E::Let(BTreeMap::from([(x.into(), a)]), Box::new(b))
}
fn add(a: E, b: E) -> E {
    app(app(r("hydra.core.lib.math.add"), a), b)
}
fn choose(c: E, t: E, f: E) -> E {
    app(app(app(r("hydra.core.lib.logic.ifElse"), c), t), f)
}
#[test]
fn lexical_control_and_fuel() {
    // The native compiler pins only reachable imports. Exercise the primitives
    // used by the additional hand-built lexical cases below.
    let mut bundle = support::checked(
        "module lexicalProof\nimport hydra.core.lib.math\nimport hydra.core.lib.logic\nimport hydra.core.lib.lists\nterm shadow = let n := 4:int32 in add n 1:int32\nterm wrap64 = add 9223372036854775807:int64 1:int64\nterm branch = ifElse true (foldl add 0:int32 [1:int32]) 0:int32\n",
    );
    let looped = bind(
        "loop",
        lam("x", app(r("loop"), r("x"))),
        app(r("loop"), n(1)),
    );
    let capture = bind(
        "x",
        n(8),
        bind(
            "f",
            lam("y", add(r("x"), r("y"))),
            bind("x", n(99), app(r("f"), n(2))),
        ),
    );
    let partial = bind(
        "inc",
        app(r("hydra.core.lib.math.add"), n(1)),
        app(r("inc"), n(9)),
    );
    let recurse = bind(
        "f",
        lam(
            "p",
            choose(r("p"), app(r("f"), E::Lit(V::Bool(false))), n(10)),
        ),
        app(r("f"), E::Lit(V::Bool(true))),
    );
    // Accumulate a chain of closures and apply it after leaving foldl.
    let step = lam(
        "previous",
        lam("v", lam("z", add(r("v"), app(r("previous"), r("z"))))),
    );
    let closures = app(
        app(
            app(app(r("hydra.core.lib.lists.foldl"), step), lam("z", r("z"))),
            E::List(vec![n(2), n(3)]),
        ),
        n(5),
    );
    for (name, body) in [
        ("closures", closures),
        ("capture", capture),
        ("partial", partial),
        ("recurse", recurse),
        (
            "lazy",
            choose(E::Lit(V::Bool(false)), looped.clone(), n(10)),
        ),
        ("loop", looped),
        ("cycle", bind("bad", r("bad"), r("bad"))),
        ("wrap", add(n(i32::MAX), n(1))),
    ] {
        bundle.terms.insert(
            name.into(),
            Definition {
                signature: "int32".into(),
                body,
            },
        );
    }
    // Force 8 definitions through 160 lazy bindings, each inside the AST limit.
    let mut body = n(42);
    for layer in 0..8 {
        let name = format!("scope{layer}");
        let nested = (0..20).fold(body, |inner, _| bind("unused", r("unused"), inner));
        bundle.terms.insert(
            name.clone(),
            Definition {
                signature: "int32".into(),
                body: nested,
            },
        );
        body = r(&name);
    }
    let mut tail = r("x");
    for layer in 0..160 {
        let name = format!("tail{layer}");
        bundle.terms.insert(
            name.clone(),
            Definition {
                signature: "int32 → int32".into(),
                body: lam("x", tail),
            },
        );
        tail = app(r(&name), r("x"));
    }
    let pin = bundle.id();
    let p = Program::prepare(&bundle, &pin).unwrap();
    assert_eq!(p.run("tail159", &[V::Int32(7)], 100), Err(Fault::Limit));
    assert_eq!(p.run("tail159", &[V::Int32(7)], 2000), Ok(V::Int32(7)));
    assert_eq!(p.run("scope7", &[], 150), Err(Fault::Limit));
    assert_eq!(p.run("scope7", &[], 200), Ok(V::Int32(42)));
    for name in ["capture", "partial", "recurse", "lazy", "closures"] {
        assert_eq!(p.run(name, &[], 200), Ok(V::Int32(10)), "{name}")
    }
    assert_eq!(p.run("lexicalProof.shadow", &[], 200), Ok(V::Int32(5)));
    assert_eq!(p.run("wrap", &[], 200), Ok(V::Int32(i32::MIN)));
    assert_eq!(
        p.run("lexicalProof.wrap64", &[], 200),
        Ok(V::Int64(i64::MIN.to_string()))
    );
    assert_eq!(p.run("loop", &[], 10), Err(Fault::Limit));
    assert_eq!(p.run("loop", &[], 50000), Err(Fault::Limit));
    assert_eq!(p.run("cycle", &[], 500), Err(Fault::Cycle));
    assert_eq!(p.run("capture", &[], 200), Ok(V::Int32(10)));
    bundle.terms.get_mut("lazy").unwrap().body =
        choose(E::Lit(V::Bool(true)), n(1), r("forbidden.io"));
    assert!(matches!(Program::prepare(&bundle, &pin), Err(Fault::Pin)));
    assert!(matches!(
        Program::prepare(&bundle, &bundle.id()),
        Err(Fault::Unsupported(_))
    ));
}
