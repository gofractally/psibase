"""Integration check on two fresh, disconnected, disposable nodes only.

python3 test_channels.py LOCAL_SERVICE A_HOST A_SOCKET B_HOST B_SOCKET
Both nodes need the given peerTick service and operator access via Unix sockets.
The check leaves them disconnected with channels disabled.
"""
import http.client
import json
import os
import socket
import sys
import time


class Operator(http.client.HTTPConnection):
    def __init__(self, host, path):
        super().__init__("x-peers." + host, timeout=10)
        self.path = os.path.abspath(path)

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(10)
        self.sock.connect(self.path)

    def op(self, endpoint, body=None, browser=False):
        method = "GET" if body is None else "PUT" if endpoint == "channels" else "POST"
        headers = {"Content-Type": "application/json"}
        if browser:
            headers["Origin"] = "https://example.invalid"
        data = json.dumps(body) if body is not None else None
        self.request(method, "/" + endpoint, data, headers)
        r = self.getresponse()
        raw = r.read()
        if browser:
            assert r.status == 403, r.status
        else:
            assert r.status == 200, (r.status, raw[:200])
            return json.loads(raw) if raw else None

    def allow(self, *services):
        self.op("channels", {"services": services})

    def wait_count(self, endpoint, n):
        for _ in range(100):
            rows = self.op(endpoint)
            if len(rows) == n:
                return rows
            time.sleep(.05)
        raise AssertionError((endpoint, n, rows))


def check(name, a, b):
    assert not os.path.samefile(a.path, b.path)
    for node in (a, b):
        assert not node.op("peers"), "use isolated test nodes"
        node.op("channels", browser=True)
    a.allow(name)
    b.allow()
    old = set()
    for enabled in (False, True, True):
        if enabled:
            b.allow(name)
        connection = a.op("connect", {"url": b.path})
        for node in (a, b):
            node.wait_count("peers", 1)
            links = node.wait_count("channels", int(enabled))
            if enabled:
                row = links[0]
                assert row["services"] == [name]
                assert int(row["handle"]) != 0 and row["handle"] not in old
                old.add(row["handle"])
        b.allow()
        b.wait_count("channels", 0)
        b.wait_count("peers", 1)
        a.op("disconnect", {"id": connection["id"]})
        for node in (a, b):
            node.wait_count("peers", 0)
            node.wait_count("channels", 0)
    a.allow()
    print("Passed origin, asymmetric policy, negotiation, revocation and reconnect")


if __name__ == "__main__":
    _, service, first, left, second, right = sys.argv
    check(service, Operator(first, left), Operator(second, right))
