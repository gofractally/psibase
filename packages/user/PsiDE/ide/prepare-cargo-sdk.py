#!/usr/bin/env python3
"""Prepare the locked target libraries and macro modules for the Tickets SDK.

Maintainer tool only. Requires the prepared Psiserve Wasm Rust toolchain and
a Psibase checkout with cached Cargo registry sources. Run from a dedicated
build directory outside the SDK. All intermediate files stay in this directory.
A finished pack contains external libraries only. No application artifacts,
generated application schemas, or pre-expanded Rust are part of the SDK.
"""
from pathlib import Path
import argparse, hashlib, json, os, shutil, subprocess, tomllib

TARGET = "wasm32-wasip1"
PACKAGES = ["tickets-client-plugin", "tickets-cli-view", "tickets", "r-tickets", "verify-tkt"]
ROOTS = {
    "tickets": "service", "r-tickets": "query-service", "verify-tkt": "verify",
    "tickets-client-api": "client-plugin/api", "tickets-client-plugin": "client-plugin",
    "tickets-cli-view": "cli-view", "tickets-core": "core",
}
# Dependencies precede dependents. These libraries are compiled with the same
# rustc.wasm and in the same virtual paths on every maintainer machine. Keep
# the exact external crate filenames and features in the published manifest.
PLATFORM = {
    "psibase_names": "rust/psibase_names",
    "psio": "external/psio/rust/psio",
    "psibase_code": "rust/psibase_code",
    "psibase": "rust/psibase",
    "psibase_service": "rust/psibase_service",
    "psibase_client_plugin": "rust/psibase_client_plugin",
    "client_picture": "packages/user/ClientPicture",
    "nft_client_api": "packages/user/Nft/client-plugin/api",
    "tokens_client_api": "packages/user/Tokens/client-plugin/api",
}
PROFILES = {
    name: dict(rustcHost="js", optLevel="s", codegenUnits=1, linkerPluginLto=True,
               entry=root + "/src/lib.rs")
    for name, root in PLATFORM.items()
}
WORK = Path.cwd()


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def setup(serve, checkout):
    cfg = json.loads((serve / "build/rust-wasi/toolchain.json").read_text())
    # Pin the same optimized executable the browser and CLI will use.
    cfg["compiler"] = str(Path(__file__).resolve().parent / "sdk/rust/rustc.wasm")
    cfg.update(preopens=[str(WORK), str(checkout), str(Path.home()/".cargo/registry"), str(serve / "scripts")],
               source_cache=str(WORK / "overlays"), invocation_log=str(WORK / "rustc.jsonl"))
    (WORK / "config.json").write_text(json.dumps(cfg, indent=2))
    runner = WORK / "rustc-wasm.py"
    raw = (serve / "scripts/rustc-wasm.py").read_text()
    # Different cargo versions launch build_script_build or build-script-build.
    marker = "native_launcher.chmod(0o755)"
    if marker not in raw:
        raise ValueError("Unknown Cargo build-script launcher in rustc-wasm.py")
    raw = raw.replace(marker, marker + """
                # Cargo 1.100 expects an underscored launcher
                (executable.parent / crate_name).write_text(script)
                (executable.parent / crate_name).chmod(0o755)""")
    marker = "    overlay = source_overlay(config) if not running_module else None"
    if marker not in raw:
        raise ValueError("Unknown source overlay runner in rustc-wasm.py")
    raw = raw.replace(marker, """    # Avoid shadowing the workspace with a nested preopen. Absolute Rust
    # paths with ../ components must be resolved within the wider checkout.
    checkout = Path(config["preopens"][1])
    if Path.cwd().is_relative_to(checkout) and Path.cwd() != checkout:
        for name in list(mounts):
            if name != "." and mounts[name] == Path.cwd():
                del mounts[name]
""" + marker)
    runner.write_text(raw)
    runner.chmod(0o755)
    return dict(os.environ, RUSTC=str(runner), PSISERVE_RUST_WASM_CONFIG=str(WORK / "config.json"),
                CARGO_TARGET_DIR=str(WORK / "target"), CARGO_NET_OFFLINE="true",
                CARGO_PROFILE_RELEASE_LTO="false", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="1",
                RUSTC_ICE=str(WORK), PSIBASE_DATADIR=str(checkout/"build/share/psibase"))


