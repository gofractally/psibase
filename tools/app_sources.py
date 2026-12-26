"""List standalone Rust sources at their platform workspace paths."""
from pathlib import Path
import subprocess

# Workspace packages have adapters at their existing paths. The remaining
# projects have no native workspace tree and are optional for local builds.
WORKSPACE = {
    "accounts": "packages/system/Accounts",
    "appstore": "packages/user/AppStore",
    "bitcoin": "apps/bitcoin",
    "bridge": "packages/user/Bridge",
    "btc-relay": "apps/btc-relay",
    "chat": "packages/user/Chat",
    "contacts": "packages/user/Contacts",
    "eth-relay": "apps/eth-relay",
    "ethereum": "apps/ethereum",
    "exchange": "packages/user/Ex",
    "favor": "packages/user/Favor",
    "forum": "packages/user/Forum",
    "ipfs": "packages/user/Ipfs",
    "mail": "packages/user/Mail",
    "powerplay": "packages/user/PowerPlay",
    "profiles": "packages/user/Profiles",
    "psi": "packages/user/Psi",
    "relay": "packages/user/Relay",
    "teams": "packages/user/Teams",
    "tokens": "packages/user/Tokens",
}
OPTIONAL = ("git", "github", "pside", "tickets")
APPS = {name: f"{directory}/app" for name, directory in WORKSPACE.items()}
APPS.update({name: f"standalone/{name}" for name in OPTIONAL})


def linked_rust_sources(root, include_untracked=False):
    # The parent index contains the directory symlink, not the files below it.
    # Ask Git inside each linked directory so ignored outputs stay excluded.
    root = Path(root)
    folders = list(WORKSPACE.values())
    index = subprocess.check_output(
        ["git", "ls-files", "--stage", "-z", "--", *folders], cwd=root, text=True)
    for line in index.split("\0"):
        if not line.startswith("120000 "):
            continue
        folder = Path(line.split("\t", 1)[1])
        target = root / folder
        if not target.exists():
            raise SystemExit(f"Missing {folder}. Run tools/fetch-apps.py first.")
        if not target.is_dir():
            continue  # Individual file links are already in the parent index.
        options = ["-co", "--exclude-standard"] if include_untracked else []
        names = subprocess.check_output(
            ["git", "ls-files", *options, "-z", "--", "*.rs"], cwd=target, text=True)
        for name in names.split("\0"):
            if name:
                yield (folder / name).as_posix()
