"""Bootstrap the Hydra Rust coder using the seed host specified by hydra.json."""

import argparse
import concurrent.futures
import contextlib
import importlib.metadata
import io
import json
import multiprocessing
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.append(str(ROOT / "heads/python/src/main/python"))
import hydra.generation as generation
import hydra.core.codegen as codegen
import hydra.core.parse.packaging as parse
from hydra.core.packaging import DefinitionType, DefinitionTerm, DefinitionPrimitive
from hydra.core.overlay.python.dsl.python import FrozenDict, Left, Right
import term_evaluator

KERNEL = ROOT / "dist/json/hydra-kernel/src"
CODER = ROOT / "packages/hydra-rust/src/main/hydra/hydra/rust"
CONFIG = json.loads((ROOT / "hydra.json").read_text())
MANIFEST = json.loads((KERNEL / "main/json/manifest.json").read_text())
OUTPUT = ROOT / "dist/rust/hydra-kernel"


def right(result):
    if isinstance(result, Left):
        raise ValueError(str(result.value)[:600])
    return result.value


def load(group):
    base = KERNEL / "main/json"
    modules = generation.read_manifest_field(base, group + "Modules")
    with contextlib.redirect_stdout(io.StringIO()):
        loaded = tuple(
            generation.load_modules_from_json(KERNEL / group / "json", modules)
        )
    names = [m.name.value for m in loaded]
    if (
        not names
        or len(names) != len(set(names))
        or names != MANIFEST[group + "Modules"]
    ):
        raise ValueError(f"{group} module identities do not match the manifest")
    return loaded


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists() or path.read_text() != text:
        path.write_text(text)


def emit(targets):
    def output(mod, defs, cx, graph):
        result = rust(mod)(defs)(cx)(graph)
        files = right(result)
        if len(files) != 1:
            raise ValueError(f"expected one output for {mod.name.value}")
        path, text = next(iter(files.items()))
        if (
            Path(path).is_absolute()
            or ".." in Path(path).parts
            or not path.endswith(".rs")
        ):
            raise ValueError(path)
        write(OUTPUT / "src" / path, text.rstrip() + "\n")
        print("generated", mod.name.value, path, flush=True)
        return Right(FrozenDict({path: mod.name.value}))

    return tuple(
        right(
            codegen.generate_source_files(
                output,
                language,
                False,
                generation.bootstrap_graph(),
                universe,
                targets,
                generation.empty_context(),
            )
        )
    )


def main():
    global universe, rust, language, OUTPUT
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--jobs", type=int, default=3)
    ap.add_argument("--tests", action="store_true")
    args = ap.parse_args()
    if args.jobs < 1:
        ap.error("--jobs must be positive")
    if importlib.metadata.version("hydra-kernel") != CONFIG["hostVersion"]:
        raise SystemExit("Install hydra-kernel==" + CONFIG["hostVersion"])
    print("seed", CONFIG["hostVersion"], "target", CONFIG["currentVersion"], flush=True)
    if args.tests:
        OUTPUT = OUTPUT.with_name("hydra-kernel-tests")
    kernel = load("main")
    print("loaded", len(kernel), flush=True)
    sources = [
        (f, (CODER / (f + ".hydra")).read_text())
        for f in ("syntax", "operators", "language", "serde", "coder")
    ]
    program = term_evaluator.Program(right(parse.parse_modules(kernel, tuple(sources))))
    language = program.get("hydra.rust.language.rustLanguage")
    rust = program.get("hydra.rust.coder.moduleToRust")
    print("coder ready", flush=True)
    universe = kernel + (load("test") if args.tests else ())
    selected = universe[len(kernel) :] if args.tests else kernel
    types = tuple(
        m
        for m in selected
        if m.definitions and all(isinstance(d, DefinitionType) for d in m.definitions)
    )
    terms = tuple(
        m for m in selected if any(isinstance(d, DefinitionTerm) for d in m.definitions)
    )
    primitives = tuple(
        m
        for m in selected
        if m.definitions
        and all(isinstance(d, DefinitionPrimitive) for d in m.definitions)
    )
    if len(types) + len(terms) + len(primitives) != len(selected):
        raise ValueError("unhandled module kind")
    if any(not m.name.value.startswith("hydra.core.lib.") for m in primitives):
        raise ValueError("unexpected primitive module")
    print("primitive libraries", len(primitives), flush=True)
    groups = [
        g for g in [types] + [terms[i :: args.jobs] for i in range(args.jobs)] if g
    ]
    print("types", len(types), "terms", len(terms), flush=True)
    if args.jobs == 1:
        files = list(map(emit, groups))
    else:
        with concurrent.futures.ProcessPoolExecutor(
            args.jobs, mp_context=multiprocessing.get_context("fork")
        ) as pool:
            files = list(pool.map(emit, groups))
    generated = {name: path for rows in files for path, name in rows}
    if len(set(generated.values())) != len(generated) or sum(map(len, files)) != len(
        generated
    ):
        raise ValueError("duplicate Rust output")
    if set(generated) != {m.name.value for m in types + terms}:
        raise ValueError("module output mismatch")
    assemble(generated, args.tests)


RUST_KEYWORDS = set(
    "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while abstract become box do final macro override priv typeof unsized virtual yield try".split()
)


def assemble(generated, tests):
    tree = {}
    for path in generated.values():
        parts = path[:-3].split("/")
        for i in range(len(parts)):
            tree.setdefault("/".join(parts[:i]), set()).add(parts[i])
    for folder, children in tree.items():
        path = OUTPUT / "src" / folder / ("mod.rs" if folder else "lib.rs")
        attrs = "" if folder else '#![allow(warnings)]\n#![recursion_limit="512"]\n'
        if tests and folder in ("hydra/core", "hydra/core/test"):
            attrs += "pub use hydra_kernel::" + folder.replace("/", "::") + "::*;\n"
        if tests and folder == "hydra/core/test":
            children.remove("test_env")
            attrs += "pub use hydra_rt::test_env;\n"
        write(
            path,
            attrs
            + "".join(
                f"pub mod {'r#' if c in RUST_KEYWORDS else ''}{c};\n"
                for c in sorted(children)
            ),
        )
    dep = 'hydra-kernel = { path = "../hydra-kernel" }' if tests else ""
    runtime = "hydra-test-rt" if tests else "hydra-rt"
    write(
        OUTPUT / "Cargo.toml",
        f'''[package]
name = "{OUTPUT.name}"
version = "{CONFIG["currentVersion"]}"
edition = "2021"
publish = false

[dependencies]
{dep}
hydra-rt = {{ package = "{runtime}", path = "../../../overlay/rust/{runtime}" }}

[workspace]
[profile.dev]
debug = 0
''',
    )
    write(
        OUTPUT / "modules.json", json.dumps(generated, sort_keys=True, indent=2) + "\n"
    )
    print(len(generated), "modules generated", flush=True)


if __name__ == "__main__":
    sys.setrecursionlimit(100000)
    main()