def cargo(checkout, env, jobs):
    command = ["cargo", "build", "--target=" + TARGET, "--release", "--locked", "--offline",
               "-j" + str(jobs), "--manifest-path", str(checkout / "packages/user/Cargo.toml")]
    for name in PACKAGES:
        command.extend(["-p", name])
    subprocess.run(command, check=True, env=env)


def options(argv, name):
    for i, arg in enumerate(argv):
        if arg == name:
            yield argv[i + 1]
        elif arg.startswith(name + "="):
            yield arg[len(name) + 1:]


def package_env(checkout):
    read = lambda p: tomllib.loads((checkout / "rust" / p).read_text())
    workspace = read("Cargo.toml")["workspace"]["package"]
    package = read("psibase/Cargo.toml")["package"]
    major, minor, patch = workspace["version"].split(".")
    env = {
        "CARGO_PKG_AUTHORS": "",
        "CARGO_PKG_DESCRIPTION": package["description"],
        "CARGO_PKG_HOMEPAGE": workspace["homepage"],
        "CARGO_PKG_LICENSE": workspace["license"],
        "CARGO_PKG_LICENSE_FILE": "",
        "CARGO_PKG_README": "README.md",
        "CARGO_PKG_REPOSITORY": workspace["repository"],
        "CARGO_PKG_RUST_VERSION": workspace["rust-version"],
        "CARGO_PKG_VERSION": workspace["version"],
        "CARGO_PKG_VERSION_MAJOR": major,
        "CARGO_PKG_VERSION_MINOR": minor,
        "CARGO_PKG_VERSION_PATCH": patch,
        "CARGO_PKG_VERSION_PRE": "",
    }
    return env


def sdk_recipe(checkout, compiler_sha, files, dependencies, destinations):
    """Build a relocatable plan from Cargo's external library invocations."""
    crates = {}
    for name, profile in PROFILES.items():
        args = dependencies[name]
        cfg = list(options(args, "--cfg"))
        externs = []
        for arg in options(args, "--extern"):
            alias, filename = arg.split("=", 1)
            filename = Path(filename).name
            if filename.endswith(".rmeta"):
                filename = Path(filename).with_suffix(".rlib").name
            externs.append((alias, filename))
        crates[name] = dict(**profile, externs=externs, cfg=cfg, filename=destinations[name])
    return dict(compilerSha256=compiler_sha, env=package_env(checkout), crates=crates,
                files=sorted(files.values(), key=lambda f:f["path"]))


def compile_sdk_libraries(checkout, store, config):
    """Build the platform libraries in topological order."""
    helper = Path(__file__).resolve().with_name("prepare-cargo-libraries.mjs")
    recipe = WORK / "platform-libraries.json"
    recipe.write_text(json.dumps(config, indent=2) + "\n")
    destination = WORK / "platform-libraries"
    destination.mkdir(exist_ok=True)
    subprocess.run(["node", "--stack-size=2500", helper, checkout, store, recipe, destination],
                   check=True)
    return destination


