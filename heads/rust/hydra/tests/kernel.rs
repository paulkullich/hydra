use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};

struct Kernel(Child);

impl Kernel {
    fn send(&mut self, msg: Value) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{msg}").unwrap();
    }
}

impl Drop for Kernel {
    fn drop(&mut self) {
        // wait closes the stdin pipe, so the kernel finishes its request loop.
        let result = self.0.wait();
        if !std::thread::panicking() {
            assert!(result.unwrap().success());
        }
    }
}

fn kernel() -> impl FnMut(Value) -> Value {
    let mut child = Kernel(
        Command::new(env!("CARGO_BIN_EXE_hydra"))
            .env_clear()
            .env("PATH", "/nonexistent")
            .arg("kernel")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut replies = BufReader::new(child.0.stdout.take().unwrap()).lines();
    move |msg| {
        child.send(msg);
        serde_json::from_str(&replies.next().unwrap().unwrap()).unwrap()
    }
}

#[test]
fn reopened_revisions_cannot_replace_checked_code() {
    let mut call = kernel();
    let open = |pin: &str, value: &str| {
        let source = format!("module sample\nterm label = \"{value}\"\n");
        json!({"op":"open","revision":pin,"parents":[],"edits":[],
               "snapshot":{"format":"hydra.source.1","sources":[source]}})
    };
    let render = |pin: &str| json!({"op":"render","revision":pin,"name":"sample.label"});
    assert!(call(open("a", "original"))["ok"].is_array());
    assert_eq!(call(render("a"))["ok"], "original");
    assert!(call(open("a", "original"))["ok"].is_array());
    assert!(call(open("a", "different"))["error"].is_string());
    let mut conflict = open("a", "seed");
    conflict["parents"] = json!(["unknown"]);
    conflict["edits"] = json!([[{"name":"sample.label","body":{"string":"edited"}}]]);
    assert!(call(conflict.clone())["error"].is_string());
    assert!(call(render("unknown"))["error"].is_string());
    conflict["parents"] = json!(["a"]);
    assert!(call(conflict)["error"].is_string());
    assert!(call(open("b", "different"))["ok"].is_array());
    assert_eq!(call(render("b"))["ok"], "different");
    assert_eq!(call(render("a"))["ok"], "original");
}

#[test]
fn repeated_evaluations_use_fresh_inputs() {
    time_session(&[16]);
}

#[test]
fn alternating_entries_use_fresh_inputs() {
    time_session(&[15, 16]);
}

fn time_session(entries: &[usize]) {
    let mut call = kernel();
    let mut source = String::from("module sample\nterm step0 : string → string = λx. x\n");
    for i in 1..=16 {
        source.push_str(&format!(
            "term step{i} : string → string = λx. step{} x\n",
            i - 1
        ));
    }
    let imported = call(json!({"op":"import","sources":[source]}));
    assert!(imported["ok"].is_object(), "{imported}");
    assert_eq!(call(json!({"op":"accept","revision":"a"}))["ok"], true);
    let started = std::time::Instant::now();
    for i in 0usize..1000 {
        let text = i.to_string();
        let name = format!("sample.step{}", entries[i % entries.len()]);
        let answer = call(json!({"op":"referenceReduce","revision":"a",
            "name":name,"args":[{"text":text}]}));
        assert_eq!(answer["ok"]["string"], text, "{answer}");
    }
    eprintln!(
        "1000 session calls to {entries:?} including IPC: {:?}",
        started.elapsed()
    );
}

#[test]
fn candidate_cannot_invalidate_an_unchanged_caller() {
    let mut call = kernel();
    let sources = [
        "module words\nterm label = \"A\"\n",
        "module view\nimport words\nterm text = words.label\n",
        "module page\nimport view\nterm render : string = view.text\n",
        "module other\nterm fixed = true\n",
    ];
    assert!(call(json!({"op":"import","sources":sources}))["ok"].is_object());
    assert_eq!(call(json!({"op":"accept","revision":"a"}))["ok"], true);
    let change = |body: Value| json!({"op":"prepare","revision":"a","changes":[{"name":"words.label","body":body}]});
    assert!(call(change(json!({"int64":"2"})))["error"].is_string());
    assert!(call(json!({"op":"accept","revision":"bad"}))["error"].is_string());
    assert_eq!(
        call(change(json!({"string":"B"})))["ok"]["modules"],
        json!(["words", "view", "page"])
    );
    assert_eq!(call(json!({"op":"accept","revision":"b"}))["ok"], true);
    for (revision, expected) in [("b", "B"), ("a", "A")] {
        assert_eq!(
            call(json!({"op":"render","revision":revision,"name":"page.render"}))["ok"],
            expected
        );
        let result = call(json!({"op":"compile","revision":revision,"name":"page.render"}));
        let terms = result["ok"]["bundle"]["terms"].as_object().unwrap();
        assert_eq!(terms.len(), 3);
        assert!(!terms.contains_key("other.fixed"));
    }
}

#[test]
fn restores_exact_sources_and_validates_before_accept() {
    let mut call = kernel();
    let src = "module sample\n# α\nterm label : string = \"one\" # keep\nterm index = 2:int64\n";
    let use_it = "module page\nimport sample as S\nterm view : string = S.label\nterm testLabel = (view, \"two\")\n";
    let initial = call(json!({"op":"import","sources":[src,use_it]}));
    assert!(initial["ok"].is_object(), "{initial}");
    assert_eq!(call(json!({"op":"accept","revision":"a"}))["ok"], true);
    let batch = json!([{"name":"sample.label","body":{"string":"two"}},{"name":"sample.index","body":{"int64":"3"}}]);
    let prepare = json!({"op":"prepare","revision":"a","changes":batch});
    for invalid in [
        json!({"boolean":true}),
        json!({"ref":"sample.missing"}),
        json!({"ref":"sample.label\nterm rogue = 3"}),
        json!({"string":"new","ref":"sample.index"}),
    ] {
        assert_eq!(
            call(prepare.clone())["ok"]["modules"],
            json!(["sample", "page"])
        );
        let rejected = call(
            json!({"op":"prepare","revision":"a","changes":[{"name":"sample.label","body":invalid}]}),
        );
        assert!(rejected["error"].is_string(), "{rejected}");
        assert!(call(json!({"op":"accept","revision":"bad"}))["error"].is_string());
    }
    let render = |pin: &str| json!({"op":"render","name":"page.view","revision":pin});
    assert!(call(prepare.clone())["ok"].is_object());
    assert_eq!(call(render("a"))["ok"], "one");
    assert_eq!(call(json!({"op":"accept","revision":"b"}))["ok"], true);
    assert_eq!(call(render("b"))["ok"], "two");
    let unit = json!({"op":"unit","module":"page","revision":"b","base":"a"});
    assert_eq!(
        call(unit.clone())["ok"]["executed"],
        json!(["page.testLabel"])
    );
    assert_eq!(call(unit)["ok"]["reused"], json!(["page.testLabel"]));
    let mut cold = kernel();
    let reopened = cold(
        json!({"op":"open","snapshot":initial["ok"]["snapshot"],"revision":"b","parents":["a"],"edits":[batch]}),
    );
    assert!(reopened["ok"].is_array(), "{reopened}");
    assert_eq!(cold(render("a"))["ok"], "one");
    assert_eq!(cold(render("b"))["ok"], "two");
    assert_eq!(
        cold(json!({"op":"export","revision":"b","module":"sample"}))["ok"],
        src.replace("one", "two").replace("2:int64", "3:int64")
    );
    assert_eq!(
        cold(json!({"op":"prepare","revision":"b","changes":batch}))["ok"]["names"],
        json!([])
    );
}
