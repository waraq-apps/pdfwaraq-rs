"""Writes THIRD-PARTY-NOTICES.txt: the licence texts of every crate built into the programs.

Texts are copied unchanged from each crate's own files (for a git dependency, also from the files at
the top of its repository). A crate that ships none gets the standard SPDX text of its licence.
The run fails if any crate would be left without a text.

Usage: python third-party-notices.py <output> [--metadata cargo-metadata.json] [--spdx-dir folder]
"""
import argparse
import json
import pathlib
import re
import subprocess
import sys
import urllib.request

ROOTS = ("pdfwaraq", "pdfwaraq-cli")
TARGET = "x86_64-pc-windows-msvc"
NAMES = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)", re.I)
SPDX_URL = "https://raw.githubusercontent.com/spdx/license-list-data/v3.25.0/text/{}.txt"


def metadata(path):
    if path:
        return json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET],
        check=True, capture_output=True,
    ).stdout
    return json.loads(out)


def shipped(data):
    """Packages reached from the two programs through normal dependencies, workspace members left out."""
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    members = set(data["workspace_members"])
    todo = [i for i in members if packages[i]["name"] in ROOTS]
    if len(todo) != len(ROOTS):
        sys.exit(f"expected the packages {ROOTS} in the workspace")
    seen = set(todo)
    while todo:
        for dep in nodes[todo.pop()]["deps"]:
            normal = any(kind.get("kind") is None for kind in dep.get("dep_kinds", [{"kind": None}]))
            if normal and dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                todo.append(dep["pkg"])
    return sorted((packages[i] for i in seen - members), key=lambda p: (p["name"], p["version"]))


def licence_files(folder):
    found = []
    for entry in sorted(folder.iterdir()):
        if entry.is_file() and NAMES.match(entry.name):
            found.append(entry)
        elif entry.is_dir() and entry.name.lower() in ("licenses", "licences"):
            found.extend(sorted(f for f in entry.rglob("*") if f.is_file()))
    return found


def own_files(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = licence_files(folder)
    if package.get("license_file"):
        named = folder / package["license_file"]
        if named.is_file() and named.resolve() not in {f.resolve() for f in files}:
            files.append(named)
    if (package.get("source") or "").startswith("git+"):
        for parent in folder.parents:
            if (parent / ".cargo-ok").exists() or (parent / ".git").exists():
                files += [f for f in licence_files(parent) if f not in files]
                break
    return files


def spdx_text(identifier, spdx_dir):
    if spdx_dir:
        path = pathlib.Path(spdx_dir) / f"{identifier}.txt"
        return path.read_text(encoding="utf-8")
    with urllib.request.urlopen(SPDX_URL.format(identifier), timeout=60) as reply:
        return reply.read().decode("utf-8")


def identifiers(expression):
    words = re.findall(r"[A-Za-z0-9.+-]+", expression or "")
    out, skip = [], False
    for word in words:
        if word == "WITH":
            skip = True
        elif word not in ("AND", "OR"):
            if not skip and word not in out:
                out.append(word)
            skip = False
    return out


def main():
    args = argparse.ArgumentParser()
    args.add_argument("output")
    args.add_argument("--metadata")
    args.add_argument("--spdx-dir")
    args = args.parse_args()

    packages = shipped(metadata(args.metadata))
    texts = {}  # text -> the crates it belongs to, so an identical licence is printed once
    index, missing = [], []
    for package in packages:
        label = f"{package['name']} {package['version']}"
        expression = package.get("license") or "see licence file"
        origin = package.get("repository") or "https://crates.io/crates/" + package["name"]
        index.append(f"{label} | {expression} | {origin}")
        files = own_files(package)
        for path in files:
            text = path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip("\n")
            texts.setdefault(text, []).append(f"{label} ({path.name})")
        if not files:
            ids = identifiers(package.get("license"))
            if not ids:
                missing.append(label)
            for identifier in ids:
                try:
                    text = spdx_text(identifier, args.spdx_dir).strip("\n")
                except OSError as error:
                    missing.append(f"{label} ({identifier}: {error})")
                    continue
                authors = ", ".join(package.get("authors") or []) or f"the {package['name']} authors"
                texts.setdefault(text, []).append(f"{label} (standard {identifier} text; authors: {authors})")
    if missing:
        sys.exit("no licence text for: " + "; ".join(missing))

    rule = "=" * 78
    parts = [
        "Third-party notices",
        "",
        f"The programs are built with the {len(packages)} packages listed below. Their licence texts follow,",
        "unchanged. Fonts: the OFL files beside this one. Other bundled material: NOTICE and ATTRIBUTION.md.",
        "",
        *index,
    ]
    for text, users in sorted(texts.items(), key=lambda item: item[1][0]):
        parts += ["", rule, *users, rule, "", text]
    pathlib.Path(args.output).write_text("\n".join(parts) + "\n", encoding="utf-8", newline="\r\n")
    print(f"{len(packages)} packages, {len(texts)} licence texts")


if __name__ == "__main__":
    main()