def build_pack(checkout, output):
    cfg = json.loads((WORK / "config.json").read_text())
    lib = Path(cfg["sysroot"]) / "lib/rustlib" / TARGET / "lib"
    user = checkout / "packages/user"
    output.mkdir(parents=True, exist_ok=True)
    store = output / "files"
    if store.is_symlink():
        raise ValueError("Use a regular directory for the content-addressed files")
    store.mkdir(exist_ok=True)
    files = {}
    crates = {}
    profiles = {}
    destinations = {}

    def include(name, path):
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"Not a regular SDK input: {path}")
        digest = sha(path)
        if name in files and files[name]["sha256"] != digest:
            raise ValueError(f"SDK collision {name}")
        files[name] = dict(path=name, sha256=digest, size=path.stat().st_size)
        destination = store / digest
        if destination.is_symlink():
            raise ValueError(f"Invalid SDK destination: {destination}")
        if not destination.exists():
            shutil.copyfile(path, destination)
        if not destination.is_file() or sha(destination) != digest:
            raise ValueError(f"Content does not match {destination}")

    def sysroot(path):
        include("/sysroot/lib/rustlib/" + TARGET + "/lib/" + str(path.relative_to(lib)), path)
    for path in sorted(lib.glob("*.rlib")):
        if path.name.startswith(("libcore-", "libcompiler_builtins-")):
            continue   # Already in the base Rust SDK.
        sysroot(path)
        sysroot(path.with_suffix(".rmeta"))
    for path in sorted(lib.glob("self-contained/*")):
        if path.is_file():
            sysroot(path)
    for name in ("Cargo.toml", "Cargo.lock"):
        include("/work/" + name, user / name)
    for app in ("Tokens", "Nft"):
        for path in (user / app / "client-plugin/api").iterdir():
            if path.is_file() and path.suffix in (".bin", ".graphql", ".json", ".toml"):
                include("/work/" + str(path.relative_to(user)), path)
    workspace = tomllib.loads((user / "Cargo.toml").read_text())
    local = {name.replace("-", "_"): name for name in ROOTS}
    external = set()
    # Capture the resolved compiler arguments, including aliases, cfg flags,
    # version-specific library names and target vs host macro dependencies.
    with open(cfg["invocation_log"]) as f:
        for line in f:
            r = json.loads(line)
            if r["kind"] != "compiler" or r["exit_code"] != 0:
                continue
            args = r["args"]
            name = next(options(args, "--crate-name"), "")
            out = next(options(args, "--out-dir"), "")
            if not name or not out or name.startswith("build_script_"):
                continue
            types = list(options(args, "--crate-type"))
            if not types:
                continue
            if "proc-macro" in types:
                if name in local:
                    raise ValueError(f"Unexpected application procedural macro {name}")
                for path in Path(out).glob(name + "-*.wasm"):
                    include("/deps/" + path.name, path)
                continue
            if next(options(args, "--target"), "") != TARGET:
                continue
            if name not in local:
                for path in Path(out).glob("lib" + name + "*.rlib"):
                    if path.stem != "lib" + name and not path.stem.startswith("lib" + name + "-"):
                        continue
                    if name in PROFILES:
                        profiles[name] = args
                        destinations[name] = path.name
                    else:
                        # Ordinary Cargo dependencies include their own metadata.
                        include("/deps/" + path.name, path)
                continue
            key = local[name]
            root = ROOTS[key]
            manifest = user / "Tickets" / root / "Cargo.toml"
            # The crate's [lib] path is relative to its Cargo.toml. Named
            # application sources may be siblings of the crate directory.
            # Resolve both paths before comparing with Cargo's rustc input.
            doc = tomllib.loads(manifest.read_text())
            source = doc.get("lib", {}).get("path", "src/lib.rs")
            entry = (manifest.parent / source).resolve(strict=True)
            if Path(source).is_absolute() or not entry.is_relative_to(user / "Tickets"):
                raise ValueError(f"Library outside Tickets for {key}")
            if not any((Path(r["cwd"]) / a).resolve() == entry
                       for a in args if a.endswith(".rs")):
                raise ValueError(f"Unexpected crate entry for {key}")
            externs = {}
            for value in options(args, "--extern"):
                alias, delim, filename = value.partition("=")
                if not delim or not alias.isidentifier():
                    raise ValueError("Unsupported extern " + value)
                if alias in local:
                    externs[alias] = "@" + local[alias]
                else:
                    out_file = Path(filename)
                    if out_file.suffix == ".rmeta":
                        out_file = out_file.with_suffix(".rlib")
                    externs[alias] = out_file.name
                    external.add(out_file.name)
            edition = next(options(args, "--edition"), workspace["workspace"]["package"]["edition"])
            expected = {k.replace("-", "_") for k in doc["dependencies"]}
            if expected != set(externs) or doc["package"]["name"] != key:
                raise ValueError(f"Cargo graph and manifest disagree for {key}")
            crates[key] = dict(root=root, entry=source, edition=edition,
                               types=["rlib" if t == "lib" else t for t in types],
                               externs=externs, cfg=list(options(args, "--cfg")),
                               manifestSha256=sha(manifest))
    compiler_sha = sha(Path(cfg["compiler"]))
    missing = set(ROOTS) - crates.keys()
    missing.update(name for name in external if "/deps/" + name not in files
                   and name not in destinations.values())
    if missing:
        raise ValueError(f"SDK dependencies are missing: {sorted(missing)}")
    if set(profiles) != PROFILES.keys():
        raise ValueError("Incomplete platform library build")
    config = sdk_recipe(checkout, compiler_sha, files, profiles, destinations)
    stage = compile_sdk_libraries(checkout, store, config)
    for name in PROFILES:
        include("/deps/" + destinations[name], stage / destinations[name])
    if set(path.name for path in store.iterdir()) != {f["sha256"] for f in files.values()}:
        raise ValueError("The dependency store contains stale entries. Use a fresh --output directory.")
    manifest = dict(version=1, target=TARGET, crates=crates, compilerSha256=compiler_sha, libraryProfiles=config["crates"],
                    packageManifestSha256=sha(user / "Tickets/Cargo.toml"),
                    files=sorted(files.values(), key=lambda f:f["path"]))
    data = json.dumps(manifest, indent=2, sort_keys=True) + "\n"
    temporary = output / "manifest.json.new"
    temporary.write_text(data)
    temporary.replace(output / "manifest.json")
    print(f"Packed {len(files)} SDK inputs, {sum(x['size'] for x in files.values())} bytes",
          f"and {len(crates)} crate recipes")
    print("Manifest SHA-256", sha(output / "manifest.json"))


