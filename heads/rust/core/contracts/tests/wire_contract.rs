use hydra_wire::*;
use std::collections::BTreeMap;

fn package() -> Bundle {
    let value: Value = serde_json::from_str(include_str!("../fixtures/wire/values.json")).unwrap();
    Bundle {
        kernel: "0.18.2".into(),
        primitives: digest(b"math"),
        source: digest(b"example"),
        imports: BTreeMap::from([("example.dependency".into(), digest(b"inputs"))]),
        types: BTreeMap::from([("example.Row".into(), "record".into())]),
        terms: BTreeMap::from([(
            "example.row".into(),
            Definition {
                signature: "example.Row".into(),
                body: Expr::Lit(value),
            },
        )]),
    }
}
fn request() -> Request {
    let bundle = package();
    Request {
        version: 1,
        schema: SCHEMA.into(),
        codec: CODEC.into(),
        generation: 9,
        sequence: 1,
        workspace: "example".into(),
        branch: "main".into(),
        revision: "r1".into(),
        target: "arm64".into(),
        policy: "strict".into(),
        bundle_id: bundle.id(),
        op: Op::Open(Box::new(bundle)),
    }
}

#[test]
fn round_trip() {
    let req = request();
    let wire = encode(&req).unwrap();
    let again = decode(&wire).unwrap();
    assert_eq!(again, req);
    let Op::Open(b) = again.op else { panic!() };
    assert_eq!(
        serde_json::to_string(match &b.terms["example.row"].body {
            Expr::Lit(x) => x,
            _ => panic!(),
        })
        .unwrap(),
        include_str!("../fixtures/wire/values.json").trim()
    );
    assert!(!String::from_utf8_lossy(&wire).contains("TermRecord"));
}
#[test]
fn negative_controls() {
    let mut r = request();
    let original = encode(&r).unwrap();
    let mut worker = Gate::new(9);
    r.schema = "other".into();
    assert_eq!(worker.admit(&encode(&r).unwrap()), Err(Error::Schema));
    assert_eq!(Gate::new(10).admit(&original), Err(Error::Stale));
    r = request();
    if let Op::Open(b) = &mut r.op {
        b.imports.clear()
    }
    assert_eq!(worker.admit(&encode(&r).unwrap()), Err(Error::Digest));
    assert_eq!(decode(&u32::MAX.to_be_bytes()), Err(Error::TooLarge));
    assert_eq!(
        decode(&original[..original.len() - 1]),
        Err(Error::Malformed)
    );
    assert_eq!(
        worker.admit(&original),
        Ok(Admission::Start(Box::new(request())))
    );
    assert_eq!(worker.admit(&original), Err(Error::Busy));
    worker.finish(1).unwrap();
    assert_eq!(worker.admit(&original), Ok(Admission::Replay));
    r = request();
    r.branch = "different".into();
    assert_eq!(worker.admit(&encode(&r).unwrap()), Err(Error::ChangedRetry));
}
#[test]
fn value_and_work_bounds() {
    let mut r = request();
    for bad in [
        Value::Int64("9223372036854775808".into()),
        Value::Bigint("-0".into()),
        Value::Bigint("1e9".into()),
    ] {
        r.op = Op::EvaluateBatch {
            handle: 1,
            calls: vec![Call {
                entry: "x".into(),
                args: vec![bad],
                facts: vec![],
            }],
            fuel: 1,
        };
        assert_eq!(decode(&encode(&r).unwrap()), Err(Error::Value));
    }
    r.op = Op::EvaluateBatch {
        handle: 1,
        calls: vec![],
        fuel: 0,
    };
    assert_eq!(decode(&encode(&r).unwrap()), Err(Error::Limit));
}

#[test]
fn replay_is_bound_to_the_facts_and_batch_length() {
    let mut req = request();
    req.op = Op::EvaluateBatch {
        handle: 7,
        calls: vec![Call {
            entry: "example.row".into(),
            args: vec![],
            facts: vec![Value::Int32(12)],
        }],
        fuel: 200,
    };
    let mut replay = Replay {
        input_digest: digest(&encode(&req).unwrap()),
        request: req,
        engine: "fixture/1".into(),
        outcomes: vec![Outcome::Returned(Value::Unit)],
    };
    assert_eq!(replay.verify(), Ok(()));
    replay.outcomes.clear();
    assert_eq!(replay.verify(), Err(Error::Malformed));
    replay.outcomes.push(Outcome::Failed(Error::Cancelled));
    if let Op::EvaluateBatch { calls, .. } = &mut replay.request.op {
        calls[0].facts.clear()
    }
    assert_eq!(replay.verify(), Err(Error::Digest));
}
#[test]
fn old_completion_never_releases_new_credit() {
    let mut gate = Gate::new(9);
    let mut r = request();
    let old = encode(&r).unwrap();
    gate.admit(&old).unwrap();
    gate.finish(1).unwrap();
    r.sequence = 2;
    let next = encode(&r).unwrap();
    gate.admit(&next).unwrap();
    assert_eq!(gate.finish(1), Err(Error::Sequence));
    assert_eq!(gate.admit(&next), Err(Error::Busy));
    gate.finish(2).unwrap();
    assert_eq!(gate.admit(&old), Err(Error::Sequence));
}
