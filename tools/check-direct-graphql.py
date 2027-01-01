#!/usr/bin/env python3
"""The direct-GraphQL check: what the source tree still holds of direct GraphQL use, held to a list.

    check-direct-graphql.py <tree> [--known FILE] [--base FILE] [--write-known FILE] [--places]
                            [--pages DIR]... [--built NAME]... [--client-plugins DIR]...

THE RULE IT KEEPS: queries go through client plugins. A page does not fetch `/graphql` itself, and a
plugin does not send GraphQL text. What the tree still holds of either is listed
(tools/direct-graphql/known.txt), and the list only shrinks.

Reads SOURCE TEXT ONLY, never a built file: the tracked files of <tree> where <tree> is the top of a git
checkout; where it is not, every file under it but those of a hidden folder and of a folder that holds
a CMakeCache.txt. It counts, a file at a time, in three groups:

  pages     page sources that spell the address `/graphql` (or the string `graphql` alone, which is
            the address without its slash), or call a helper that sends a GraphQL request
  plugins   plugin sources that call the old plugin library's sender, make a body as GraphQL text, or
            spell the address as a page may
  doors     a host's door for a plugin's read: where a read that went through a client plugin still
            ends at `/graphql`

and holds the counts to the list: a file has exactly the count its line says (more fails; fewer fails
too, until the list is lowered); a file without a line has none; the list's totals are the numbers of
CEILING below, no more and no fewer (the list beside the check: a list given with --known is another
tree's, and has no ceiling here), and within --base FILE (an older list) when one is given. It prints
the table and the totals, and exits 0 when the rule holds, 1 when it does not, 2 on an argument, a
list or a tree it cannot read (a git checkout where git cannot be run is such a tree).
--write-known FILE writes the list the tree would hold to (nothing is judged then). --places prints
every counted line.

For a tree laid out otherwise, each of these may be given more than once. A DIR is a folder by its
path from the top of the tree (`.` is the tree itself). One that is not there is an argument the check
cannot read, and so is one under which nothing would be read (spelled in another letter case than the
folder's own, a link, or in a folder that is never read):

  --pages DIR            its sources are read as page sources, beside the built-in folders
  --built NAME           a folder of this name is never read, beside the built-in names
  --client-plugins DIR   its sources are read as a client plugin's, beside the built-in rule

With none of them, what is read is what the constants below say. Exactly what is and is not counted,
and what the check cannot see, is in tools/direct-graphql/README.md.

Python 3, standard library only (run it with -I).
"""
import collections
import os
import re
import subprocess
import sys

PAGES, PLUGINS, DOORS = "pages", "plugins", "doors"
GROUPS = [PAGES, PLUGINS, DOORS]
TITLE = {
    PAGES: "pages that ask /graphql themselves",
    PLUGINS: "plugins that send GraphQL text",
    DOORS: "a host's door for a plugin's read",
}
# What a group is, as the list says it under the group's heading.
SAID = {
    PAGES: [
        "A page source that spells the address `/graphql` (or the string `graphql` alone, which is",
        "the address without its slash), or calls a helper that sends a GraphQL request for it.",
        "The count of a file is all of them together.",
    ],
    PLUGINS: [
        "A plugin source that sends GraphQL text itself: a call of the old plugin library's sender,",
        "a body made as GraphQL text, or the address, spelled as a page may spell it. A client",
        "plugin that reads through its host is not one of these; one that posts to `/graphql`",
        "itself is.",
    ],
    DOORS: [
        "NOT a page that went round its client plugin. Here a read that DID go through a client",
        "plugin is sent on by the host, and still ends at `/graphql` where the service publishes no",
        "PQL schema. These stay until the services behind them publish one.",
    ],
}

# What the list says of one file, above its line: where a counted place is not what its group's
# heading says it is.
SAID_OF_A_FILE = {
    "rust/psicl/src/driver.rs": [
        "(One place of this file is no plugin's read: the development switch `to_break`, set by",
        "PSICL_BREAK_QUERY, sends a query the service refuses to `/graphql`. It is part of the",
        "program people run, so it is counted; it stays whatever the services publish.)",
    ],
}

# THE CEILING ("only shrink"): the totals of the list beside the check, a group at a time, and always
# the same numbers as that list's. A list that totals more in a group fails: a place was added. One
# that totals fewer fails too, until the number here is lowered in the same change: so a place that
# went cannot come back under an old ceiling, and no group's total goes up unless a number on the line
# below goes up. Raising one is a change to the check, and is reviewed as one.
# It is the ceiling of OWN_LIST, the list beside the check, and of no other: a list given with --known
# is another tree's.
CEILING = {PAGES: 36, PLUGINS: 39, DOORS: 5}
OWN_LIST = os.path.join(os.path.dirname(os.path.abspath(__file__)), "direct-graphql", "known.txt")

