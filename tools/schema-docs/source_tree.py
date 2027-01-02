"""What the SOURCE TREE says of a service where its declared schema is silent (tools/schema-docs).

The declared schema stays the basis for types. This reads the tree for what no schema carries: which
implementations of a service exist and which one the build ships, the doc comment of each action, the
dispatcher's HTTP routes, a GraphQL root served from source, and (through the checked-in table
source-sites.json) where UI events are emitted and how they are packed. Everything taken from here is
labelled with path:line by the caller, and nothing is interpreted: a comment is quoted, code is shown as
it stands.

Standard library only. Paths are relative to the tree's root.
"""
import json
import os
import re

SKIP_DIRS = {"target", "node_modules", "build", "external", ".git", "dist", ".yarn"}
RUST_SERVICE = re.compile(r"#\[\s*(?:psibase::|crate::)?service\s*\(([^\]]*?)\)\s*\]", re.S)
RUST_NAME = re.compile(r"\bname\s*=\s*\"([^\"]+)\"")
RUST_INTERFACE = re.compile(r"\binterface\s*=\s*\"([^\"]+)\"")
RUST_COMMENT_LINE = re.compile(r"(?m)^[ \t]*//.*$")
CARGO_PACKAGE_NAME = re.compile(r"(?ms)^\[package\].*?^name\s*=\s*\"([^\"]+)\"")
CPP_SERVICE = re.compile(r"\bservice\s*=\s*(?:psibase::)?AccountNumber\s*[({]\s*\"([^\"]+)\"")
# `service = Other::constant;`: the account is whatever that constant is (found by its name).
CPP_SERVICE_BY_NAME = re.compile(r"\bstatic\s+constexpr\s+auto\s+service\s*=\s*([\w:]+)\s*;")
CPP_ACCOUNT_CONSTANT = re.compile(r"\b(\w+)\s*=\s*(?:psibase::)?AccountNumber\s*[({]\s*\"([^\"]+)\"")
RUST_ACTION = re.compile(r"#\[action\]\s*(?:#\[[^\]]*\]\s*)*(?:pub\s+)?fn\s+(\w+)")
CPP_METHOD = re.compile(r"\bmethod\(\s*(\w+)")
EMIT_CALL = re.compile(r"\b(?:native_raw::emitEvent|emitUiEvent|emitPublicUiEvent|emit_ui_event|emit_public_ui_event)\s*\(")
ROUTE = re.compile(r"\"(/[A-Za-z0-9_\-./{}:*?=&%]*)\"")
ROUTE_LINE = re.compile(r"target|path|route|=>|starts_with|strip_prefix|startsWith|endpoint", re.I)
METHODS = re.compile(r"\"(GET|POST|PUT|DELETE|HEAD|OPTIONS|PATCH)\"")
GRAPHQL_ROOT = re.compile(r"\b(serveGraphQL|serve_graphql|serve_pql|serve_graphql_or_pql)\s*\(")


class Implementation:
    def __init__(self, language, name, path, line, directory, interface=""):
        # Why this is only the service's interface, as other code calls it, and not an implementation
        # ("": it is an implementation).
        self.interface = interface
        self.language = language    # "Rust" or "C++"
        self.name = name            # the name the source gives the service
        self.path = path            # the file that declares it
        self.line = line
        self.dir = directory        # the crate (Rust) or the package's folder (C++)
        self.declared_at = None     # (path, line) of the module it names as its `interface`, if in the tree
        self.shipped = None         # True, False, or None: the build files do not say
        self.why = ""


