# Standalone Hydra

## Interactive Hydra

The standalone CLI uses the standard console. An embedding application can
extend its commands with [interact_with](src/repl/mod.rs#L87) while sharing
the editor, multiline input and piped error handling.

From the Hydra repository root, build the standalone CLI once and start a session.

```sh
cargo build --locked --manifest-path heads/rust/Cargo.toml
heads/rust/target/debug/hydra repl
```

Paste an expression or definition at the prompt. A terminal with bracketed paste
accepts a multiline expression or several declarations in one paste. In other
terminals and scripts, put `:{` and `:}` on separate lines around a block.

```text
hydra> term twice = λn. mul n 2
twice : int32 → int32
hydra> twice 21
42
hydra> :type twice
int32 → int32
```

`:load sample as D` reads `sample.hydra` from the current directory. `:imports` lists imports.
`:browse` shows local signatures and `:browse D` shows the loaded module.
`:let x = 7` defines or replaces a binding and rechecks its callers. `:reload`
rereads imported modules and rechecks local definitions. A failed check leaves
the last accepted definitions available. `:time EXPR` includes checking and
rendering. Repeating an expression reuses its prepared code and evaluates it again.

Tab completes commands and visible names. Up recalls input from this session.
Ctrl-C cancels pending input. `:reset` clears the workspace, `:quit` or Ctrl-D
exits, and `:help` lists commands. Piped input omits prompts and returns a
nonzero status if any input fails.

The [REPL](src/repl/mod.rs) uses the [shared kernel](src/kernel.rs) and the
pure Rust evaluator. It runs no application services, persists no input history
and writes no workspace files.

## Plain modules

Run from the directory containing the module and its imports. These commands
use the [standalone fixture](tests/fixtures/sample.hydra) without a manifest.

```sh
bin="$PWD/heads/rust/target/debug/hydra"
cd heads/rust/hydra/tests/fixtures
"$bin" run sample
"$bin" test sample
"$bin" repl sample
```

The [entry point](src/main.rs) also accepts `hydra kernel` for in-memory
language requests. Embedders supply their own package resolver to the
[interactive session](src/repl/session.rs).
