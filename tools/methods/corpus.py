"""Refresh real declarations or recover the frozen November training split."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE.parent))
from app_sources import linked_rust_sources

OLD = "b0a71d5720d237c716dea799577439aadfef5e45"
DATA = HERE / "data"
DOC = ROOT / "doc/method-names"


def old(path):
    return subprocess.check_output(["git", "show", f"{OLD}:experiments/method-names/{path}"], cwd=ROOT)


def declarations():
    """Source scan of reflected methods and service actions, not a full schema build."""
    patterns = [
        (r"^packages/(?:system|user|local)/[^/]+/(?:include|src)/.*\.(?:cpp|hpp|h)$",
         r"\bmethod\s*\(\s*([A-Za-z_]\w*)\s*[,)]"),
        (r"^packages/(?:system|user|local)/[^/]+/(?:service|service-rs|query-service|r-service)/src/.*\.rs$",
         r"#\[(?:psibase::)?action(?:\([^\]]*\))?\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\(crate\))?\s+)?(?:async\s+)?fn\s+(\w+)"),
    ]
    found = set()
    paths = subprocess.check_output(["git", "ls-files", "packages"], cwd=ROOT).decode().splitlines()
    paths.extend(linked_rust_sources(ROOT))
    for pattern, regex in patterns:
        for path in paths:
            if re.search(pattern, path):
                source = re.sub(r"//[^\n]*|/\*.*?\*/", "", (ROOT / path).read_text(), flags=re.S)
                found.update(re.findall(regex, source))
    (DATA / "core.txt").write_text("".join(n + "\n" for n in sorted(found)))


def archived():
    prefix = "action-name-training/inputs/"
    rows = [json.loads(s) for s in old(prefix + 'training.jsonl').splitlines()]
    (DATA / "training.tsv").write_text("".join(r["name"] + "\t" + r["weight_hex"] + "\n" for r in rows))
    groups = json.loads(old(prefix + 'evaluation.json'))["groups"]
    for key in ("external", "preferred"):
        (DATA / (key + ".txt")).write_text("".join(n + "\n" for n in sorted(groups[key])))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", action="store_true", help="also recover November data from git")
    if parser.parse_args().archive:
        archived()
    declarations()
