#!/usr/bin/env bash
# Writes goldens/*.json: what the Python `wall` prints for the fixture repository in repo/ (the add cases write to
# the private store of stores-private.toml in the scratch copy).
# Needs a clone of the wallpapers repository (the Python tool); it is only read.
# Not run in CI. Usage: make-goldens.sh <path-to-wallpapers-clone>
set -euo pipefail

if [[ $# -ne 1 || ! -f "$1/tools/wall/cli.py" ]]; then
  echo "usage: $0 <path to the wallpapers clone (has tools/wall/cli.py)>" >&2
  exit 2
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
clone="$(cd "$1" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp -a "$here/repo/." "$work/"
cp "$here/stores-private.toml" "$work/local/stores.toml"
mkdir -p "$here/goldens"

# Runs one `wall` command against the copy: the tool's own run() takes the root, so the clone is never written
# (no bytecode, no local/). The result is {args, exit_code, output}: parsed JSON, else the text.
python3 -B -I - "$clone" "$work" "$here/goldens" <<'PYTHON'
import contextlib
import io
import json
import sys
from pathlib import Path

clone, root, goldens = (Path(value) for value in sys.argv[1:4])
sys.dont_write_bytecode = True
sys.path.insert(0, str(clone / "tools"))
from wall import cli  # noqa: E402
from wall.errors import WallError  # noqa: E402

CASES = {
    "verify-licences": ["verify", "--licences", "--json"],
    "verify-licences-text": ["verify", "--licences"],
    "list": ["list", "--json"],
    "gc-dry-run": ["gc", "--dry-run", "--json"],
    "library": ["library", "--json"],
    "add-private": ["add", "landscape-001", "--genre", "landscape", "--store", "private", "--json"],
    "add-private-owner-exception": ["add", "abstract-001", "--genre", "abstract", "--store", "private", "--owner-exception", "2026-12-13", "--json"],
}


def scrub(value):
    if isinstance(value, str):
        return value.replace(str(root), "<root>")
    if isinstance(value, list):
        return [scrub(item) for item in value]
    if isinstance(value, dict):
        return {key: scrub(item) for key, item in value.items()}
    return value


for name, args in CASES.items():
    captured = io.StringIO()
    with contextlib.redirect_stdout(captured):
        try:
            code = cli.run(cli.build_parser().parse_args(args), root=root, log=lambda text: None)
        except WallError as error:
            code = error.code
    text = captured.getvalue().rstrip("\n")
    output = json.loads(text) if "--json" in args else text
    if name.startswith("add-"):
        # the whole file the add wrote, so a test can compare the appended bytes too
        output["sources_after"] = (root / "local" / "sources-private.toml").read_text(encoding="utf-8")
    golden = {"args": args, "exit_code": code, "output": scrub(output)}
    (goldens / f"{name}.json").write_text(json.dumps(golden, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote goldens/{name}.json (exit {code})")
PYTHON
