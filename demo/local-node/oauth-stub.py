#!/usr/bin/env python3
"""A stand-in sign-in provider for a local node.

It speaks the same OAuth 2.0 authorization-code flow with PKCE that x-signup
uses with GitHub, so the whole sign-up path runs (redirect out, approve,
redirect back, code exchange, user lookup) without leaving this machine.
It checks no identity: whatever name is typed on its page is the "GitHub
user". It listens on the loopback address only and must never be configured
on a node that other people can reach.

Usage: oauth-stub.py [port]            (default 9911)

Endpoints, shaped like GitHub's:
  GET  /authorize   the page the browser is sent to
  POST /token       code + code_verifier -> {"access_token": ...}
  GET  /user        Bearer token -> {"id": ..., "login": ...}
"""
import base64
import hashlib
import html
import json
import secrets
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlencode, urlsplit

CLIENT_ID = "local-stub"
CLIENT_SECRET = "local-stub-secret"
CODE_LIFETIME = 600

codes = {}   # code -> {login, challenge, redirect_uri, expires}
tokens = {}  # access token -> login

PAGE = """<!doctype html>
<meta charset="utf-8">
<title>Local sign-in stand-in</title>
<style>
 body {{ font: 16px system-ui, sans-serif; background: #f6f8fa; margin: 0; }}
 main {{ max-width: 23em; margin: 12vh auto; background: #fff; padding: 2em;
        border: 1px solid #d0d7de; border-radius: 8px; }}
 h1 {{ font-size: 1.2em; margin: 0 0 .4em; }}
 p {{ color: #57606a; font-size: .9em; }}
 input {{ width: 100%; box-sizing: border-box; padding: .6em; font: inherit;
         border: 1px solid #d0d7de; border-radius: 6px; }}
 button {{ font: inherit; padding: .6em 1.2em; border-radius: 6px; border: 1px solid #d0d7de;
          background: #f6f8fa; cursor: pointer; margin-top: 1em; }}
 #approve {{ background: #1f883d; color: #fff; border-color: #1f883d; }}
 .warn {{ background: #fff8c5; border: 1px solid #d4a72c; border-radius: 6px;
         padding: .6em; color: #24292f; }}
</style>
<main>
 <h1>Stand-in for GitHub</h1>
 <p class="warn">This is a local stub. It does not contact GitHub and checks
 nothing: the name you type is the identity the node is told about.</p>
 <p><b>{host}</b> asks who you are.</p>
 <form method="post" action="/authorize">
  <input type="hidden" name="q" value="{q}">
  <label for="login">GitHub user name to pretend to be</label>
  <input id="login" name="login" autofocus required pattern="[A-Za-z0-9\\-]{{1,39}}"
         autocomplete="off" value="{login}">
  <button id="approve" name="answer" value="approve">Authorize</button>
  <button id="cancel" name="answer" value="cancel" formnovalidate>Cancel</button>
 </form>
</main>
"""


def allowed_redirect(uri):
    """Only a node on this machine may be the target of the redirect."""
    parts = urlsplit(uri)
    host = parts.hostname or ""
    return parts.scheme in ("http", "https") and (
        host == "localhost" or host.endswith(".localhost") or host == "127.0.0.1")


def challenge_of(verifier):
    digest = hashlib.sha256(verifier.encode()).digest()
    return base64.urlsafe_b64encode(digest).decode().rstrip("=")


class Handler(BaseHTTPRequestHandler):
    server_version = "oauth-stub"

    def reply(self, status, body, content_type="application/json", headers=()):
        if not isinstance(body, bytes):
            body = body.encode()
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        for name, value in headers:
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)

    def json(self, status, value):
        self.reply(status, json.dumps(value))

    def form(self):
        length = int(self.headers.get("Content-Length") or 0)
        return {k: v[0] for k, v in parse_qs(self.rfile.read(length).decode()).items()}

    def do_GET(self):
        url = urlsplit(self.path)
        if url.path == "/authorize":
            q = {k: v[0] for k, v in parse_qs(url.query).items()}
            problem = self.authorize_problem(q)
            if problem:
                return self.reply(400, problem, "text/plain")
            host = urlsplit(q["redirect_uri"]).netloc
            page = PAGE.format(host=html.escape(host), q=html.escape(url.query, quote=True),
                               login=html.escape(q.get("login", ""), quote=True))
            return self.reply(200, page, "text/html; charset=utf-8")
        if url.path == "/user":
            auth = self.headers.get("Authorization", "")
            login = tokens.get(auth.split(" ", 1)[1]) if " " in auth else None
            if not login:
                return self.json(401, {"message": "Bad credentials"})
            # A stable number per name, as GitHub's user id is
            ident = int.from_bytes(hashlib.sha256(login.lower().encode()).digest()[:6], "big")
            return self.json(200, {"id": ident, "login": login})
        self.reply(404, "not found", "text/plain")

    def authorize_problem(self, q):
        if q.get("client_id") != CLIENT_ID:
            return "unknown client_id"
        if q.get("response_type") != "code":
            return "response_type must be code"
        if not allowed_redirect(q.get("redirect_uri", "")):
            return "redirect_uri must be on this machine"
        if q.get("code_challenge_method") != "S256" or not q.get("code_challenge"):
            return "PKCE (S256) is required"
        if not q.get("state"):
            return "state is required"
        return None

    def do_POST(self):
        url = urlsplit(self.path)
        if url.path == "/authorize":
            body = self.form()
            q = {k: v[0] for k, v in parse_qs(body.get("q", "")).items()}
            problem = self.authorize_problem(q)
            if problem:
                return self.reply(400, problem, "text/plain")
            if body.get("answer") != "approve":
                back = {"error": "access_denied", "state": q["state"]}
            else:
                login = body.get("login", "").strip()
                if not login:
                    return self.reply(400, "a name is required", "text/plain")
                code = secrets.token_urlsafe(24)
                codes[code] = {"login": login, "challenge": q["code_challenge"],
                               "redirect_uri": q["redirect_uri"],
                               "expires": time.time() + CODE_LIFETIME}
                back = {"code": code, "state": q["state"]}
            sep = "&" if "?" in q["redirect_uri"] else "?"
            return self.reply(303, "", "text/plain",
                              [("Location", q["redirect_uri"] + sep + urlencode(back))])
        if url.path == "/token":
            body = self.form()
            client, secret = body.get("client_id"), body.get("client_secret")
            auth = self.headers.get("Authorization", "")
            if auth.startswith("Basic "):
                client, _, secret = base64.b64decode(auth[6:]).decode().partition(":")
            if client != CLIENT_ID or secret != CLIENT_SECRET:
                return self.json(200, {"error": "incorrect_client_credentials"})
            # A code is good once
            grant = codes.pop(body.get("code", ""), None)
            if (not grant or grant["expires"] < time.time()
                    or grant["redirect_uri"] != body.get("redirect_uri")
                    or grant["challenge"] != challenge_of(body.get("code_verifier", ""))):
                return self.json(200, {"error": "bad_verification_code"})
            token = "stub_" + secrets.token_urlsafe(24)
            tokens[token] = grant["login"]
            return self.json(200, {"access_token": token, "token_type": "bearer",
                                   "scope": "read:user"})
        self.reply(404, "not found", "text/plain")

    def log_message(self, fmt, *args):
        sys.stderr.write("[oauth-stub] %s\n" % (fmt % args))


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 9911
    server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    sys.stderr.write(f"[oauth-stub] listening on http://127.0.0.1:{port}\n")
    server.serve_forever()
