#!/usr/bin/env python3
"""Runs one test module under psitest-rs, as the build's own psitest would.

    run_module.py --build <C++ build dir> --rs <psitest-rs> --out <dir> module.wasm [args...]

A tester finds the packages a test chain boots from under its own
executable's directory, so the Rust tester is copied to <out> next to a link
to the build's `share` (as compare.py does); the module runs in the build
directory, where the test wasms and their fixtures are. The exit status is
the tester's.
"""

import argparse
import os
import shutil
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--build', required=True)
    parser.add_argument('--rs', required=True)
    parser.add_argument('--out', required=True)
    parser.add_argument('module')
    parser.add_argument('args', nargs='*')
    opts = parser.parse_args()
    build = os.path.abspath(opts.build)
    os.makedirs(opts.out, exist_ok=True)
    tester = os.path.join(opts.out, 'psitest-rs')
    shutil.copy2(opts.rs, tester)
    share = os.path.join(opts.out, 'share')
    if not os.path.lexists(share):
        os.symlink(os.path.join(build, 'share'), share)
    return subprocess.run([tester, opts.module] + opts.args, cwd=build).returncode


if __name__ == '__main__':
    sys.exit(main())