# ----------------------------------------------------------------------------------------------------
# Which files are read, and as what

PAGE_ENDINGS = (".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts")
PAGE_ROOTS = ("packages/", "examples/", "package-templates/")

# Never read: what is built, fetched or kept from before.
LEFT_OUT_FOLDERS = {
    "node_modules", "dist", "build", "target", "external", "archived", "vendor", "vendored", "third_party",
    "generated", "pkg",
}
# Never read: tests and what they are fed.
TEST_FOLDERS = {"test", "tests", "e2e", "__tests__", "fixtures", "__fixtures__", "mocks", "__mocks__"}
TEST_NAME = re.compile(r"(\.(test|spec)\.[a-z]+$)|(^tests?\.rs$)|(_tests?\.rs$)")
LEFT_OUT_NAME = re.compile(r"(\.d\.ts$)|(\.min\.js$)|(^\.pnp\.)|(^bindings\.rs$)")

# A host's door for a plugin's read. The page host's, by file: every other file of that page is a page
# source. The terminal client's host and the broker, by folder.
DOOR_PAGE_FILES = {
    "packages/user/Supervisor/ui/src/host/deps.ts",
    "packages/user/Supervisor/ui/src/host/events.ts",
    "packages/user/Supervisor/ui/src/host/pql.ts",
}
DOOR_RUST_FOLDERS = ("rust/psicl/", "rust/psibase_broker/")

# The kinds of source, in the order the table and the list show them.
KINDS = ["a page", "an old plugin", "the old plugin library", "a client plugin", "the client plugin library", "a host"]

OLD_LIBRARY = "rust/psibase_plugin/"
CLIENT_LIBRARY = "rust/psibase_client_plugin/"
# A client plugin is a folder named `client-plugin` (its terminal view: `cli-view`), a folder whose name
# ends in one of those after a `-` (`shop-client-plugin`), and this one.
CLIENT_FOLDERS = {"client-plugin", "cli-view"}
CLIENT_FOLDER_ENDINGS = ("-client-plugin", "-cli-view")
CLIENT_OTHER = ("packages/local/XFiles/client/",)

# What the switches add to what is read: more folders of page sources (--pages), more names of folders
# that are never read (--built), more folders of client plugin sources (--client-plugins). A folder is
# kept as the beginning its files' paths have: `home/ui/`, and "" for the tree itself.
Also = collections.namedtuple("Also", "pages built client_plugins")
NOTHING_MORE = Also((), (), ())


def kind_of(path, also=NOTHING_MORE):
    """(group, what kind of source) of a file by its path from the top of the tree; None: not read."""
    parts = path.split("/")
    folders, name = parts[:-1], parts[-1]
    if any(f in LEFT_OUT_FOLDERS or f in TEST_FOLDERS or f in also.built for f in folders):
        return None
    if TEST_NAME.search(name) or LEFT_OUT_NAME.search(name):
        return None
    if name.endswith(".rs"):
        if path.startswith(DOOR_RUST_FOLDERS):
            return DOORS, "a host"
        if path.startswith(OLD_LIBRARY):
            return PLUGINS, "the old plugin library"
        if path.startswith(CLIENT_LIBRARY):
            return PLUGINS, "the client plugin library"
        if any(f in CLIENT_FOLDERS or f.endswith(CLIENT_FOLDER_ENDINGS) for f in folders):
            return PLUGINS, "a client plugin"
        if path.startswith(CLIENT_OTHER + also.client_plugins):
            return PLUGINS, "a client plugin"
        if "plugin" in folders:
            return PLUGINS, "an old plugin"
        return None
    if name.endswith(PAGE_ENDINGS) and path.startswith(PAGE_ROOTS + also.pages):
        if path in DOOR_PAGE_FILES:
            return DOORS, "a host"
        return PAGES, "a page"
    return None


def is_checkout(tree):
    """Whether the tree is the top of a git checkout: then its tracked files are what is read."""
    return os.path.exists(os.path.join(tree, ".git"))


def entered(folder, name):
    """Whether the folder `name` of `folder` is entered where a tree is walked: not a hidden folder (a
    tool's own), and not one that holds a CMakeCache.txt (a build folder)."""
    return not name.startswith(".") and not os.path.exists(os.path.join(folder, name, "CMakeCache.txt"))