class Tree:
    def __init__(self, root):
        self.root = root
        self.files = {}             # path -> lines, read on demand
        self.rust, self.cpp = {}, {}
        self.cargo_paths, self.cmake_services = [], {}
        self.scan()

    # ---- reading

    def lines(self, path):
        if path not in self.files:
            try:
                with open(os.path.join(self.root, path), encoding="utf-8", errors="replace") as f:
                    self.files[path] = f.read().split("\n")
            except OSError:
                self.files[path] = []
        return self.files[path]

    def walk(self, top, suffixes):
        start = os.path.join(self.root, top)
        for directory, dirs, files in os.walk(start):
            dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
            for f in sorted(files):
                if f.endswith(suffixes):
                    yield os.path.relpath(os.path.join(directory, f), self.root)

    def scan(self):
        constants, indirect = {}, []
        self.rust_interfaces = set()
        self.rust_implements = {}
        for top in ("packages", "rust", "services", "programs"):
            if not os.path.isdir(os.path.join(self.root, top)):
                continue
            for path in self.walk(top, (".rs", ".hpp", ".h")):
                text = "\n".join(self.lines(path))
                if path.endswith(".rs"):
                    text = RUST_COMMENT_LINE.sub("", text)
                    for found in RUST_SERVICE.finditer(text):
                        name = RUST_NAME.search(found.group(1))
                        if name:
                            line = text.count("\n", 0, found.start()) + 1
                            self.rust.setdefault(name.group(1), []).append((path, line))
                            if re.search(r"\bdispatch\s*=\s*false", found.group(1)):
                                self.rust_interfaces.add((path, line))
                            interface = RUST_INTERFACE.search(found.group(1))
                            if interface:
                                self.rust_implements[(path, line)] = interface.group(1)
                elif "/include/" in "/" + path:
                    for found in CPP_ACCOUNT_CONSTANT.finditer(text):
                        if found.group(1) != "service":
                            constants.setdefault(found.group(1), found.group(2))
                    for found in CPP_SERVICE.finditer(text):
                        self.cpp.setdefault(found.group(1), []).append((path, text.count("\n", 0, found.start()) + 1))
                    for found in CPP_SERVICE_BY_NAME.finditer(text):
                        indirect.append((found.group(1).split("::")[-1], path, text.count("\n", 0, found.start()) + 1))
        for constant, path, line in indirect:
            if constant in constants:
                self.cpp.setdefault(constants[constant], []).append((path, line))
        # What the build files package: `cargo_psibase_package(PATH <dir>)` builds the Rust services under
        # <dir>; `psibase_package(... SERVICE <account> WASM <file>)` packs that file as the account's code.
        for path in list(self.walk("", ("CMakeLists.txt", ".cmake"))):
            text = re.sub(r"(?m)#.*$", "", "\n".join(self.lines(path)))
            for block in re.finditer(r"\bcargo_psibase_package\s*\(([^)]*)\)", text):
                at = re.search(r"\bPATH\s+(\S+)", block.group(1))
                if at:
                    self.cargo_paths.append(at.group(1).rstrip("/"))
            for block in re.finditer(r"\bpsibase_package\s*\(((?:[^()]|\([^()]*\))*)\)", text):
                words = block.group(1).split()
                account = None
                for i, word in enumerate(words):
                    if word == "SERVICE" and i + 1 < len(words):
                        account = words[i + 1]
                    elif word == "WASM" and account and i + 1 < len(words):
                        self.cmake_services[account] = (words[i + 1], path)

    # ---- implementations

    def crate_of(self, path):
        directory = os.path.dirname(path)
        while directory and not os.path.exists(os.path.join(self.root, directory, "Cargo.toml")):
            directory = os.path.dirname(directory)
        return directory

    def crate_name(self, directory):
        """The name Rust code calls the crate in `directory` by."""
        found = CARGO_PACKAGE_NAME.search("\n".join(self.lines(os.path.join(directory, "Cargo.toml"))))
        return found.group(1).replace("-", "_") if found else ""

    def declaration_of(self, name, path, line):
        """(path, line) of the module that the service module at path:line names as its `interface`,
        or None: it names none, or the module is not in the tree."""
        interface = self.rust_implements.get((path, line))
        if not interface:
            return None
        crate = interface.lstrip(":").split("::")[0]
        for other in self.rust.get(name, []):
            if other == (path, line) or other not in self.rust_interfaces:
                continue
            directory = self.crate_of(other[0])
            if crate == "crate":
                same = directory == self.crate_of(path)
            else:
                same = self.crate_name(directory) == crate
            if same:
                return other
        return None

    def implementations(self, account, names):
        """Every implementation of the service in the tree. names: the account, and any other name a
        package exports it under."""
        found = []
        for name in names:
            for path, line in self.rust.get(name, []):
                found.append(Implementation("Rust", name, path, line, self.crate_of(path),
                                            "its `service` attribute says `dispatch = false`: the calls other Rust code makes, not the service" if (path, line) in self.rust_interfaces else ""))
                found[-1].declared_at = self.declaration_of(name, path, line)
            for path, line in self.cpp.get(name, []):
                directory = path.split("/include/")[0]
                dispatched = any("PSIBASE_DISPATCH" in "\n".join(self.lines(p)) for p in self.walk(directory, (".cpp",)))
                found.append(Implementation("C++", name, path, line, directory,
                                            "" if dispatched else "a header with no `PSIBASE_DISPATCH` in a `.cpp` of `%s`: the calls other C++ code makes, not the service" % directory))
        # (A test's or an example's copy of the name is not the service: left out when another exists.)
        real = [i for i in found if not re.search(r"(^|/)(tests?|examples?|test_[a-z_]+|doc)(/|$)", i.path)]
        found = real or found
        packed = self.cmake_services.get(account)
        for i in found:
            if i.interface:
                i.shipped, i.why = False, i.interface
                continue
            if i.language == "Rust":
                if any(i.dir == p or i.dir.startswith(p + "/") for p in self.cargo_paths):
                    i.shipped, i.why = True, "`cargo_psibase_package(PATH %s)` builds it into the package" % next(p for p in self.cargo_paths if i.dir == p or i.dir.startswith(p + "/"))
                elif packed and "wasm32" in packed[0]:
                    i.shipped, i.why = True, "`psibase_package` packs `%s` for the account (%s)" % packed
                elif packed:
                    i.shipped, i.why = False, "`psibase_package` packs `%s` for the account (%s), which is not a cargo output" % packed
            else:
                if packed and "wasm32" not in packed[0]:
                    i.shipped, i.why = True, "`psibase_package` packs `%s` for the account (%s)" % packed
                elif packed or any(r.shipped for r in found if r.language == "Rust" and not r.interface):
                    i.shipped, i.why = False, "the package's code is the Rust build's"
        # (An interface is listed last.)
        found.sort(key=lambda i: bool(i.interface))
        if sum(1 for i in found if i.shipped) == 0:
            for i in found:
                if i.shipped is None:
                    i.why = "no `psibase_package` or `cargo_psibase_package` entry of the build files names this account or its folder"
        for i in found:
            if i.declared_at:
                i.why += "%sits actions are declared by the `interface` it names, `%s:%d`" % ("; " if i.why else "", i.declared_at[0], i.declared_at[1])
        return found

    # ---- actions and their comments

    def comment_above(self, lines, index):
        """The comment lines directly above line `index` (0-based), outermost first; and where they start."""
        out = []
        i = index - 1
        while i >= 0 and (lines[i].strip().startswith("#[") or lines[i].strip() == ""):
            if lines[i].strip() == "":
                break
            i -= 1
        while i >= 0 and re.match(r"\s*//[/!]?", lines[i]):
            out.append(re.sub(r"^\s*//[/!]?\s?", "", lines[i]).rstrip())
            i -= 1
        return list(reversed(out))

    def actions(self, impl):
        """{action name: (path, line, [comment lines])} as the implementation's source declares them:
        the source of the module it names as its `interface`, where it names one."""
        found = {}
        if impl.declared_at:
            path, line = impl.declared_at
            return self.actions(Implementation("Rust", impl.name, path, line, self.crate_of(path)))
        if impl.language == "Rust":
            for path in self.walk(os.path.join(impl.dir, "src") if os.path.isdir(os.path.join(self.root, impl.dir, "src")) else impl.dir, (".rs",)):
                lines = self.lines(path)
                text = "\n".join(lines)
                decls = sorted(line for name, sites in self.rust.items() for p, line in sites if p == path)
                for at in RUST_ACTION.finditer(text):
                    line = text.count("\n", 0, at.start()) + 1
                    # (In a file that declares several services, an action is the service's above it.)
                    if path == impl.path and len(decls) > 1:
                        owner = max([d for d in decls if d <= line], default=None)
                        if owner != impl.line:
                            continue
                    elif path != impl.path and len({p for sites in self.rust.values() for p, _ in sites if self.crate_of(p) == impl.dir}) > 1:
                        continue
                    fn_line = text.count("\n", 0, at.end()) + 1
                    found.setdefault(at.group(1), (path, fn_line, self.comment_above(lines, line - 1)))
        else:
            lines = self.lines(impl.path)
            text = "\n".join(lines)
            # The actions are the `method(...)` entries of the reflection of the class that holds the
            # service's account (a header reflects its events and other interfaces too).
            owner = None
            for at in re.finditer(r"\b(?:struct|class)\s+(\w+)", "\n".join(lines[:impl.line])):
                owner = at.group(1)
            reflected = text
            if owner:
                at = re.search(r"PSIO_REFLECT\(\s*%s\s*," % re.escape(owner), text)
                if at:
                    depth, end = 0, at.start()
                    for end in range(at.start(), len(text)):
                        depth += (text[end] == "(") - (text[end] == ")")
                        if depth == 0 and end > at.end():
                            break
                    reflected = text[at.start():end]
            for name in CPP_METHOD.findall(reflected):
                for i, line in enumerate(lines):
                    if re.search(r"\b%s\s*\(" % re.escape(name), line) and "method(" not in line and not line.strip().startswith("//"):
                        found.setdefault(name, (impl.path, i + 1, self.comment_above(lines, i)))
                        break
                found.setdefault(name, (impl.path, 0, []))
        return found

    # ---- routes, GraphQL roots, emit calls: found by pattern in the implementation's files

    def impl_files(self, impl):
        if impl.language == "Rust":
            return list(self.walk(impl.dir, (".rs",)))
        return [p for p in self.walk(impl.dir, (".cpp", ".hpp", ".h")) if "/test" not in p]

    def routes(self, impl):
        """[(path literal, methods near it, path, line, comment above)] of the dispatcher's source."""
        out, seen = [], set()
        for path in self.impl_files(impl):
            if re.search(r"(^|/)tests?(/|\.rs$)|_tests?\.rs$|/test/", path):
                continue
            lines = self.lines(path)
            for i, line in enumerate(lines):
                if line.strip().startswith("//") or not ROUTE_LINE.search(line):
                    continue
                for route in ROUTE.findall(line):
                    if route in ("/", "//") or (path, route) in seen:
                        continue
                    seen.add((path, route))
                    near = " ".join(lines[i:i + 4])
                    out.append((route, sorted(set(METHODS.findall(near))), path, i + 1, self.comment_above(lines, i)))
        return out

    def graphql_roots(self, impl):
        out = []
        for path in self.impl_files(impl):
            for i, line in enumerate(self.lines(path)):
                if GRAPHQL_ROOT.search(line) and not line.strip().startswith("//") and not re.search(r"\bfn\s+serve_|^\s*(inline|template|auto|std::)", line):
                    out.append((path, i + 1, line.strip()))
        return out

    def emit_calls(self, impl):
        out = []
        for path in self.impl_files(impl):
            if re.search(r"(^|/)tests?(/|\.rs$)|_tests?\.rs$|/test/", path):
                continue
            for i, line in enumerate(self.lines(path)):
                if EMIT_CALL.search(line) and not line.strip().startswith("//"):
                    out.append((path, i + 1))
        return out

    # ---- excerpts

    def excerpt(self, path, line, limit=40, before=0, plain=False):
        """The source from `line`: the block that opens there, to its closing brace (or `limit` lines)."""
        lines = self.lines(path)
        start = max(0, line - 1 - before)
        out, depth, opened = [], 0, False
        for i in range(start, min(len(lines), start + limit + before)):
            out.append(lines[i])
            if plain:
                continue
            if i >= line - 1:
                depth += lines[i].count("{") - lines[i].count("}")
                opened = opened or "{" in lines[i]
                if opened and depth <= 0:
                    break
        cut = not plain and (not opened or depth > 0)
        return out, cut


def read_sites(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)
