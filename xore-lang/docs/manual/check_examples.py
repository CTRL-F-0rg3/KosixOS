#!/usr/bin/env python3
"""Sprawdza przykłady z podręcznika: każdy blok ```xore-run jest budowany i uruchamiany,
a to, co wypisze, musi być takie samo jak w następnym bloku ```output.

Użycie: python3 docs/manual/check_examples.py [docs/manual/manual.md]
"""
import os
import re
import subprocess
import sys
import tempfile

root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
manual = sys.argv[1] if len(sys.argv) > 1 else os.path.join(root, "docs/manual/manual.md")
xore = os.path.join(root, "target/release/xore")
text = open(manual, encoding="utf-8").read()
blocks = re.findall(r"```(\S*)\n(.*?)```", text, flags=re.S)

failed = 0
checked = 0
for index, (language, code) in enumerate(blocks):
    if language != "xore-run":
        continue
    expected = blocks[index + 1][1] if index + 1 < len(blocks) and blocks[index + 1][0] == "output" else ""
    checked += 1
    with tempfile.TemporaryDirectory() as directory:
        source = os.path.join(directory, "main.xore")
        open(source, "w", encoding="utf-8").write(code)
        build = subprocess.run([xore, "build", source], capture_output=True, text=True,
                               env=dict(os.environ, NO_COLOR="1"))
        if build.returncode != 0:
            failed += 1
            print(f"--- example {checked} does not compile:\n{code}\n{build.stderr}")
            continue
        run = subprocess.run([os.path.join(directory, "build", "main")], capture_output=True, text=True)
        if run.stdout != expected:
            failed += 1
            print(f"--- example {checked}: different output\n{code}\nexpected:\n{expected}\ngot:\n{run.stdout}")
print(f"{checked} example(s) checked, {failed} failed")
sys.exit(1 if failed else 0)