def folder_of(tree, given, built=()):
    """A folder given by its path from the top of the tree, as the beginning its files' paths have
    ("" for `.`, the tree itself); ValueError for what is no folder of the tree, and for a folder the
    file system finds and under which nothing would be read. built: the names given with --built."""
    parts = [p for p in given.replace(os.sep, "/").split("/") if p not in ("", ".")]
    if not given or os.path.isabs(given) or ".." in parts or not os.path.isdir(os.path.join(tree, *parts)):
        raise ValueError("`%s` is not a folder of the tree, by its path from the top of %s" % (given, tree))
    # The tree's files are known by their paths as the tree spells them, and these begin with no path
    # that is spelled otherwise, leads through a link, or lies in a folder that is never read. Such a
    # folder would be read as nothing, and the run would pass in silence: it is said instead.
    nothing = "`%s` is a folder under which nothing would be read: " % given
    at = tree
    for part in parts:
        names = os.listdir(at)
        if part not in names:
            own = [name for name in names if name.lower() == part.lower()]
            raise ValueError(nothing + "`%s` is not how the folder is spelled%s, and files are read by their paths as the tree spells them" % (
                part, " (it is `%s`)" % own[0] if own else ""))
        if os.path.islink(os.path.join(at, part)):
            raise ValueError(nothing + "`%s` is a link, and no file is read through a link (give the folder it leads to)" % part)
        if part in LEFT_OUT_FOLDERS or part in TEST_FOLDERS or part in built:
            raise ValueError(nothing + "a folder named `%s` is never read" % part)
        if not is_checkout(tree) and not entered(at, part):
            raise ValueError(nothing + "`%s` is a hidden folder or a build folder, and the tree is no git checkout: such a folder is not entered" % part)
        at = os.path.join(at, part)
    return "/".join(parts) + "/" if parts else ""


def name_of(given):
    """The name of a folder, as given; ValueError for what is a path or no name."""
    if not given or "/" in given or os.sep in given or given in (".", ".."):
        raise ValueError("`%s` is not the name of a folder: a name, not a path" % given)
    return given


def switches_of(also):
    """The switches that gave `also`, as the words of a command line."""
    out = []
    for folder in also.pages:
        out += ["--pages", folder.rstrip("/") or "."]
    for name in also.built:
        out += ["--built", name]
    for folder in also.client_plugins:
        out += ["--client-plugins", folder.rstrip("/") or "."]
    return out


def said_of(also):
    """What the switches added, as lines under the table's first; none where no switch was given."""
    def folders(given):
        return ", ".join(folder.rstrip("/") or ". (the whole tree)" for folder in given)

    lines = []
    if also.pages:
        lines.append("  also read as page sources: %s" % folders(also.pages))
    if also.client_plugins:
        lines.append("  also read as client plugins: %s" % folders(also.client_plugins))
    if also.built:
        lines.append("  also never read: a folder named %s" % " or ".join(also.built))
    return lines


def owner_of(path):
    """The folder a file is listed under."""
    parts = path.split("/")
    deep = 3 if parts[0] == "packages" and parts[1:2] and parts[1] in ("local", "system", "user") else 2
    return "/".join(parts[:min(deep, len(parts) - 1)]) or "."


# git is asked about the tree the check was handed. A hook, and a command git starts, are handed the
# first three by git, and with them `git -C <tree>` answers for the checkout the caller was started in.
# The last two name another checkout's store: with one that is not there, git does not run in the tree.
NOT_HANDED_TO_GIT = ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR")


def files_of(tree):
    """(paths from the top of the tree, how they were found)."""
    if is_checkout(tree):
        # (Where git cannot say what is tracked the check stops, exit 2. To walk the folder then would
        # read what is not tracked, and to pass would say the rule holds of a tree nobody read.)
        cannot = "%s is a git checkout, and the check reads a checkout's tracked files: " % tree
        try:
            found = subprocess.run(
                ["git", "-C", tree, "ls-files", "-z"], stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                env={name: value for name, value in os.environ.items() if name not in NOT_HANDED_TO_GIT})
        except OSError as e:
            raise OSError(cannot + "git could not be run (%s)" % e)
        if found.returncode != 0:
            raise OSError(cannot + "`git ls-files` failed there (%s)" % found.stderr.decode("utf-8", "replace").strip())
        return [p for p in found.stdout.decode("utf-8", "replace").split("\0") if p], "the tracked files"
    paths = []
    for folder, folders, names in os.walk(tree):
        folders[:] = sorted(f for f in folders if entered(folder, f))
        for name in sorted(names):
            paths.append(os.path.relpath(os.path.join(folder, name), tree).replace(os.sep, "/"))
    return paths, "every file under it but hidden folders and build folders (not the top of a git checkout)"


# ----------------------------------------------------------------------------------------------------
# The code of a file: its text without the lines that are only comment, and without a Rust test module


def cut_comment(line, quotes):
    """The line up to a `//` that is not inside a string."""
    quote, i = None, 0
    while i < len(line):
        c = line[i]
        if quote:
            if c == "\\":
                i += 2
                continue
            if c == quote:
                quote = None
        elif c in quotes:
            quote = c
        elif c == "/" and line[i + 1:i + 2] == "/":
            return line[:i]
        i += 1
    return line


