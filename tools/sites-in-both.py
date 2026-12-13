#!/usr/bin/env python3
"""sites-in-both.py <node url> <package directory> [--quiet]

THE CHECK: no account has a site in BOTH stores (`sites` and Files).

`sites` answers before the file store, so a file an account still has in `sites` silently wins, with the policy
`sites` has for it, over the same account's site in Files. A package cannot carry both for one account (the
installer refuses it); this asks a RUNNING chain, where an upgrade, a hand upload or a postinstall can leave both.

For every account that any package of <package directory> names (its services and the accounts of data/ and
site/), asks the node at <node url> (e.g. http://psibase.localhost:8080): how many file rows the account has in
`sites`, its settings there, and whether its files in Files have a folder `site`. Prints one line per account
that has anything, then the totals. Exit status 1 if any account has file rows in `sites` AND a `site` folder in
Files; 0 otherwise. Run it after every upgrade that moves a site (the upgrade walk does).

Needs curl (the node's hosts are <service>.<root host>, resolved to the address of <node url>)."""
import sys, json, zipfile, subprocess, re, glob, socket
from urllib.parse import urlparse

def main():
    args = [a for a in sys.argv[1:] if a != "--quiet"]; quiet = "--quiet" in sys.argv
    if len(args) != 2: sys.exit(__doc__)
    url, pkgdir = urlparse(args[0]), args[1]
    root, port = url.hostname, url.port or (443 if url.scheme == "https" else 80)
    try: address = socket.gethostbyname(root)
    except OSError: address = "127.0.0.1"

    def gql(service, query):
        host = f"{service}.{root}"
        r = subprocess.run(["curl", "-sS", "--max-time", "30", "--resolve", f"{host}:{port}:{address}", f"{url.scheme}://{host}:{port}/graphql",
                            "-H", "Content-Type: application/graphql", "-d", query], capture_output=True)
        if r.returncode: sys.exit(f"cannot ask {host}: {r.stderr.decode(errors='replace').strip()}")
        return json.loads(r.stdout)["data"]

    accounts = set()
    for f in glob.glob(f"{pkgdir}/*.psi"):
        for n in zipfile.ZipFile(f).namelist():
            m = re.match(r"^(data|site|service)/([-a-z0-9]+)[/.]", n)
            if m: accounts.add(m.group(2))
    if not accounts: sys.exit(f"no packages in {pkgdir}")
    both, in_sites, in_files, settings, rows_total = [], [], [], [], 0
    for a in sorted(accounts):
        n, after = 0, None
        while True:
            page = gql("sites", '{ getContent(account:"%s", first:500%s){ edges{cursor} pageInfo{hasNextPage endCursor} } }' % (a, f', after:"{after}"' if after else ""))["getContent"]
            n += len(page["edges"])
            if not page["pageInfo"]["hasNextPage"]: break
            after = page["pageInfo"]["endCursor"]
        c = gql("sites", '{ getConfig(account:"%s"){spa cache globalCsp proxy} }' % a)["getConfig"]
        s = [k for k, v in (("spa", c["spa"]), ("csp", bool(c["globalCsp"])), ("cache-off", not c["cache"]), ("proxy:" + c["proxy"], bool(c["proxy"]))) if v]
        f = gql("ipfs", '{ resolve(account:"%s", folder:"", path:"/site"){ kind handle } }' % a)["resolve"]
        files = bool(f and f["kind"] == "folder")
        rows_total += n
        if n: in_sites.append(a)
        if files: in_files.append(a)
        if s: settings.append(a)
        # A proxy with no file rows counts too: `sites` then answers for the account from another's files, first.
        if (n or c["proxy"]) and files: both.append(a)
        if (n or files or s) and not quiet:
            print(f"{a:12} sites rows {n:4}  sites settings {','.join(s) or '-':18} files site {'yes' if files else 'no'}")
    print(f"{len(accounts)} accounts asked; in sites: {len(in_sites)} ({rows_total} rows); with sites settings: {len(settings)}; in files: {len(in_files)}; IN BOTH: {len(both)} {both}")
    sys.exit(1 if both else 0)

main()
