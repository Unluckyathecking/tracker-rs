"""Gather the licences of the Rust packages and fonts in our programs.

notices.py OUTPUT_FOLDER   run in the workspace, with cargo

Each package's own licence files are copied word for word. deny.toml decides
which licences are acceptable, and CI checks it.
"""

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

TRIPLES = [
    "x86_64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
]
NOTICE = re.compile(r"(licen[cs]e|copying|copyright|notice|unlicense)", re.IGNORECASE)
CODE = {".rs", ".toml", ".py", ".json", ".tmpl"}
RULE = "=" * 80


def run(*command):
    return subprocess.run(command, check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout


def packages_for(triple):
    """The packages from elsewhere that end up in the programs, by id."""
    options = ["--locked", "--format-version=1", f"--filter-platform={triple}"]
    data = json.loads(run("cargo", "metadata", *options))
    nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
    found, waiting = set(), list(data["workspace_members"])
    while waiting:
        this = waiting.pop()
        if this in found:
            continue
        found.add(this)
        # Packages used only to build or test have another kind.
        waiting += [
            need["pkg"]
            for need in nodes[this]["deps"]
            if any(use["kind"] is None for use in need["dep_kinds"])
        ]
    found -= set(data["workspace_members"])
    return {p["id"]: p for p in data["packages"] if p["id"] in found}


def notices_in(folder):
    """Licence files anywhere in a package, and the notices kept beside fonts."""
    return [
        path
        for path in sorted(folder.rglob("*"))
        if path.is_file()
        and path.suffix not in CODE
        and (NOTICE.match(path.name) or path.match("fonts/*.txt"))
    ]


def main(out):
    out.mkdir(parents=True, exist_ok=True)
    rust = Path(run("rustc", "--print", "sysroot").strip()) / "share/doc/rust"
    packages = {}
    for triple in TRIPLES:
        packages |= packages_for(triple)

    texts, bare, boost = {}, [], []
    for package in sorted(packages.values(), key=lambda p: (p["name"], p["version"])):
        title = f"{package['name']} {package['version']}"
        files = notices_in(Path(package["manifest_path"]).parent)
        for file in files:
            text = file.read_text(encoding="utf-8", errors="replace").strip()
            texts.setdefault(text, {})[title] = None
        if not any(NOTICE.match(file.name) for file in files):
            if package["license"] == "BSL-1.0":
                boost.append(title)
                continue
            choice = next((n for n in ("MIT", "Apache-2.0") if n in (package["license"] or "")), None)
            if choice is None:
                sys.exit(f"{title} has no licence file, and is under {package['license']}")
            authors = ", ".join(package["authors"]) or "its authors"
            bare.append(f"  {title}, {choice}, by {authors}\n    {package['repository']}")

    # This one names no author, so the copy in another package serves.
    for title in boost:
        text = next(text for text in texts if text.startswith("Boost Software License"))
        texts[text][title] = None

    parts = ["Open Physics Tracker contains the Rust packages below, under these licences."]
    for text, users in texts.items():
        parts.append(f"{RULE}\n{', '.join(users)}\n{RULE}\n\n{text}")
    parts.append(
        f"{RULE}\nThese packages come without a licence file. Each names one of the two\n"
        f"licences that follow.\n{RULE}\n\n" + "\n".join(bare)
    )
    for name in ("MIT", "Apache-2.0"):
        parts.append((rust / f"licenses/{name}.txt").read_text(encoding="utf-8").strip())
    (out / "rust-packages.txt").write_text("\n\n".join(parts) + "\n", encoding="utf-8")
    shutil.copy(rust / "COPYRIGHT-library.html", out / "rust-standard-library.html")
    print(f"{len(packages)} packages, {len(texts)} texts, {len(bare)} without a licence file")


main(Path(sys.argv[1]))