TEST_MODULE = re.compile(r"^(\s*)#\[cfg\(test\)\]\s*((pub(\([^)]*\))?\s+)?mod\s+\w+\s*\{)?\s*$")
MODULE_OPENS = re.compile(r"^\s*(pub(\([^)]*\))?\s+)?mod\s+\w+\s*\{\s*$")
ATTRIBUTE = re.compile(r"^\s*#\[.*\]\s*$")
# A raw string opens: `r"`, `r#"`, and as a byte string or a C string, `br"`, `cr#"`. (A string that is
# not raw opens with its quote, whatever letter stands before it: `"`, `b"`, `c"`.)
RAW_STRING = re.compile(r"[bc]?r(#*)\"")


def only_code(lines):
    """The lines of Rust text with all that is not code made blank, a column for a column. The state is
    run from the top of the text, so a line is known to stand in code, or not, wherever it stands.

    Not code: a string (`"..."`, over lines too; a raw one, `r#"..."#`, and `br`, `cr` as `r`), a
    character (`'{'`), a comment (`//`; `/* */`, which nests)."""
    out = []
    comment = 0
    # In a string: what closes it (`"`; `"#`, `"##` for a raw one), and whether a backslash escapes there.
    closer, escapes = None, False
    for line in lines:
        kept, i = [" "] * len(line), 0
        while i < len(line):
            c = line[i]
            if comment:
                if line.startswith("*/", i):
                    comment, i = comment - 1, i + 1
                elif line.startswith("/*", i):
                    comment, i = comment + 1, i + 1
            elif closer:
                if escapes and c == "\\":
                    i += 1
                elif line.startswith(closer, i):
                    i, closer = i + len(closer) - 1, None
            elif line.startswith("//", i):
                break
            elif line.startswith("/*", i):
                comment, i = 1, i + 1
            elif c == '"':
                closer, escapes = '"', True
            elif c in "rbc" and not (i and (line[i - 1].isalnum() or line[i - 1] == "_")) and RAW_STRING.match(line, i):
                raw = RAW_STRING.match(line, i)
                closer, escapes, i = '"' + raw.group(1), False, raw.end() - 1
            elif c == "'":
                # A character is passed over, whatever it is (a brace, a quote, an escaped one); a
                # lifetime is one mark and no more.
                if line[i + 1:i + 2] == "\\":
                    ends = line.find("'", i + 3)
                    i = ends if ends >= 0 else len(line)
                elif line[i + 2:i + 3] == "'":
                    i += 2
            else:
                kept[i] = c
            i += 1
        out.append("".join(kept))
    return out


def all_code(code_line, line):
    """Whether what is read of a line is code, all of it. line: the line as it is read (blank up to the
    column it is read from); code_line: that line of the file as only_code gives it."""
    return code_line[len(line) - len(line.lstrip()):].rstrip() == line.strip()


def closes_at(code, opens):
    """(line, column after it) of the `}` that closes the first `{` of line `opens`; None where the text
    ends before it closes. code: the lines as only_code gives them, so that only a brace that is code
    is counted."""
    depth = 0
    for n in range(opens, len(code)):
        for brace in re.finditer(r"[{}]", code[n]):
            depth += 1 if brace.group(0) == "{" else -1
            if depth == 0:
                return n, brace.end()
    return None


def code_of(text, rust):
    """The lines of `text`, each as the code it holds ("" for a line that holds none)."""
    lines = text.split("\n")
    # (Of a Rust source that may hold a test module: what of it is code, read from its top.)
    code = only_code(lines) if rust and "#[cfg(test)]" in text else []
    out = []
    in_comment = False
    i = 0
    while i < len(lines):
        line = lines[i]
        if in_comment or line.lstrip().startswith("/*"):
            # A `/* */` that begins its line, or runs on from one that did: what follows its end is code.
            ends = line.find("*/", 0 if in_comment else line.index("/*") + 2)
            in_comment = ends < 0
            line = "" if in_comment else " " * (ends + 2) + line[ends + 2:]
        if not line.strip():
            out.append("")
        elif rust and TEST_MODULE.match(line):
            # `#[cfg(test)]` over a `mod name {`: not read, to the `}` that closes it. Both lines must
            # stand in code: the same words in a string or in a comment begin no module.
            found = TEST_MODULE.match(line)
            opens = i if found.group(2) else i + 1
            while not found.group(2) and opens < len(lines) and (not lines[opens].strip() or ATTRIBUTE.match(lines[opens])):
                opens += 1
            if all_code(code[i], line) and (found.group(2) or (
                    opens < len(lines) and MODULE_OPENS.match(lines[opens]) and all_code(code[opens], lines[opens]))):
                closed = closes_at(code, opens)
                if closed:
                    # (What stands after the `}` on its line is read as any line is: code, or comment.)
                    out.extend([""] * (closed[0] - i))
                    lines[closed[0]] = " " * closed[1] + lines[closed[0]][closed[1]:]
                    i = closed[0]
                    continue
                # Its braces do not close before the text ends. Then nothing is left out: the module is
                # read as product. (To leave out the rest of the file would hide whatever is in it.)
            out.append("")
        else:
            out.append(cut_comment(line, '"' if rust else "\"'`"))
        i += 1
    return out


