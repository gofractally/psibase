#!/usr/bin/env python3
"""Initialize missing app checkouts, or verify the staged pins offline."""

import argparse
import os
from pathlib import Path
import subprocess
import sys

from app_sources import APPS, WORKSPACE

ROOT = Path(__file__).resolve().parents[1]

# The platform owns only the native workspace and browser runner adapters.
UI_FILES = {
    "eslint.config.mjs", "package.json", "tsconfig.json", "tsconfig.app.json",
    "tsconfig.node.json", "vite.config.mts", "vite-env.d.ts", "vitest.config.mts",
    "vitest-adapter.ts", "vitest-adapter.mts", "test-host.ts", "src/vite-env.d.ts",
    "vite.mock.config.mts", "pql-prepared.vite.ts", "vite.config.ts", "vendor-types.d.ts",
    "build.mjs", "package-lock.json", ".prettierrc.json", "test/run.mjs",
}
NATIVE_FILES = {
    "CMakeLists.txt", "test/CMakeLists.txt", "src/lib.rs", "service-rs/.cargo/config.toml",
    "build.sh", "tools/app-folder.mjs", "tools/configure.mjs", "tools/page-queries.mjs",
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


def check_adapter(name, folder, app, files):
    links = {path for path, mode, _ in files if mode == "120000"}
    required = ["client-plugin/src/lib.rs", "client-plugin/api/src/lib.rs",
                "service-rs/src/lib.rs" if name == "accounts" else "service/src/lib.rs"]
    if name in ("bitcoin", "ethereum", "teams"):
        required.append("site/index.html")
    elif name not in ("btc-relay", "eth-relay"):
        required.append("ui/index.html")
    if name in ("chat", "forum", "mail"):
        required += ["ui/src", "ui/tests", "listing/profile.json", "listing/appstore",
                     "query-service/src", "cli-view/src"]
    for path in map(Path, required):
        require((ROOT / folder / path).exists() and (path in links or links.intersection(path.parents)),
                f"Missing linked source {folder / path}")
    tracked = set(git("ls-files", "-z", cwd=app).split("\0"))
    directories = {parent for file in tracked for parent in Path(file).parents}
    for path, mode, _ in files:
        full = ROOT / folder / path
        if path == Path("app"):
            continue
        if mode == "120000":
            require(full.is_symlink() and not os.path.isabs(os.readlink(full)),
                    f"Expected a relative symlink at {folder / path}")
            target = full.resolve(strict=True)
            require(app in target.parents, f"{folder / path} points outside {app}")
            relative = target.relative_to(app)
            require(relative in directories if target.is_dir() else str(relative) in tracked,
                    f"Untracked app source at {folder / path}")
            continue
        allowed = (path.name in ("Cargo.toml", "Cargo.lock", ".gitignore")
                   or str(path) in NATIVE_FILES
                   or (path.parts[0] in ("ui", "site") and str(Path(*path.parts[1:])) in UI_FILES))
        require(allowed and mode in ("100644", "100755"),
                f"Unexpected file {folder / path}. Commit app sources and tests in {app}.")


def prepare(name, check, offline):
    module = Path(APPS[name])
    folder = module.parent
    app = ROOT / module
    url = f"https://github.com/gofractally/{name}.git"
    for field, expected in (("path", str(module)), ("url", url)):
        value = git("config", "--file", ".gitmodules", "--get", f"submodule.{module}.{field}")
        require(value == expected, f"Expected {field} = {expected} in .gitmodules")
    indexed = folder if name in WORKSPACE else module
    files = list(entries(indexed))
    pins = [sha for path, mode, sha in files if indexed / path == module and mode == "160000"]
    require(len(pins) == 1, f"Missing Git submodule at {module}")
    require(not app.is_symlink(), f"Expected a submodule at {module}")
    if not (app / ".git").exists():
        require(not check and not offline, f"Missing {module}. Run tools/fetch-apps.py {name}")
        require(not app.exists() or not any(app.iterdir()),
                f"Refusing to replace existing files at {module}")
        subprocess.run(["git", "submodule", "update", "--init", "--checkout", "--",
                        str(module)], cwd=ROOT, check=True)
    require(Path(git("rev-parse", "--show-toplevel", cwd=app)).resolve() == app,
            f"{module} must be its own checkout")
    require((app / "pside.json").is_file(), f"Missing PsiDE project in {module}")
    head = git("rev-parse", "HEAD", cwd=app)
    if check:
        require(head == pins[0], f"{module} is at {head}, expected {pins[0]}")
        require(not git("status", "--porcelain", "--untracked-files=all", cwd=app),
                f"Commit or set aside changes inside {module} first")
        if name in WORKSPACE:
            check_adapter(name, folder, app, files)
    note = "" if head == pins[0] else f" (working revision preserved, pin {pins[0]})"
    print(f"{module} {head}{note}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apps", nargs="*", type=str.lower, help="repository names (default all): " + ", ".join(sorted(APPS)))
    parser.add_argument("--check", action="store_true", help="verify clean pins and adapter files without fetching")
    parser.add_argument("--workspace", action="store_true", help="only native workspace dependencies")
    parser.add_argument("--offline", action="store_true", help="require existing checkouts, allowing local edits")
    args = parser.parse_args()
    if args.apps and args.workspace:
        parser.error("choose app names or --workspace")
    selected = args.apps or (WORKSPACE if args.workspace else APPS)
    for name in selected:
        if name not in APPS:
            parser.error(f"Unknown app {name}")
    for name in selected:
        prepare(name, args.check, args.offline)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
