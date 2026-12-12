#!/usr/bin/env python3
"""A provider that lies about one file: for testing psibrowser's light mode.

    tamper-proxy.py <listen port> <provider port> <content id>

Passes every request to the provider on loopback and every answer back,
unchanged, except one: the bytes of the chunk with that content id (the
Files service's chunk door, `Content-Type: application/x-ipfs-chunk`) come
back with ONE BYTE CHANGED. Light mode must refuse that file and nothing
else. Loopback only; stopped with a signal.
"""
import socket
import sys
import threading


def read_message(stream):
    data = b""
    while b"\r\n\r\n" not in data:
        more = stream.recv(65536)
        if not more:
            return None
        data += more
    head, _, body = data.partition(b"\r\n\r\n")
    length = 0
    for line in head.split(b"\r\n")[1:]:
        name, _, value = line.partition(b":")
        if name.strip().lower() == b"content-length":
            length = int(value.strip())
    while len(body) < length:
        more = stream.recv(65536)
        if not more:
            break
        body += more
    return head, body


def serve(client, provider_port, cid):
    with client:
        message = read_message(client)
        if message is None:
            return
        head, body = message
        with socket.create_connection(("127.0.0.1", provider_port)) as provider:
            provider.sendall(head + b"\r\n\r\n" + body)
            answer = b""
            while True:
                more = provider.recv(65536)
                if not more:
                    break
                answer += more
        if b"application/x-ipfs-chunk" in head.lower() and body.strip() == cid:
            reply_head, _, reply_body = answer.partition(b"\r\n\r\n")
            if reply_body and b"chunked" not in reply_head.lower():
                at = len(reply_body) // 2
                reply_body = reply_body[:at] + bytes([reply_body[at] ^ 0x01]) + reply_body[at + 1:]
                answer = reply_head + b"\r\n\r\n" + reply_body
                print(f"changed one byte (at {at} of {len(reply_body)}) of {cid.decode()}", flush=True)
        client.sendall(answer)


def main():
    listen, provider_port, cid = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3].encode()
    server = socket.socket()
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind(("127.0.0.1", listen))
    server.listen(64)
    print(f"listening on 127.0.0.1:{listen}", flush=True)
    while True:
        client, _ = server.accept()
        threading.Thread(target=serve, args=(client, provider_port, cid), daemon=True).start()


main()
