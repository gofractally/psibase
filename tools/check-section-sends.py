#!/usr/bin/env python3
"""No PSIBASE_SUBJECTIVE_TX body sends on a socket.

A section's body runs again when its commit returns false (a socket
change that cannot be applied). What the body wrote to the node-local
databases and what it asked of a socket's flags are dropped before the
second pass; a send is not: it has left. So a body must not send
(psibase/api.hpp, PSIBASE_SUBJECTIVE_TX). The send goes after the
section.

This reads the C++ sources under the directories it is given, takes the
statement or block that follows every PSIBASE_SUBJECTIVE_TX, and refuses
any of these calls written in it:

    sendReply(  sendRequest(  socketSend(  socketOpen(
    to<XHttp>().send(  to<XHttp>().accept(

What it does not see: a send made by a function or by another service's
action that the body calls. It reads the text; it does not run a
section twice.

    check-section-sends.py <dir>...     exit 1 and one line per send found
    check-section-sends.py --self-test  the reader's own cases
"""

import pathlib
import re
import sys

MACRO = re.compile(r"\bPSIBASE_SUBJECTIVE_TX\b")
SEND = re.compile(
    r"\b(?:sendReply|sendRequest|socketSend|socketOpen)\s*\("
    r"|\bXHttp\s*>\s*\(\s*\)\s*\.\s*(?:send|accept)\s*\("
)
SUFFIXES = (".cpp", ".hpp", ".h")


def blank_comments_and_strings(text):
    """The text with comments and the insides of literals made spaces;
    every character keeps its place and every newline stays."""
    out = []
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        two = text[i : i + 2]
        if two == "//":
            j = text.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif two == "/*":
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
            out.append("".join(ch if ch == "\n" else " " for ch in text[i:j]))
            i = j
        elif c == '"' or c == "'":
            j = i + 1
            while j < n and text[j] != c:
                j += 2 if text[j] == "\\" else 1
            j = min(j + 1, n)
            out.append(c + "".join(ch if ch == "\n" else " " for ch in text[i + 1 : j - 1]) + c)
            i = j
        else:
            out.append(c)
            i += 1
    return "".join(out)


def bodies(code):
    """(start, end) of what follows each use of the macro: a block, or
    one statement up to its semicolon. `code` has no comments."""
    for use in MACRO.finditer(code):
        line_start = code.rfind("\n", 0, use.start()) + 1
        if code[line_start : use.start()].lstrip().startswith("#"):
            continue  # the definition
        i = use.end()
        while i < len(code) and code[i].isspace():
            i += 1
        if i >= len(code):
            continue
        if code[i] == "{":
            depth = 0
            j = i
            while j < len(code):
                if code[j] == "{":
                    depth += 1
                elif code[j] == "}":
                    depth -= 1
                    if depth == 0:
                        break
                j += 1
            yield i, min(j + 1, len(code))
        else:
            depth = 0
            j = i
            while j < len(code):
                if code[j] in "({":
                    depth += 1
                elif code[j] in ")}":
                    depth -= 1
                elif code[j] == ";" and depth == 0:
                    break
                j += 1
            yield i, min(j + 1, len(code))


def sends_in(text):
    """(line, text of the line) of every send written in a section body."""
    code = blank_comments_and_strings(text)
    lines = text.split("\n")
    found = []
    for start, end in bodies(code):
        for hit in SEND.finditer(code, start, end):
            line = code.count("\n", 0, hit.start()) + 1
            found.append((line, lines[line - 1].strip()))
    return sorted(set(found))


def scan(roots):
    found = []
    sections = 0
    for root in roots:
        root = pathlib.Path(root)
        if not root.is_dir():
            sys.exit(f"{root}: not a directory")
        for path in sorted(root.rglob("*")):
            if path.suffix not in SUFFIXES or not path.is_file():
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
            sections += sum(1 for _ in bodies(blank_comments_and_strings(text)))
            for line, what in sends_in(text):
                found.append(f"{path}:{line}: {what}")
    return sections, found


def self_test():
    inside = """
void f()
{
   PSIBASE_SUBJECTIVE_TX
   {
      to<XHttp>().autoClose(client, true);
      if (x)
      {
         to<XHttp>().sendReply(client, reply);
      }
   }
}
"""
    after = """
void f()
{
   PSIBASE_SUBJECTIVE_TX
   {
      to<XHttp>().autoClose(client, true);
   }
   to<XHttp>().sendReply(client, reply);
}
"""
    statement = """
void f()
{
   PSIBASE_SUBJECTIVE_TX check(socketSend(fd, data) == 0, "no");
   socketSend(fd, data);
}
"""
    words = """
/// PSIBASE_SUBJECTIVE_TX { sendReply(a, b); }
#define PSIBASE_SUBJECTIVE_TX for (;;)
void f()
{
   PSIBASE_SUBJECTIVE_TX
   {
      // sendReply(client, reply);
      /* socketSend(fd, data); */
      abortMessage("cannot sendReply( on socket");
      table.put({.resend = true});
      auto sendReplyLater = 1;
   }
}
"""
    websocket = """
void f()
{
   PSIBASE_SUBJECTIVE_TX
   {
      to<XHttp>().send(peer, bytes, flags);
      to<XHttp>().accept(socket, reply);
      auto fd = to<XHttp>().sendRequest(request, callback, error);
   }
}
"""
    cases = [
        ("a send in a block inside the body", inside, [9]),
        ("a send after the section", after, []),
        ("a body that is one statement", statement, [4]),
        ("comments, literals, the definition, other names", words, []),
        ("a WebSocket send, an accept, a request", websocket, [6, 7, 8]),
    ]
    failed = 0
    for name, text, want in cases:
        got = [line for line, _ in sends_in(text)]
        if got != want:
            failed += 1
            print(f"FAILED: {name}: lines {got}, expected {want}")
    if failed:
        sys.exit(1)
    print(f"{len(cases)} cases")


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    if not argv or argv[0].startswith("-"):
        sys.exit(__doc__)
    sections, found = scan(argv)
    if sections == 0:
        sys.exit("no PSIBASE_SUBJECTIVE_TX found: wrong directory?")
    for line in found:
        print(line)
    if found:
        print(
            f"{len(found)} send(s) inside a PSIBASE_SUBJECTIVE_TX body: a body runs again "
            "when its socket changes cannot be applied, and a send is not undone. "
            "Send after the section."
        )
        sys.exit(1)
    print(f"{sections} section bodies, no send in any")


if __name__ == "__main__":
    main(sys.argv[1:])
