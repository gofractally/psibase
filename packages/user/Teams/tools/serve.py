#!/usr/bin/env python3
"""Serves a directory of static files over HTTPS on this computer only.

    python3 tools/serve.py --dir preview --cert cert.pem --key key.pem --port 8861

Python's standard library and nothing else. There is no plain HTTP: the
socket speaks TLS from its first byte. It listens on 127.0.0.1 only. It
makes no certificate: both files are given.
"""
import argparse
import functools
import http.server
import ssl
import sys


class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".js": "text/javascript",
        ".css": "text/css",
        ".svg": "image/svg+xml",
        ".png": "image/png",
        ".webmanifest": "application/manifest+json",
        ".wasm": "application/wasm",
    }

    def end_headers(self):
        # A preview is looked at while it changes: never an old copy.
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        super().end_headers()

    def do_POST(self):
        self.send_error(405)

    do_PUT = do_DELETE = do_PATCH = do_POST


class Server(http.server.ThreadingHTTPServer):
    """Each connection shakes hands in its own thread.

    Made where connections are accepted (a listening socket that is itself
    wrapped), one connection that is slow to shake hands holds up every
    other one: headless Chromium then gave up on a file of the page
    (style.css, net::ERR_TOO_MANY_RETRIES) in most loads, and the page was
    drawn with no style.
    """

    tls = None

    def finish_request(self, request, client_address):
        try:
            secure = self.tls.wrap_socket(request, server_side=True)
        except OSError:
            # (Dropped before its handshake was done: nothing was asked.)
            return
        try:
            super().finish_request(secure, client_address)
        finally:
            self.shutdown_request(secure)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--dir", required=True, help="the directory to serve")
    parser.add_argument("--cert", required=True, help="the certificate (PEM)")
    parser.add_argument("--key", required=True, help="its private key (PEM)")
    parser.add_argument("--port", required=True, type=int)
    args = parser.parse_args()

    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.minimum_version = ssl.TLSVersion.TLSv1_2
    context.load_cert_chain(args.cert, args.key)

    server = Server(("127.0.0.1", args.port), functools.partial(Handler, directory=args.dir))
    server.tls = context
    print(f"https://teams.localhost:{args.port}/  (serving {args.dir}; Ctrl-C stops)", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        sys.exit(0)


if __name__ == "__main__":
    main()