def refresh_libraries(checkout, source, output):
    """Rebuild the platform against an unchanged, reviewed dependency graph."""
    if output.exists() and any(output.iterdir()):
        raise ValueError("Use a new --output directory")
    manifest = json.loads((source / "manifest.json").read_bytes())
    compiler = Path(__file__).resolve().parent / "sdk/rust/rustc.wasm"
    if manifest["compilerSha256"] != sha(compiler) or manifest["target"] != TARGET:
        raise ValueError("Compiler or target changed. Prepare a full Cargo pack.")
    previous = manifest["libraryProfiles"]
    if set(previous) != PLATFORM.keys():
        raise ValueError("New platform recipe required. Prepare a full Cargo pack.")
    # Read only dependency coordinates, never compiler options or source paths
    # from an older profile. A new SDK is allowed to tune its optimization.
    recipes = {}
    for name, profile in PROFILES.items():
        spec = previous[name]
        recipes[name] = dict(**profile, cfg=spec["cfg"], externs=spec["externs"],
                             filename=spec["filename"])
    paths = {"/deps/" + r["filename"] for r in recipes.values()}
    pinned = {r["path"]: r for r in manifest["files"]}
    if len(paths) != len(PLATFORM) or not paths <= pinned.keys():
        raise ValueError("Missing or duplicate platform library")
    files = {k: v for k, v in pinned.items() if k not in paths}
    # Use the same workspace environment as a fresh build.
    config = dict(compilerSha256=manifest["compilerSha256"], env=package_env(checkout),
                  crates=recipes, files=sorted(files.values(), key=lambda f: f["path"]))
    compiled = compile_sdk_libraries(checkout, source / "files", config)
    store = output / "files"
    store.mkdir(parents=True)
    for entry in manifest["files"]:
        file = (compiled / Path(entry["path"]).name if entry["path"] in paths else
                source / "files" / entry["sha256"])
        digest = sha(file)
        if entry["path"] not in paths and digest != entry["sha256"]:
            raise ValueError("Changed input " + entry["path"])
        destination = store / digest
        shutil.copyfile(file, destination)
        entry.update(sha256=digest, size=destination.stat().st_size)
    manifest["libraryProfiles"] = recipes
    (output / "manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("checkout", type=Path, help="Psibase checkout")
    p.add_argument("--psiserve", type=Path, default=Path.home() / "psiserve")
    p.add_argument("--jobs", type=int, default=8)
    p.add_argument("--output", type=Path, default=WORK / "pack")
    mode = p.add_mutually_exclusive_group()
    mode.add_argument("--refresh-libraries", type=Path, metavar="CARGO_PACK",
                      help="Recompile only the profiled crates of an existing LTO pack")
    mode.add_argument("--reuse", action="store_true", help="Reuse Cargo's invocation log and rerun the JS compiler host")
    a = p.parse_args()
    checkout = a.checkout.resolve(strict=True)
    if a.refresh_libraries:
        refresh_libraries(checkout, a.refresh_libraries.resolve(strict=True), a.output.resolve())
        raise SystemExit
    if not a.reuse:
        env = setup(a.psiserve.resolve(strict=True), checkout)
        cargo(checkout, env, a.jobs)
    build_pack(checkout, a.output.resolve())
