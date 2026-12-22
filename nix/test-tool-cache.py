"""Check tool cache boundaries without compiling or changing the checkout."""

import json
from pathlib import Path
import subprocess
import tempfile


def derivations(source):
    result = subprocess.check_output([
        'nix', 'eval', '--json', '--impure', f'path:{source}#packages',
        '--apply', '''systems: let p = systems.${builtins.currentSystem}; in
          builtins.mapAttrs (_: v: v.drvPath) { inherit (p) cargo-psibase psitest-rs; }''',
    ])
    return json.loads(result)


def check(source):
    original = derivations(source)
    for path, expected in [
        ('packages/user/Invite/ui/src/accept.ts', set()),
        ('packages/user/Cargo.lock', set()),
        ('rust/CMakeLists.txt', set()),
        ('rust/cargo-psibase/src/main.rs', {'cargo-psibase'}),
        ('rust/node/psitest/src/main.rs', {'psitest-rs'}),
        ('packages/user/Ipfs/core/src/lib.rs', set(original)),
    ]:
        file = source / path
        content = file.read_bytes()
        file.write_bytes(content + b'\n')
        updated = derivations(source)
        file.write_bytes(content)
        changed = {name for name in original if original[name] != updated[name]}
        if changed != expected:
            raise AssertionError(f'{path}: expected {expected}, got {changed}')
        print(f'{path}: invalidates {sorted(changed)}')


if __name__ == '__main__':
    root = Path(__file__).resolve().parents[1]
    with tempfile.TemporaryDirectory() as tmp:
        files = subprocess.check_output(['git', 'ls-files', '--recurse-submodules', '-z'], cwd=root)
        subprocess.run(['tar', '--null', '-T', '-', '-cf', f'{tmp}/src.tar'],
                       input=files, cwd=root, check=True)
        source = Path(tmp) / 'source'
        source.mkdir()
        subprocess.run(['tar', '-xf', f'{tmp}/src.tar'], cwd=source, check=True)
        check(source)
