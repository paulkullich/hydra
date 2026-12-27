# Rust host for Hydra

The standalone CLI and embeddable interpreter implement a subset of Hydra.
The [conformance runner](conformance/src/main.rs) builds the canonical kernel
as a separate Rust target and checks the interpreter and LLVM on shared
arithmetic examples. The CLI can build without generating the kernel.

Run these commands from the Hydra repository root with a Rust 2024 toolchain.

```sh
cargo run --locked --manifest-path heads/rust/Cargo.toml -- repl
cargo test --locked --manifest-path heads/rust/Cargo.toml --workspace
```

The [CLI and library](hydra/README.md) use the interpreter. Embedders can
supply a module resolver and handle effects outside the evaluator. The
[frontend](core/frontend/src/lib.rs) lowers source to [checked bundles](core/contracts/src/lib.rs).
The [evaluator](core/eval/src/lib.rs) verifies the bundle pin before execution.
The optional [native backend](core/native/src/lib.rs) compiles eligible integer
operations through Clang. Running its LLVM tests requires Clang on PATH.

The wire identifiers `forge.checked.1` and `forge.json.1` preserve compatibility
with existing clients. Application services, storage adapters, project-specific
tests and process supervision belong to the embedding application.

## Regenerate the kernel and run the shared tests

From the repository root with Clang, Rust and a Python 3.13 virtual environment,
install the seed pinned by [hydra.json](../../hydra.json) and run the check.

```sh
python3 -m pip install "hydra-kernel==$(python3 -c 'import json; print(json.load(open("hydra.json"))["hostVersion"])')"
bin/sync-rust.sh --jobs 4
```

[generate.py](bin/generate.py) uses the seed to evaluate the
[Hydra Rust coder](../../packages/hydra-rust/src/main/hydra/hydra/rust/coder.hydra)
against the canonical kernel and test modules in `dist/json/hydra-kernel`.
It writes two disposable crates under `dist/rust`. Put handwritten primitives
in [hydra-rt](../../overlay/rust/hydra-rt), test effects in
[hydra-test-rt](../../overlay/rust/hydra-test-rt), and acceleration in
[core/native](core/native). Regeneration leaves those directories intact.
The resulting Rust programs run without Python or Haskell.

[verify.py](bin/verify.py) tests the runtime primitives, host workspace and
generated kernel, then writes a Python-to-Rust bootstrap matrix result under
`heads/rust/target/bootstrap-matrix`. A kernel version change requires review
of the test counts. [parity.rs](conformance/src/parity.rs) checks the generated
parser against the host frontend and compares actual int64 addition,
subtraction and multiplication examples with both execution engines. Each
accelerated example must execute native code. The full shared suite exercises
the generated target. Its results do not establish full CLI or LLVM coverage.

## Optional native execution

An embedder can call [Host::warm_scalar_cached](core/native/src/lib.rs#L268)
before serving inputs. It prepares up to 64 eligible unary integer functions
per checked bundle. The [lowerer](core/native/src/lower.rs#L7) recognises
bounded arithmetic, absolute value and a specific integer power recurrence.
The selection uses descending static fuel estimates with ties broken by
qualified name. It performs no runtime sampling or background compilation.
The [compiler](core/native/src/cpu.rs#L20) links the distinct cache misses in
one Clang invocation. Each compiled function retains the shared library.
A compiler failure aborts warmup. An empty candidate set is valid.

Use `warmed_names()` for the selected functions. The warmup return value is
the first prepared name. `run_warmed` counts actual native calls across the
whole evaluation. `accelerated` also returns the first function actually used
and rejects an evaluation with no native calls. Unselected calls continue
through the interpreter. Direct LLVM requests remain explicit.

[Scalar slots](core/eval/src/lib.rs#L92) belong to one prepared program. Only
global closures use them. Each call keeps its own fuel charge, including when
two definitions share machine code. Argument and branch evaluation order stay
in the evaluator. Arithmetic uses wrapping integers throughout. The reference
interpreter remains independent of the warmed functions.

Run this [release probe](core/native/tests/kernels.rs) from `heads/rust` to
check results against the interpreter and time repeated evaluations. It prints
warmup separately and reports per-input averages for 100 batches of 256 inputs
after three untimed batches.

```sh
cargo test --release --locked -p hydra-native --test kernels -- --ignored --nocapture
```