# ----------------------------------------------------------------------------------------------------
# What is counted

# The address of a request, as a string spells it. Two spellings are counted:
#   THE_ADDRESS  `/graphql` as the END of a string (`"/graphql"`, `${origin}/graphql` in a template), or
#                with `?`, `/` or `#` after it there (`"/graphql?query="`, `"/graphql/"`).
#   THE_WORD     the string `graphql` alone, the whole of it (`"graphql"`). It is the address without
#                its slash: what a helper that makes an address is handed (`siblingUrl(null, "shop",
#                "graphql")` puts the slash itself), what the old sender hands on as its endpoint, and
#                the name an old plugin's `graphql` function is called by.
# The content type `application/graphql` is neither.
ADDRESS = re.compile(r"(?<!application)/graphql(?:([\"'`])|[?/#])")
WORD = re.compile(r"([\"'`])graphql\1")
THE_ADDRESS, THE_WORD = "the address", 'the string "graphql"'
SPELLED = (THE_ADDRESS, THE_WORD)
# A string that is only compared with an address asks nothing; nor does the address of a module. Both
# are known by what stands right before the string (at the end of the code line before, where the
# string begins its own line: a formatter wraps a long comparison so), or right after it.
ASKED_BEFORE = (
    "endsWith(", "startsWith(", "includes(", "ends_with(", "starts_with(", "contains(", "==", "!=", "case",
    "from", "import", "import(", "require(",
)
ASKED_AFTER = ("==", "!=", "=>")


def asks(line, opens, closes, last):
    """Whether the string at line[opens:closes] is more than compared, and is no module's address.
    last: the code line before this one."""
    before = line[:opens].rstrip() or last.rstrip()
    return not (before.endswith(ASKED_BEFORE) or line[closes:].lstrip().startswith(ASKED_AFTER))


def numbered(lines):
    """(number, line, the code line before it) of each line; "" where no code stands before it."""
    last = ""
    for n, line in enumerate(lines):
        yield n + 1, line, last
        if line.strip():
            last = line


def addresses(line, last=""):
    """What the line spells of the address of a request: THE_ADDRESS or THE_WORD for each, in the
    order they stand in the line. last: the code line before this one."""
    out = []
    for found in ADDRESS.finditer(line):
        quote, closes = found.group(1), found.end()
        if not quote:
            # Something follows the address in its string, which ends at the next quote.
            rest = re.search(r"[\"'`]", line[closes:])
            quote, closes = (rest.group(0), closes + rest.end()) if rest else (None, len(line))
        opened = line.rfind(quote, 0, found.start()) if quote else -1
        if asks(line, opened if opened >= 0 else found.start(), closes, last):
            out.append((found.start(), THE_ADDRESS))
    for found in WORD.finditer(line):
        if asks(line, found.start(), found.end(), last):
            out.append((found.start(), THE_WORD))
    return [what for _, what in sorted(out)]


# THE HELPERS WHOSE CALLS ARE COUNTED in page sources: each sends a GraphQL request for its caller.
# (name, where its calls are counted, where it is). Where: ANY, every page source; ("from", endings), a
# source that imports the name from a module whose address ends in one of them; ("in", file), that file
# alone.
ANY = ("any",)
PAGE_HELPERS = [
    ("postGraphQL", ANY, "packages/user/CommonApi/common/packages/common-lib/src/rpc.ts"),
    ("postGraphQLGetJson", ANY, "packages/user/CommonApi/common/packages/common-lib/src/rpc.ts"),
    ("queryOwnService", ANY, "packages/user/CommonApi/common/packages/common-lib/src/supervisor.ts"),
    ("useGraphQLQuery", ANY, "packages/user/CommonApi/common/resources/useGraphQLQuery.mjs"),
    ("useGraphQLPagedQuery", ANY, "packages/user/CommonApi/common/resources/useGraphQLQuery.mjs"),
    # (`graphql` is a common word, so it is known by its module: a file named `graphql` in any folder,
    # however the source reaches it. Not the package `graphql`, whose function of that name sends nothing.)
    ("graphql", ("from", ("/graphql", "/graphql.ts", "/graphql.js")), "packages/shared-ui/lib/graphql.ts"),
    ("graphqlAuth", ANY, "packages/shared-ui/lib/graphql/graphql-auth.ts"),
    ("askPicture", ANY, "packages/shared-ui/lib/pictures.ts"),
    ("adminGraphql", ANY, "packages/local/XAdmin/ui/src/lib/admin-graphql.ts"),
    ("adminPostGraphQL", ANY, "packages/local/XAdmin/ui/src/lib/admin-fetch.ts"),
    ("graphql", ("in", "packages/user/CommonApi/common/default-pages/page.js"), "the same file"),
    ("asked", ("in", "packages/user/Home/ui/src/roles-hooks.ts"), "the same file"),
]
# A name after one of these words is being declared, not called. (The word, not the end of a longer
# one: `= widget` at the end of the line before a call declares nothing.)
DECLARES = re.compile(r"(?<![\w$])(function|public|private|protected|static|async|get|set|declare)\s+$")
OPENS_A_CALL = re.compile(r"\s*\(")


