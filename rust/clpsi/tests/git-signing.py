"""Real clpsi daemon + Git PTY interop using a synthetic disposable account.

Run python3 clpsi/tests/git-signing.py from the Rust workspace with
CLPSI_VAULT_WASM pointing at the built psibase_vault.wasm.

The vault keeps account roots in memory and only talks to the same binary.
Build a separate one-off test example from main.rs that can supply a
synthetic browser handoff in a fresh temporary directory. All handlers,
the actual Vault module, the peer check and the prompts are unchanged.
The fixture is never compiled into the production binary.
"""
import json
import os
from pathlib import Path
import pty
import re
import secrets
import select
import subprocess
import sys
import tempfile
import time


def build(directory):
    root = Path(__file__).resolve().parent.parent
    main = (root / "src/main.rs").read_text()
    # Keep the original module paths (including submodules and include_str!).
    def use_source(match):
        name = match.group(1)
        source = root / "src" / (name + ".rs")
        if not source.exists():
            source = root / "src" / name / "mod.rs"
        return "#[path = " + json.dumps(str(source)) + "] mod " + name + ";"

    main = re.sub(r"^mod (\w+);$", use_source, main, flags=re.MULTILINE)
    assert main.count("fn main() {") == 1
    entry = 'fn main() { if std::env::args().nth(1).as_deref() == Some("fixture") {'
    entry += 'assert_eq!(Home::locate().unwrap().0.as_path(), std::path::Path::new(' + json.dumps(str(directory)) + '));'
    entry += "synthetic_login().unwrap(); return; }"
    main = main.replace("fn main() {", entry)
    main += Path(__file__).with_name("git-signing.rs.in").read_text()
    examples = root / "examples"
    existed = examples.exists()
    examples.mkdir(exist_ok=True)
    try:
        with tempfile.TemporaryDirectory(dir=examples, prefix="git_pty_") as d:
            name = Path(d).name
            (Path(d) / "main.rs").write_text(main)
            output = subprocess.check_output(
                ["cargo", "build", "--locked", "--offline", "--release", "-p", "clpsi", "--example", name, "--message-format=json-render-diagnostics"],
                cwd=root)
            rows = (json.loads(line) for line in output.splitlines())
            exe = next(Path(row["executable"]) for row in rows if row.get("executable") and row["target"]["name"] == name)
            return str(exe)
    finally:
        if not existed and not any(examples.iterdir()):
            examples.rmdir()


def run(*args):
    return subprocess.check_output(args, stdin=subprocess.DEVNULL).strip()


def sign(*args, cancel=False):
    pid, fd = pty.fork()
    if not pid:
        os.execvp("git", ["git", *args])
    replied = False
    output = b""
    deadline = time.monotonic() + 25
    try:
        while True:
            if time.monotonic() > deadline:
                os.kill(pid, 9)
                raise RuntimeError("Git signature timeout")
            if select.select([fd], [], [], 0.2)[0]:
                try:
                    chunk = os.read(fd, 4096)
                except OSError:
                    break
                if not chunk:
                    break
                output += chunk
                if not replied and b"press Enter to cancel" in output:
                    assert b"Sign as alice on chain " in output
                    assert b"Repository label fixture" in output
                    assert b"SHA-256" in output
                    assert b"Vault test" in output
                    time.sleep(0.1)
                    os.write(fd, b"\n" if cancel else password)
                    replied = True
    finally:
        os.close(fd)
        status = os.waitpid(pid, 0)[1]
    if not replied or ((status == 0) == cancel):
        if not replied:
            sys.stderr.write(output.decode(errors="replace")[-1400:])
        raise RuntimeError("Unexpected terminal signing response")
    if password.strip() in output:
        raise RuntimeError("Terminal echoed a password")



def exercise():
    os.mkdir("fixture")
    os.chdir("fixture")
    run("git", "init", "-q", "-b", "verify")
    run("git", "config", "user.name", "Test")
    run("git", "config", "user.email", "test@example.org")
    run(cli, "git", "configure")
    key = run(cli, "git", "public-key")
    assert key.startswith(b"ecdsa-sha2-nistp256 ")
    assert run("git", "config", "user.signingkey") == b"key::" + key
    sign("commit", "-S", "--allow-empty", "-m", "Vault test cancel", cancel=True)
    assert run("git", "rev-list", "--all") == b""
    sign("commit", "-S", "--allow-empty", "-m", "Vault test commit")
    run("git", "verify-commit", "HEAD")
    run(cli, "git", "verify-commit", run("git", "rev-parse", "HEAD"))
    sign("tag", "-s", "v1", "-m", "Vault test tag")
    run("git", "verify-tag", "v1")

if __name__ == "__main__":
    os.environ["CLPSI_VAULT_WASM"] = str(Path(os.environ["CLPSI_VAULT_WASM"]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix="sg-") as temp:
        home = Path(temp).resolve()
        cli = build(home)
        os.chdir(home)
        os.environ.update(CLPSI_HOME=str(home), HOME=str(home), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null")
        for name in ["GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE", "CLPSI_PASSPHRASE", "CLPSI_LOG"]:
            os.environ.pop(name, None)
        try:
            password = (secrets.token_hex(32) + "\n").encode()
            subprocess.run([cli, "vault", "unlock", "--password-stdin"], input=password, check=True)
            run(cli, "fixture")
            exercise()
            print("clpsi Git PTY and Vault daemon passed")
        finally:
            subprocess.run([cli, "vault", "stop"], check=False)
            Path(cli).unlink(missing_ok=True)
            os.chdir(Path(__file__).resolve().parent)
