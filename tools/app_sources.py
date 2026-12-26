"""List standalone Rust sources at their platform workspace paths."""
from pathlib import Path
import subprocess

APPS = ("chat", "forum", "mail")


def linked_rust_sources(root, include_untracked=False):
    # The parent index contains the directory symlink, not the files below it.
    # Ask Git inside each linked directory so ignored outputs stay excluded.
    root = Path(root)
    folders = [f"packages/user/{app.title()}" for app in APPS]
    index = subprocess.check_output(
        ["git", "ls-files", "--stage", "-z", "--", *folders], cwd=root, text=True)
    for line in index.split("\0"):
        if not line.startswith("120000 "):
            continue
        folder = Path(line.split("\t", 1)[1])
        if folder.name not in ("src", "tests") or folder.parts[3] == "ui":
            continue
        target = root / folder
        if not target.is_dir():
            raise SystemExit(f"Missing {folder}. Run tools/fetch-apps.py first.")
        options = ["-co", "--exclude-standard"] if include_untracked else []
        names = subprocess.check_output(
            ["git", "ls-files", *options, "-z", "--", "*.rs"], cwd=target, text=True)
        for name in names.split("\0"):
            if name:
                yield (folder / name).as_posix()