def after_type_arguments(text, at):
    """Where the type arguments that begin at text[at] end (`<...>`, to the `>` that closes the first
    `<`, however deep); `at` itself where none begin there; -1 where what begins there is none."""
    if text[at:at + 1] != "<":
        return at
    depth, quote = 0, None
    for i in range(at, min(len(text), at + 4000)):
        c = text[i]
        if quote:
            quote = None if c == quote and text[i - 1] != "\\" else quote
        elif c in "\"'`":
            quote = c
        elif c == "<":
            depth += 1
        elif c == ">" and text[i - 1] != "=":
            # (The `>` of `=>`, in the type of a function, closes nothing.)
            depth -= 1
            if depth == 0:
                return i + 1
        elif c in "&|" and text[i + 1:i + 2] == c:
            # `&&`, `||`: this `<` was a comparison, and no type stands here.
            return -1
    return -1


def imports(text, name, endings):
    """Whether the source imports `name`, among the names in braces, from a module whose address ends
    with one of `endings`. (A default import may stand before the braces.)"""
    found = re.compile(
        r"import\s+(?:type\s+)?(?:[\w$]+\s*,\s*)?\{([^}]*)\}\s*from\s*[\"']([^\"']*)[\"']", re.S)
    return any(
        module.endswith(endings) and re.search(r"(?<![\w$])%s(?![\w$])" % re.escape(name), names)
        for names, module in found.findall(text))


def page_places(path, lines):
    """[(line number, what)] of a page source."""
    places = [(n, what) for n, line, last in numbered(lines) for what in addresses(line, last)]
    text = "\n".join(lines)
    for name, where, _ in PAGE_HELPERS:
        if where[0] == "in" and where[1] != path:
            continue
        if where[0] == "from" and not imports(text, name, where[1]):
            continue
        # (A name that is one word of many is found only where it stands alone: not as another's member.)
        alone = r"(?<![\w$])" if where == ANY else r"(?<![\w$.])"
        for found in re.finditer(alone + re.escape(name) + r"\s*", text):
            ends = after_type_arguments(text, found.end())
            if ends < 0 or not OPENS_A_CALL.match(text, ends) or DECLARES.search(text[:found.start()]):
                continue
            places.append((text.count("\n", 0, found.start()) + 1, "a call of %s" % name))
    return sorted(places)


OLD_SENDER = re.compile(r"(?<![\w])post_graphql_get_json\s*\(")
TEXT_BODY = "BodyTypes::Graphql("


def plugin_places(path, lines):
    """[(line number, what)] of a plugin source."""
    places = []
    for n, line, last in numbered(lines):
        for found in OLD_SENDER.finditer(line):
            if not re.search(r"\bfn\s+$", line[:found.start()]):
                places.append((n, "a call of post_graphql_get_json"))
        if "=>" not in line:
            places += [(n, "a body made as GraphQL text")] * line.count(TEXT_BODY)
        places += [(n, what) for what in addresses(line, last)]
    return places


def door_places(path, lines):
    """[(line number, what)] of a host's source."""
    return [(n, what) for n, line, last in numbered(lines) for what in addresses(line, last)]


PLACES = {PAGES: page_places, PLUGINS: plugin_places, DOORS: door_places}


def survey(tree, also=NOTHING_MORE):
    """({path: [(line number, what)]} of the files that hold something, how the files were found)."""
    paths, how = files_of(tree)
    found = {}
    for path in paths:
        kind = kind_of(path, also)
        file = os.path.join(tree, path)
        if kind is None or not os.path.isfile(file):
            continue
        with open(file, encoding="utf-8", errors="replace") as f:
            text = f.read()
        places = PLACES[kind[0]](path, code_of(text, path.endswith(".rs")))
        if places:
            found[path] = places
    return found, how


