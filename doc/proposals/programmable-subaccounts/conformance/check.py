"""Run the two small models, or any two independent adapters, on frozen inputs."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parent
suite = json.loads((root / 'vectors.json').read_text())
cases = suite['cases']
assert suite['format'] == 2 and len({c['id'] for c in cases}) == len(cases)
data = ''.join(c['input'] + '\n' for c in cases)

def check(command, title):
    result = subprocess.run([str(command)], input=data, capture_output=True, text=True)
    if result.stderr:
        print(result.stderr, file=sys.stderr)
    result.check_returncode()
    lines = result.stdout.splitlines()
    if len(lines) != len(cases):
        raise SystemExit(f'{title} gave {len(lines)} of {len(cases)} replies')
    errors = []
    for row, actual in zip(cases, lines):
        if row['expected'] != actual:
            errors.append(f"{title} {row['id']} {row['input']}\n  expected {row['expected']}\n       got {actual}")
    if errors:
        raise SystemExit('\n'.join(errors))
    print(f'{title} passed {len(lines)} cases')
    return lines

with tempfile.TemporaryDirectory() as tmp:
    if len(sys.argv) == 1:
        a,b = Path(tmp)/'cpp', Path(tmp)/'rust'
        subprocess.run(['c++','-std=c++17','-Wall','-Wextra',str(root/'model.cpp'),'-o',str(a)],check=True)
        subprocess.run(['rustc','--edition=2021',str(root/'model.rs'),'-o',str(b)],check=True)
        titles = ('C++ reference model', 'Rust reference model')
    elif len(sys.argv) == 3:
        a,b = (Path(p).resolve() for p in sys.argv[1:])
        titles = ('first adapter', 'second adapter')
    else:
        raise SystemExit('usage: python3 check.py [first-adapter second-adapter]')
    left = check(a, titles[0])
    right = check(b, titles[1])
    if left != right:
        raise SystemExit('adapter mismatch')
    print('All replies agree.')
