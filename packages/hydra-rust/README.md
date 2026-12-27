# hydra-rust

The Hydra Rust coder.

`packages/hydra-rust/` contains the **coder**: the Hydra modules that
translate kernel modules to Rust source. The [Rust host](../../heads/rust)
includes a Python-to-Rust bootstrap check for the kernel and shared tests.
Run `bin/sync-rust.sh` from the repository root as described in the host README.
The handwritten primitive implementations live in [hydra-rt](../../overlay/rust/hydra-rt).

## Layout

```
packages/hydra-rust/      # this package — DSL sources for the Rust coder
  src/main/hydra/hydra/rust/   # Hydra sources used by the Rust bootstrap
  src/main/haskell/Hydra/Sources/Rust/   # DSL for the Haskell package pipeline
    Coder.hs       # translation from Hydra modules to Rust source
    Language.hs    # Rust language constraints (supported features)
    Operators.hs   # Rust operator model
    Serde.hs       # Rust-side serialization support
    Syntax.hs      # Rust syntax model
```

## See also

- **[`hydra-kernel` README](https://github.com/CategoricalData/hydra/blob/main/packages/hydra-kernel/README.md)**
  — the core types this coder consumes.
- **[`docs/nongc-memory-discipline.md`](https://github.com/CategoricalData/hydra/blob/main/docs/nongc-memory-discipline.md)**
  — memory-management verdict for non-GC hosts, including Rust's `Box`-based
  ownership model (POC-confirmed).
- **[`poc/rust-nongc/`](https://github.com/CategoricalData/hydra/tree/main/poc/rust-nongc)**
  — the standalone proof-of-concept crate backing that verdict.
- **Issue [#382](https://github.com/CategoricalData/hydra/issues/382)** —
  this package split.
