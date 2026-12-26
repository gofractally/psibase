"""Capture a verified service set from a network's local package mirror."""
import argparse
import hashlib
import json
from pathlib import Path
import zipfile
import zlib

SELECTED = {
    "TransactService": ["transact"], "AuthAny": ["auth-any"],
    "Tickets": ["tickets", "tickets+1", "verify-tkt"], "Db": ["db"],
    "Tokens": ["tokens", "terms"], "Nft": ["nft"], "VerifyR1": ["verify-r1"],
    "AccountsService": ["accounts"],
}
LIVE = {
    "HttpServer": ["http"], "Tokens": ["tokens+1"], "Nft": ["nft+1"],
    "AccountsService": ["accounts+1"],
}
TYPED = {"tickets", "tokens", "terms", "nft", "accounts"}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def stage(registry, selected=SELECTED):
    packages = json.loads((registry / "index.json").read_bytes())
    manifest = {"format": 1, "services": []}
    objects = {}
    for package in sorted(selected):
        rec, = [p for p in packages if p["name"] == package]
        path = (registry / rec["file"]).resolve()
        if path.parent != registry.resolve() or sha(path.read_bytes()) != rec["sha256"]:
            raise ValueError(f"{package} does not match the selected registry")
        with zipfile.ZipFile(path) as pkg:
            for name in selected[package]:
                stem = "service/" + name.replace("+", "/")
                code = pkg.read(stem + ".wasm")
                item = dict(account=name, package=package, version=rec["version"],
                            archive=rec["sha256"], sha256=sha(code), size=len(code))
                if name in TYPED:
                    schema = pkg.read(stem + ".json")
                    objects[name + ".json"] = schema
                    item["schema"] = sha(schema)
                manifest["services"].append(item)
                objects[name + ".z"] = zlib.compress(code, 9)
    return manifest, objects


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry", type=Path)
    parser.add_argument("--update", action="store_true", help="Intentionally re-pin code; regenerate the native scenario before distributing.")
    parser.add_argument("--live", action="store_true", help="Check or repin the browser session RPC extension")
    args = parser.parse_args()
    dest = Path(__file__).resolve().parent / "kit"
    lock = dest / ("live.json" if args.live else "services.json")
    manifest, objects = stage(args.registry, LIVE if args.live else SELECTED)
    dest.mkdir(exist_ok=True)
    if not args.update and json.loads(lock.read_text()) != manifest:
        raise ValueError("Kit changed. Select the pinned registry or explicitly refresh with --update")
    for name, data in objects.items():
        output = dest / name
        if args.update or not output.exists():
            output.write_bytes(data)
        else:
            # Different zlib versions may compress to different streams.
            read = zlib.decompress if name.endswith(".z") else bytes
            if read(output.read_bytes()) != read(data):
                raise ValueError(f"{name} no longer matches its locked package")
    if args.update:
        lock.write_text(json.dumps(manifest, indent=2) + "\n")
    print(len(manifest["services"]), "verified service modules and", sum("schema" in x for x in manifest["services"]), "action schemas")
