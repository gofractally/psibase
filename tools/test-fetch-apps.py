#!/usr/bin/env python3
"""Exercise checkout and ownership rules with two temporary, offline Git repos."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parent


class CheckoutTest(unittest.TestCase):
    def run_command(self, *args, cwd=None, ok=True):
        proc = subprocess.run(args, cwd=cwd or self.parent, env=self.env, text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.assertEqual(proc.returncode == 0, ok, proc.stdout)
        return proc.stdout.strip()

    def init(self, folder):
        folder.mkdir()
        self.run_command("git", "init", "-q", cwd=folder)
        self.run_command("git", "config", "user.name", "Local test", cwd=folder)
        self.run_command("git", "config", "user.email", "test@example.invalid", cwd=folder)

    def fetch(self, *flags, ok=True):
        return self.run_command(sys.executable, "tools/fetch-apps.py", "tokens", *flags, ok=ok)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        self.env = dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                        GIT_ALLOW_PROTOCOL="file", GIT_TERMINAL_PROMPT="0", PYTHONDONTWRITEBYTECODE="1")
        seed = root / "seed"
        self.parent = root / "platform"
        self.init(seed)
        self.init(self.parent)
        folder = Path("packages/user/Tokens")
        self.workspace = self.parent / folder
        module = folder / "app"
        self.app = self.parent / module
        self.workspace.mkdir(parents=True)
        (self.parent / "tools").mkdir()
        for name in ("app_sources.py", "fetch-apps.py"):
            shutil.copy(TOOLS / name, self.parent / "tools")
        (seed / "pside.json").write_text("{}")
        for path in ("client-plugin/src/lib.rs", "client-plugin/api/src/lib.rs",
                     "service/src/lib.rs", "ui/index.html"):
            target = seed / path
            target.parent.mkdir(parents=True)
            target.write_text("original")
            link = self.workspace / path
            link.parent.mkdir(parents=True)
            link.symlink_to(os.path.relpath(self.app / path, link.parent))
        self.run_command("git", "add", ".", cwd=seed)
        self.run_command("git", "commit", "-qm", "seed", cwd=seed)
        self.rev = self.run_command("git", "rev-parse", "HEAD", cwd=seed)
        key = f"submodule.{module}"
        for name, value in (("path", str(module)), ("url", "https://github.com/gofractally/tokens.git")):
            self.run_command("git", "config", "-f", ".gitmodules", f"{key}.{name}", value)
        self.run_command("git", "config", key + ".url", str(seed))
        self.run_command("git", "add", ".")
        self.run_command("git", "update-index", "--add", "--cacheinfo", f"160000,{self.rev},{module}")
        self.run_command("git", "commit", "-qm", "pin")

    def test_refuses_to_replace_local_files(self):
        self.fetch("--offline", ok=False)
        self.fetch("--check", ok=False)
        self.app.mkdir()
        draft = self.app / "draft"
        draft.write_text("keep")
        self.assertIn("Refusing", self.fetch(ok=False))
        self.assertEqual(draft.read_text(), "keep")

    def test_edits_and_branch_belong_to_the_app(self):
        self.fetch()
        self.fetch("--check")
        self.run_command("git", "switch", "-qc", "topic", cwd=self.app)
        (self.workspace / "ui/index.html").write_text("edited")
        self.fetch()
        self.assertEqual((self.app / "ui/index.html").read_text(), "edited")
        self.run_command("git", "add", "-A")
        self.run_command("git", "diff", "--cached", "--exit-code")
        self.assertIn("Commit or set aside", self.fetch("--check", ok=False))
        self.run_command("git", "commit", "-qam", "app change", cwd=self.app)
        self.assertIn("preserved", self.fetch())
        self.assertEqual(self.run_command("git", "branch", "--show-current", cwd=self.app), "topic")
        self.assertIn("expected", self.fetch("--check", ok=False))
        self.run_command("git", "add", str(self.app))
        self.fetch("--check")

    def test_rejects_copies_and_escaping_links(self):
        self.fetch()
        copied = self.workspace / "copy.ts"
        copied.write_text("unwanted copy")
        self.run_command("git", "add", str(copied))
        self.assertIn("Unexpected file", self.fetch("--check", ok=False))
        copied.unlink()
        copied.symlink_to("../../../.gitmodules")
        self.run_command("git", "add", str(copied))
        self.assertIn("outside", self.fetch("--check", ok=False))
        copied.unlink()
        self.run_command("git", "add", "-A")
        (self.workspace / "service/src/lib.rs").unlink()
        self.assertIn("Missing linked source", self.fetch("--check", ok=False))


if __name__ == "__main__":
    unittest.main()