# ----------------------------------------------------------------------------------------------------
# The list and the result rule


def read_known(path):
    """{path: count} of a list; ValueError for a line that is not `path count`, or a path twice."""
    known = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            name, _, count = line.rpartition(" ")
            name = name.strip()
            if not name or not count.isdigit() or int(count) < 1 or name in known:
                raise ValueError("%s: not `path count` with a count of 1 or more, or a path twice: %s" % (path, line))
            known[name] = int(count)
    return known


def totals(counts, also=NOTHING_MORE):
    """{group: total} of {path: count}; a path that is not read by the check is in no group."""
    out = {group: 0 for group in GROUPS}
    for path, count in counts.items():
        kind = kind_of(path, also)
        if kind:
            out[kind[0]] += count
    return out


def judge(found, known, ceiling=None, base=None, also=NOTHING_MORE):
    """What breaks the result rule, as sentences; none when it holds.

    found: {path: [(line, what)]}. known, base: {path: count} (base None: not checked against a base).
    ceiling: {group: total} the list's totals must be, no more and no fewer. also: what the switches
    added to what is read."""
    broken = []

    def lines_of(path):
        return ", ".join("%d %s" % place for place in found[path])

    for path in sorted(set(found) | set(known)):
        has, listed = len(found.get(path, [])), known.get(path, 0)
        if path in known and kind_of(path, also) is None:
            broken.append("%s is on the list, and the check does not read such a file: delete its line" % path)
        elif not listed:
            broken.append("%s is not on the list and holds %d: a file that is not listed has none (line %s)" % (path, has, lines_of(path)))
        elif has > listed:
            broken.append("%s holds %d and its line says %d: more than the list says (line %s)" % (path, has, listed, lines_of(path)))
        elif has < listed:
            broken.append("%s holds %d and its line says %d: fewer than the list says, so lower the list (%s)" % (
                path, has, listed, "its line becomes `%s %d`" % (path, has) if has else "delete its line"))
    if ceiling is not None:
        broken += off_the_ceiling(known, ceiling, also)
    if base is not None:
        broken += over_the_base(known, base)
    return broken


def off_the_ceiling(known, ceiling, also=NOTHING_MORE):
    """The groups of the list that do not total what the ceiling says, as sentences."""
    broken = []
    for group, total in totals(known, also).items():
        limit = ceiling.get(group, 0)
        if total > limit:
            broken.append("the list totals %d of %s: more than the check's CEILING of %d, and the list only shrinks" % (
                total, TITLE[group], limit))
        elif total < limit:
            broken.append("the list totals %d of %s: fewer than the check's CEILING of %d: lower CEILING to %d in the same change" % (
                total, TITLE[group], limit, total))
    return broken


def over_the_base(known, base):
    """The lines of the list that the base's list does not have, or has lower, as sentences."""
    broken = []
    for path, count in sorted(known.items()):
        if path not in base:
            broken.append("%s was added to the list: it is not in the base's list, and the list only shrinks" % path)
        elif count > base[path]:
            broken.append("%s went from %d to %d on the list: higher than in the base's list, and the list only shrinks" % (path, base[path], count))
    return broken


def grouped(found, also=NOTHING_MORE):
    """[(group, [(kind of source, owner folder, [paths])])] in the order the table and the list show."""
    out = []
    for group in GROUPS:
        sections = {}
        for path in sorted(found):
            kind = kind_of(path, also)
            if kind and kind[0] == group:
                sections.setdefault((KINDS.index(kind[1]), owner_of(path)), []).append(path)
        out.append((group, [(KINDS[kind], owner, paths) for (kind, owner), paths in sorted(sections.items())]))
    return out


def table(found, how, also=NOTHING_MORE):
    lines = ["direct GraphQL use, read from %s" % how] + said_of(also) + [""]
    width = max([len(p) for p in found] + [40]) + 2
    sums = {}
    for group, sections in grouped(found, also):
        lines.append("%-*s %s" % (width, "== %s ==" % TITLE[group], "address  calls  count" if group == PAGES else "               count"))
        address = calls = 0
        for kind, owner, paths in sections:
            lines.append("  %s (%s)" % (owner, kind))
            for path in paths:
                a = sum(1 for _, what in found[path] if what in SPELLED)
                n = len(found[path])
                address, calls = address + a, calls + n - a
                shown = "%7d %6d %6d" % (a, n - a, n) if group == PAGES else "%20d" % n
                # (A file at the top of the tree has no folder: it is shown by its whole name.)
                lines.append("%-*s %s" % (width, "    " + (path if owner == "." else path[len(owner) + 1:]), shown))
        sums[group] = (address, calls)
        total = address + calls
        lines.append("%-*s %s" % (width, "  total", "%7d %6d %6d" % (address, calls, total) if group == PAGES else "%20d" % total))
        lines.append("")
    pages, plugins, doors = (sum(sums[g]) for g in GROUPS)
    lines.append("TOTAL %d: %s %d (the address %d, calls of helpers %d); %s %d; %s %d" % (
        pages + plugins + doors, TITLE[PAGES], pages, sums[PAGES][0], sums[PAGES][1], TITLE[PLUGINS], plugins, TITLE[DOORS], doors))
    return lines


