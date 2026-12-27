use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_hydra"))
        .args(args)
        .current_dir("tests/fixtures")
        .env_clear()
        .env("PATH", "/nonexistent")
        .output()
        .unwrap()
}

#[test]
fn local_module_needs_no_manifest_or_runtime() {
    for (command, expected) in [("run", "42"), ("test", "1 passed")] {
        let out = run(&[command, "sample"]);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), expected);
    }
}

#[test]
fn application_commands_are_outside_the_language_cli() {
    for args in [
        ["offer", "extra"],
        ["run", "../sample"],
        ["setup", "sample"],
        ["build", "selector.json"],
    ] {
        assert!(!run(&args).status.success());
    }
    assert!(!run(&["offer"]).status.success());
}
