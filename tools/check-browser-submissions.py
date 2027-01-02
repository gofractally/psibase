#!/usr/bin/env python3
"""Check the platform packages and optionally standalone Git worktrees for direct submissions.

A source convention check only. It spots literal endpoints and calls to the old
RPC helper. Dynamic paths are covered by the platform's runtime policy.
Pass each app checkout separately. Submodules are not silently traversed.
"""
from pathlib import Path
import argparse
import re
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
SOURCE = {".ts", ".tsx", ".mts", ".js", ".jsx", ".mjs", ".cjs", ".rs", ".html", ".vue", ".svelte"}
PATTERN = re.compile(rb"push_transaction|pushPackedSignedTransactionToBlock|pushSignedTransaction", re.I)
# Reviewed in this repository only. Standalone projects inherit no exceptions.
REVIEWED = {
    "packages/local/XAdmin/ui/src/lib/chain-endpoints.ts": "operator",
    "packages/local/XAdmin/ui/src/lib/open-signup.ts": "operator",
    "packages/local/XAdmin/ui/src/pages/handover-page.tsx": "operator",
    "packages/system/Transact/plugin/admin/src/helpers.rs": "checked transaction",
    "packages/user/Host/plugin/http/src/endpoint.rs": "HTTP endpoint tests",
    "packages/user/CommonApi/common/packages/common-lib/src/rpc.ts": "native RPC (refuses pages)",
    "packages/user/Relay/carrier/src/main.rs": "native relay",
    **{"packages/user/Supervisor/ui/src/" + name: "Supervisor" for name in (
        "host/publish-roots-doors.ts", "host/signed-log.ts", "plugin/errors.ts",
        "plugin/plugin-host.ts", "sign-in/context.ts", "sign-in/owner-tx.ts", "supervisor.ts",
    )},
}


def scan(root, platform=False):
    args = ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z", "--"]
    if platform:
        args.append("packages/")
    files = subprocess.check_output(args, cwd=root).decode().split("\0")
    count = 0
    errors = 0
    reviewed = 0
    for name in files:
        path = root / name
        if path.suffix not in SOURCE or not path.is_file() or path.is_symlink():
            continue
        relative = Path(name)
        if set(relative.parts) & {"tests", "test", "e2e", "fixtures", "fixture", "node_modules"}:
            continue
        if ".test." in path.name or ".spec." in path.name:
            continue
        count += 1
        for line, data in enumerate(path.read_bytes().splitlines(), 1):
            if PATTERN.search(data):
                if platform and name in REVIEWED:
                    reviewed += 1
                    break
                print(f"{root.name}/{name}:{line}  Review direct transaction submission")
                errors += 1
    if not count:
        raise SystemExit(f"No sources in {root}. Check the checkout.")
    print(f"{root.name}  {count} sources, {reviewed} reviewed platform files, {errors} findings")
    return errors


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("projects", nargs="*", type=Path)
    opts = parser.parse_args()
    total = scan(ROOT, True)
    for project in opts.projects:
        total += scan(project.resolve())
    sys.exit(1 if total else 0)