def written(found, also=NOTHING_MORE):
    """The list the tree holds to, as the text of a file."""
    lines = [
        "# The direct GraphQL use the tree still holds: a line a file, `path count`.",
        "# Kept by tools/check-direct-graphql.py; what is counted is in tools/direct-graphql/README.md.",
        "# A file has exactly the count its line says, and a file without a line has none.",
        "# The list only shrinks: when a place goes, lower its line, and delete a line that reaches none.",
    ]
    if switches_of(also):
        lines.append("# Read with %s: a tree is held to this list with the same switches." % " ".join(switches_of(also)))
    for group, sections in grouped(found, also):
        lines += ["", "# == %s ==" % TITLE[group]] + ["# " + said for said in SAID[group]]
        for kind, owner, paths in sections:
            lines.append("# %s (%s)" % (owner, kind))
            for path in paths:
                lines += ["# " + said for said in SAID_OF_A_FILE.get(path, [])] + ["%s %d" % (path, len(found[path]))]
    return "\n".join(lines) + "\n"


def main(argv):
    args, options = [], {}
    it = iter(argv)
    for a in it:
        if a in ("--known", "--base", "--write-known"):
            options[a] = next(it, None)
            if options[a] is None:
                return usage()
        elif a in ("--pages", "--built", "--client-plugins"):
            given = next(it, None)
            if given is None:
                return usage()
            options.setdefault(a, []).append(given)
        elif a == "--places":
            options[a] = True
        elif a.startswith("-"):
            return usage()
        else:
            args.append(a)
    if len(args) != 1:
        return usage()
    tree = args[0]
    if not os.path.isdir(tree):
        print("no source tree at %s" % tree, file=sys.stderr)
        return 2
    try:
        built = tuple(name_of(given) for given in options.get("--built", []))
        also = Also(
            tuple(folder_of(tree, given, built) for given in options.get("--pages", [])),
            built,
            tuple(folder_of(tree, given, built) for given in options.get("--client-plugins", [])))
        found, how = survey(tree, also)
    except (OSError, ValueError) as e:
        print(str(e), file=sys.stderr)
        return 2
    lines = table(found, how, also)
    if "--places" in options:
        lines += [""] + ["%s:%d: %s" % (path, line, what) for path in sorted(found) for line, what in found[path]]

    if "--write-known" in options:
        # The first list, for a person to review. Nothing is judged: a list is being made.
        try:
            with open(options["--write-known"], "w", encoding="utf-8") as f:
                f.write(written(found, also))
        except OSError as e:
            print(str(e), file=sys.stderr)
            return 2
        print("\n".join(lines + ["", "the list was written to %s: nothing was judged" % options["--write-known"]]))
        return 0

    list_file = options.get("--known") or OWN_LIST
    own = os.path.realpath(list_file) == os.path.realpath(OWN_LIST)
    try:
        known = read_known(list_file)
        base = read_known(options["--base"]) if "--base" in options else None
    except (OSError, ValueError) as e:
        print(str(e), file=sys.stderr)
        return 2
    broken = judge(found, known, CEILING if own else None, base, also)
    # (The two words of "only shrink" say what was found, as the sentences below them do.)
    if not own:
        # (The own list is known by its path. The words name it, so that the same file given by
        # another spelling, which has no ceiling either, can be told from another file.)
        of_ceiling = "NO CEILING (it is of the check's own list, %s, and --known gave another)" % OWN_LIST
    else:
        of_ceiling = "NOT THE CHECK'S CEILING (below)" if off_the_ceiling(known, CEILING, also) else "within the check's CEILING"
    if base is None:
        of_base = "NOT CHECKED AGAINST A BASE (no --base)"
    else:
        of_base = "NOT WITHIN THE BASE GIVEN (below)" if over_the_base(known, base) else "within the base given"
    lines += ["", "only shrink: %s; %s" % (of_ceiling, of_base)]
    lines += ["", "RESULT: " + ("the result rule holds" if not broken else "%d thing(s) break the result rule:" % len(broken))] + ["  " + b for b in broken]
    print("\n".join(lines))
    return 1 if broken else 0


def usage():
    print(__doc__.strip().split("\n\n")[0] + "\n\n" + __doc__.strip().split("\n\n")[1], file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
