"""Produce a Python-to-Rust result in the bootstrap matrix's run directory format."""

import argparse
import datetime
import json
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[3]
RUN = ROOT / "heads/rust/target/bootstrap-matrix"
CELL = RUN / "python-to-rust.json"


def write(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def cargo(action, manifest, *args, capture=False):
    return subprocess.run(
        ["cargo", action, "--locked", "--manifest-path", manifest, *args],
        cwd=ROOT,
        check=True,
        text=True,
        stdout=subprocess.PIPE if capture else None,
    )


def generate(jobs, tests):
    start = time.monotonic()
    args = ["--tests"] if tests else []
    subprocess.run(
        [
            sys.executable,
            "-B",
            str(Path(__file__).with_name("generate.py")),
            "--jobs",
            str(jobs),
            *args,
        ],
        check=True,
        cwd=ROOT,
    )
    package = "hydra-kernel-tests" if tests else "hydra-kernel"
    files = json.loads((ROOT / "dist/rust" / package / "modules.json").read_text())
    return {"fileCount": len(files), "timeSeconds": round(time.monotonic() - start, 3)}


def validate(summary, target):
    # Review the official suite and native coverage deliberately on kernel upgrades.
    baseline = {"0.19.0": (4156, 17)}
    if target not in baseline:
        raise SystemExit(f"Review the Rust conformance baseline for Hydra {target}")
    cases, native = baseline[target]
    if (
        summary["totalPassed"] < cases
        or summary["totalSkipped"]
        or summary["totalFailed"]
        or summary["nativeComparisons"] < native
    ):
        raise SystemExit(f"Rust conformance regression: {summary}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jobs", type=int, default=3)
    args = parser.parse_args()
    RUN.mkdir(parents=True, exist_ok=True)
    result = {"status": "fail", "generation": {}}
    write(CELL, result)
    rev = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
    ).strip()
    diff = subprocess.run(["git", "diff", "--quiet", "HEAD"], cwd=ROOT)
    if diff.returncode == 1:
        rev += "-dirty"
    else:
        diff.check_returncode()
    write(
        RUN / "metadata.json",
        {
            "startTime": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "commit": rev,
        },
    )
    for name in ["main", "test"]:
        result["generation"][name] = generate(args.jobs, name == "test")
        write(CELL, result)
    cargo("test", "overlay/rust/hydra-rt/Cargo.toml")
    cargo(
        "test",
        "heads/rust/Cargo.toml",
        "--workspace",
        "--release",
        "--",
        "--include-ignored",
        "--test-threads=1",
    )
    suite = cargo("run", "heads/rust/conformance/Cargo.toml", capture=True)
    results = json.loads(suite.stdout.strip().splitlines()[-1])
    print(results)
    result["testResults"] = results
    write(CELL, result)
    validate(
        results["summary"],
        json.loads((ROOT / "hydra.json").read_text())["currentVersion"],
    )
    result["status"] = "ok"
    write(CELL, result)
    print(f"Verified Python → Rust. Matrix input: {RUN}")


if __name__ == "__main__":
    main()
