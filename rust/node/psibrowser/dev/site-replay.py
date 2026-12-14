#!/usr/bin/env python3
"""The reviewer's requests, replayed on a node: site-replay.py <port> <network> <ca.pem> > out.json

On vault and home, each with `Accept: text/html` (a browser's page load), sent byte for byte as written
(no client-side normalising: a raw socket under TLS, which is all a node listens with; <ca.pem> is the
authority that signed the node's certificate). Every request takes Brotli, as a browser does: a site's
files are stored compressed and a client that does not take Brotli is told so (406), so the body recorded
for a compressed file is its stored bytes (`content-encoding` says which). Records status, the policy,
caching, Location, type, the site version and the body's first bytes. Also: the rows `sites` holds for
vault and home (finding 5).
"""
import hashlib, json, socket, ssl, sys

port, network, ca = int(sys.argv[1]), sys.argv[2], sys.argv[3]
tls = ssl.create_default_context(cafile=ca)


def ask(host, target, method="GET", headers=(), body=b""):
    s = tls.wrap_socket(socket.create_connection(("127.0.0.1", port), timeout=30), server_hostname=f"{host}.{network}")
    lines = [f"{method} {target} HTTP/1.1", f"Host: {host}.{network}:{port}", "Connection: close", *headers]
    if body:
        lines.append(f"Content-Length: {len(body)}")
    s.sendall(("\r\n".join(lines) + "\r\n\r\n").encode() + body)
    data = b""
    while True:
        more = s.recv(65536)
        if not more:
            break
        data += more
    s.close()
    head, _, rest = data.partition(b"\r\n\r\n")
    first, *hs = head.decode("latin1").split("\r\n")
    h = {}
    for line in hs:
        k, _, v = line.partition(":")
        h[k.strip().lower()] = v.strip()
    if h.get("transfer-encoding") == "chunked":
        out, at = b"", 0
        while True:
            end = rest.index(b"\r\n", at)
            n = int(rest[at:end].split(b";")[0], 16)
            if n == 0:
                break
            out += rest[end + 2:end + 2 + n]
            at = end + 2 + n + 2
        rest = out
    return int(first.split()[1]) if len(first.split()) > 1 else 0, h, rest


def etag(host, path):
    return ask(host, path, headers=["Accept-Encoding: br"])[1].get("etag", "").strip('"')


seventeen = "/a" * 17
long = "/" + "n" * 256
cases = {
    "vault": ["/frame.html", "//frame.html", "/frame.html/", "/%2Fframe.html", "//enter.html", "//passkey.html", "/cli-login.html/", "//", "//assets", "/frame%2Ehtml",
              "/Frame.html", "/frame.html?v=" + etag("vault", "/frame.html"), "/_csp-paths", "//_csp", seventeen, long, "/a%01b"],
    "home": ["/opener.html", "//opener.html", "/opener.html/", "/%2Fopener.html", "//", "//assets", "/Opener.html", "/opener.html?v=" + etag("home", "/opener.html"),
             "/sw.js?v=" + etag("home", "/sw.js"), "/_csp-paths", "//_csp", "/_spa", seventeen, long, "/a%01b", "/some/route"],
}
out = {}
for host, targets in cases.items():
    for target in targets:
        status, h, body = ask(host, target, headers=["Accept: text/html,application/xhtml+xml,*/*;q=0.8", "Accept-Encoding: br"])
        label = target if len(target) < 60 else target[:24] + f"...({len(target)} bytes)"
        out[f"{host} {label}"] = {
            "status": status,
            "content-security-policy": h.get("content-security-policy"),
            "cache-control": h.get("cache-control"),
            "location": h.get("location"),
            "content-type": h.get("content-type"),
            "psibase-site-version": h.get("psibase-site-version"),
            "x-content-type-options": h.get("x-content-type-options"),
            "content-encoding": h.get("content-encoding"),
            "body": body[:60].decode("latin1"),
            "body-sha256": hashlib.sha256(body).hexdigest()[:16],
        }
# HEAD of a compressed file: what length the node promises (the service sends no body), and what a
# client that does not take Brotli is told.
status, h, body = ask("home", "/sw.js", method="HEAD", headers=["Accept-Encoding: br"])
out["home HEAD /sw.js"] = {"status": status, "content-length": h.get("content-length"), "content-encoding": h.get("content-encoding"), "transfer-encoding": h.get("transfer-encoding")}
status, h, body = ask("home", "/sw.js", method="HEAD", headers=["Accept-Encoding: identity"])
out["home HEAD /sw.js [identity]"] = {"status": status, "content-length": h.get("content-length"), "content-encoding": h.get("content-encoding"), "transfer-encoding": h.get("transfer-encoding")}
# Finding 1: a signed-out top-level page load of an app's host (the gate must be on for this to mean anything).
for host in ["tokens", "forum"]:
    status, h, _ = ask(host, "/", headers=["Accept: text/html", "Accept-Encoding: br", "Sec-Fetch-Dest: document", "Sec-Fetch-Mode: navigate"])
    out[f"{host} / [signed out, top-level]"] = {"status": status, "location": h.get("location")}
# Finding 5: no row of vault or home in `sites`.
for account in ["vault", "home"]:
    q = json.dumps({"query": '{ getContent(account: "%s", first: 5) { edges { node { path } } } }' % account}).encode()
    status, h, body = ask("sites", "/graphql", method="POST", headers=["Content-Type: application/json"], body=q)
    out[f"sites rows of {account}"] = {"status": status, "answer": body[:300].decode("latin1")}
json.dump(out, sys.stdout, indent=1)
