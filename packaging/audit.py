"""Report all RustSec findings and block vulnerabilities in Linje's desktop builds."""

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGETS = ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc")


def target_packages(target):
    # Resolve each target separately. Combining targets in one cargo tree
    # can enable features that no individual desktop build selects.
    command = [
        "cargo", "tree", "--locked", "--workspace", "--all-features",
        "--target", target, "--prefix", "none", "--format", "{p}", "--color", "never",
    ]
    output = subprocess.check_output(command, cwd=ROOT, text=True)
    packages = set()
    for line in output.splitlines():
        if not line.strip():
            continue
        name, version, *_ = line.split()
        if not version.startswith("v"):
            raise ValueError(f"Unexpected cargo tree entry {line!r}")
        packages.add((name, version[1:]))
    if not packages:
        raise ValueError("Empty desktop dependency graph")
    return packages


def check(result, packages):
    # cargo-audit returns 1 when vulnerabilities are present. Never treat a
    # failed database update or an invalid report as a successful scan.
    if result.returncode not in (0, 1):
        result.check_returncode()
    report = json.loads(result.stdout)
    vulnerabilities = report["vulnerabilities"]["list"]
    if len(vulnerabilities) != report["vulnerabilities"]["count"]:
        raise ValueError("Incomplete vulnerability report")
    if result.returncode and not vulnerabilities:
        result.check_returncode()

    def show(kind, finding):
        package = finding["package"]
        key = (package["name"], package["version"])
        desktop = key in packages
        scope = "desktop" if desktop else "other targets"
        advisory = finding.get("advisory")
        detail = f" {advisory['id']} {advisory['title']}" if advisory else ""
        print(f"[{scope}] {kind} {key[0]} {key[1]}{detail}")
        return desktop

    blocked = sum(show("vulnerability", entry) for entry in vulnerabilities)
    for kind, warnings in report["warnings"].items():
        for warning in warnings:
            if show(kind, warning) and kind == "unsound":
                blocked += 1
    print(f"{len(packages)} desktop packages in the graph, {blocked} blocking findings")
    return blocked == 0


if __name__ == "__main__":
    graph = set().union(*(target_packages(target) for target in TARGETS))
    audit = subprocess.run(["cargo", "audit", "--json"], cwd=ROOT,
                           stdout=subprocess.PIPE, text=True)
    raise SystemExit(0 if check(audit, graph) else 1)
