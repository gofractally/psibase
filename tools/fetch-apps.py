#!/usr/bin/env python3
"""Initialize missing app checkouts, or verify the staged pins offline."""

import argparse
import os
from pathlib import Path
import subprocess
import sys

from app_sources import APPS

ROOT = Path(__file__).resolve().parents[1]

# The platform owns only the native workspace and browser runner adapters.
UI_FILES = {
    "eslint.config.mjs", "package.json", "tsconfig.json", "tsconfig.app.json",
    "tsconfig.node.json", "vite.config.mts", "vite-env.d.ts", "vitest.config.mts",
    "vitest-adapter.ts", "vitest-adapter.mts", "test-host.ts",
}


def git(*args, cwd=ROOT):
    return subprocess.check_output(["git", *args], cwd=cwd, text=True).strip()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def entries(folder):
    for line in git("ls-files", "--stage", "-z", "--", folder).split("\0"):
        if line:
            meta, path = line.split("\t", 1)
            mode, sha, stage = meta.split()
            require(stage == "0", f"Resolve the merge conflict in {path}")
            yield Path(path).relative_to(folder), mode, sha


def check_adapter(folder, app, files):
    links = {str(path) for path, mode, _ in files if mode == "120000"}
    required = {"ui/src", "ui/tests", "ui/index.html", "listing/profile.json",
                "listing/appstore", "client-plugin/src", "client-plugin/api/src",
                "query-service/src", "cli-view/src"}
    missing = required - links
    require(not missing, f"Missing links in {folder}: {sorted(missing)}")
    for path, mode, _ in files:
        full = ROOT / folder / path
        if path == Path("app"):
            continue
        if mode == "120000":
            require(full.is_symlink() and not os.path.isabs(os.readlink(full)),
                    f"Expected a relative symlink at {folder / path}")
            target = full.resolve(strict=True)
            require(app in target.parents, f"{folder / path} points outside {app}")
            continue
        allowed = (path.name == "Cargo.toml" or path == Path("src/lib.rs") or
                   (path.parent == Path("ui") and path.name in UI_FILES))
        require(allowed and mode == "100644",
                f"Unexpected file {folder / path}. Commit app sources and tests in {app}.")


def prepare(name, check):
    folder = Path("packages/user") / name.title()
    module = folder / "app"
    app = ROOT / module
    url = f"https://github.com/gofractally/{name}.git"
    for field, expected in (("path", str(module)), ("url", url)):
        value = git("config", "--file", ".gitmodules", "--get", f"submodule.{module}.{field}")
        require(value == expected, f"Expected {field} = {expected} in .gitmodules")
    files = list(entries(folder))
    pins = [sha for path, mode, sha in files if path == Path("app") and mode == "160000"]
    require(len(pins) == 1, f"Missing Git submodule at {module}")
    require(not app.is_symlink(), f"Expected a submodule at {module}")
    if not (app / ".git").exists():
        require(not check, f"Missing {module}. Run tools/fetch-apps.py {name}")
        require(not app.exists() or not any(app.iterdir()),
                f"Refusing to replace existing files at {module}")
        subprocess.run(["git", "submodule", "update", "--init", "--checkout", "--",
                        str(module)], cwd=ROOT, check=True)
    require(Path(git("rev-parse", "--show-toplevel", cwd=app)).resolve() == app,
            f"{module} must be its own checkout")
    head = git("rev-parse", "HEAD", cwd=app)
    if check:
        require(head == pins[0], f"{module} is at {head}, expected {pins[0]}")
        require(not git("status", "--porcelain", "--untracked-files=all", cwd=app),
                f"Commit or set aside changes inside {module} first")
        check_adapter(folder, app, files)
    note = "" if head == pins[0] else f" (working revision preserved, pin {pins[0]})"
    print(f"{module} {head}{note}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apps", nargs="*", type=str.lower, help="chat, forum, mail (default all)")
    parser.add_argument("--check", action="store_true", help="verify clean pins and adapter files without fetching")
    args = parser.parse_args()
    for name in args.apps or APPS:
        if name not in APPS:
            parser.error(f"Unknown app {name}")
        prepare(name, args.check)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
