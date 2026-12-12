#!/usr/bin/env python3
"""Walks every file of an app's published site through psibrowser's light mode.

    light-walk.py <light port> <provider port> <network> <app> [--expect-refused <path>] [--embeds-not <text>]

The app's folder is listed from the provider's Files service (names only:
what is compared is bytes). Each file is then asked of light mode at its
path, and must come back marked `Psibase-Light: verified` with the bytes
the provider's own node serves at that path. With --expect-refused, that
one path must instead be refused (502, `Psibase-Light: refused`) and
every other file still verified: the run against a provider that changes
a byte (tamper-proxy.py). With --embeds-not, no verified file may hold
<text> (as served decoded): the provider's own address, say. A verified
file is sent byte for byte, so an address written into one could not be
made this program's.

An app deployed as a folder (`psibase files deploy`) publishes the app's
folder, and its pages are the folder `site` of that; an app installed from
a package publishes the site's folder itself. Both are walked.

Loopback only. Exit status 0: all as expected.
"""
import hashlib
import http.client
import json
import sys


def ask(port, host, method, target, headers=None, body=None, encoding="br"):
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=60)
    connection.request(method, target, body=body, headers={"Host": host, "Accept-Encoding": encoding, **(headers or {})})
    reply = connection.getresponse()
    data = reply.read()
    connection.close()
    return reply.status, {name.lower(): value for name, value in reply.getheaders()}, data


def files_under(provider, network, folder, prefix=""):
    after = None
    while True:
        target = f"/ipfs/{folder}?first=200" + (f"&after={after}" if after else "")
        status, _, data = ask(provider, f"ipfs.{network}:{provider}", "GET", target)
        if status != 200:
            sys.exit(f"the provider's listing of {folder}: {status}")
        listing = json.loads(data)
        for entry in listing["entries"]:
            if entry["kind"] == "folder":
                yield from files_under(provider, network, entry["handle"], f"{prefix}{entry['name']}/")
            else:
                yield f"{prefix}{entry['name']}", entry["size"]
        if not listing.get("hasNextPage"):
            return
        after = listing["endCursor"]


def main():
    arguments = sys.argv[1:]
    expect_refused = None
    if "--expect-refused" in arguments:
        at = arguments.index("--expect-refused")
        expect_refused = arguments[at + 1]
        del arguments[at:at + 2]
    embeds_not = None
    if "--embeds-not" in arguments:
        at = arguments.index("--embeds-not")
        embeds_not = arguments[at + 1].encode()
        del arguments[at:at + 2]
    light, provider, network, app = int(arguments[0]), int(arguments[1]), arguments[2], arguments[3]
    host = f"{app}.{network}:{light}"
    status, headers, _ = ask(light, host, "GET", "/")
    if expect_refused == "/":
        root = None
    elif status != 200 or headers.get("psibase-light") != "verified":
        sys.exit(f"{app}'s page: {status}, Psibase-Light: {headers.get('psibase-light')}")
    root = headers.get("psibase-site-version")
    if root is None:
        # (The page itself is the file tampered with: the folder's id from the provider's word, for its names only.)
        _, direct, _ = ask(provider, f"{app}.{network}:{provider}", "GET", "/")
        root = direct["psibase-site-version"]
    verified = refused = total = 0
    wrong = []
    status, _, data = ask(provider, f"ipfs.{network}:{provider}", "GET", f"/ipfs/{root}?first=200")
    top = json.loads(data)["entries"] if status == 200 else []
    pages = root
    if not any(entry["name"] == "index.html" for entry in top):
        inner = [entry["handle"] for entry in top if entry["kind"] == "folder" and entry["name"] == "site"]
        if inner:
            pages = inner[0]
    for path, _size in files_under(provider, network, pages):
        if path in ("_spa", "_csp", "_csp-paths"):
            continue  # the site's own rules: read by the server, never served
        target = "/" + path
        status, headers, data = ask(light, host, "GET", target)
        mark = headers.get("psibase-light")
        if expect_refused is not None and (expect_refused == target or (expect_refused == "/" and path == "index.html")):
            if status == 502 and mark == "refused":
                refused += 1
                print(f"refused, as it must be: {target}: {data.decode(errors='replace').strip()[:300]}")
            else:
                wrong.append(f"{target}: expected a refusal, got {status} {mark}")
            continue
        _, _, true_bytes = ask(provider, f"{app}.{network}:{provider}", "GET", target)
        if status != 200 or mark != "verified":
            wrong.append(f"{target}: {status} {mark}")
        elif hashlib.sha256(data).digest() != hashlib.sha256(true_bytes).digest():
            wrong.append(f"{target}: bytes differ from the node's own")
        else:
            verified += 1
            total += len(data)
            if embeds_not is not None:
                _, plain_headers, plain = ask(light, host, "GET", target, encoding="identity")
                if plain_headers.get("content-encoding"):
                    wrong.append(f"{target}: not sent decoded ({plain_headers.get('content-encoding')}); could not be searched")
                elif embeds_not in plain:
                    wrong.append(f"{target}: a verified file holds {embeds_not.decode()!r}")
    print(f"{app}: {verified} file(s) verified ({total} bytes as sent), {refused} refused, {len(wrong)} wrong; site {root}")
    for line in wrong:
        print("WRONG", line)
    if wrong or (expect_refused and refused != 1):
        sys.exit(1)


main()
