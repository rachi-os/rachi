#!/usr/bin/env python3
"""Copies what cargo built into a directory, by the name of its target.

  cargo build --message-format=json ... | cargo-artifacts.py <dest-dir>

Reads the JSON messages on stdin, passes the compiler's own text on to stderr, and
copies every program and test binary it names into <dest-dir>.
"""

import json
import shutil
import sys
from pathlib import Path


def main(argv):
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    destination = Path(argv[1])
    destination.mkdir(parents=True, exist_ok=True)
    for line in sys.stdin:
        message = json.loads(line)
        if message.get("reason") == "compiler-message":
            print(message["message"]["rendered"], end="", file=sys.stderr)
        elif (
            message.get("reason") == "compiler-artifact"
            and message.get("executable")
            and {"bin", "test"} & set(message["target"]["kind"])
        ):
            shutil.copy2(message["executable"], destination / message["target"]["name"])
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
