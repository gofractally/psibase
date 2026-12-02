#!/usr/bin/env python3
"""A stand-in for the supervisor's `cli-login.html`: what the page does, with
nothing but Python's standard library, as a reference for its authors and
for clpsi's tests. (doc/src/specifications/app-architecture/client-plugins.md,
"Signing in to the terminal client through the browser".)

    cli_login_page.py <link> --account alice --key <WIF or PEM text, or a file> --chain <chain id>
        [--key-type secp256k1] [--expires <seconds from now, default 300>]
        [--paste]            print the sealed record (what a user would paste) instead of posting it
        [--nonce <n>]        post with another nonce than the link's
        [--ephemeral <hex>]  the ephemeral private key (default: random)
        [--at <unix seconds>] "now", for a reproducible record

It prints the code the page would compare with what the user typed, then the
answer of the terminal's listener (status and page), or the sealed record.

As a module: parse_link, code_of, seal_record, post.
"""
import base64
import hashlib
import hmac
import json
import os
import struct
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

LABEL = b'psibase cli-login v1'
ALPHABET = '23456789ABCDEFGHJKLMNPQRSTUVWXYZ'


def b64(data):
    return base64.urlsafe_b64encode(data).rstrip(b'=').decode()


def unb64(text):
    return base64.urlsafe_b64decode(text + '=' * (-len(text) % 4))


# ---- P-256 -------------------------------------------------------------
P = 0xffffffff00000001000000000000000000000000ffffffffffffffffffffffff
A = P - 3
B = 0x5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b
N = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551
G = (0x6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296,
     0x4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5)


def add(p, q):
    if p is None:
        return q
    if q is None:
        return p
    if p[0] == q[0] and (p[1] + q[1]) % P == 0:
        return None
    if p == q:
        slope = (3 * p[0] * p[0] + A) * pow(2 * p[1], -1, P) % P
    else:
        slope = (q[1] - p[1]) * pow(q[0] - p[0], -1, P) % P
    x = (slope * slope - p[0] - q[0]) % P
    return (x, (slope * (p[0] - x) - p[1]) % P)


def mul(k, point):
    result = None
    while k:
        if k & 1:
            result = add(result, point)
        point = add(point, point)
        k >>= 1
    return result


def encode(point):
    return b'\x04' + point[0].to_bytes(32, 'big') + point[1].to_bytes(32, 'big')


def decode(data):
    if len(data) != 65 or data[0] != 4:
        raise ValueError('a public key is the uncompressed point: 65 bytes')
    x, y = int.from_bytes(data[1:33], 'big'), int.from_bytes(data[33:], 'big')
    if (y * y - (x * x * x + A * x + B)) % P != 0:
        raise ValueError('not a point of P-256')
    return (x, y)


# ---- AES-256-GCM ---------------------------------------------------------
SBOX = None


def _sbox():
    global SBOX
    if SBOX is None:
        box, p, q = [0] * 256, 1, 1
        while True:
            p = p ^ ((p << 1) & 0xff) ^ (0x1b if p & 0x80 else 0)
            q ^= q << 1
            q ^= q << 2
            q ^= q << 4
            q &= 0xff
            if q & 0x80:
                q ^= 0x09
            x = q ^ ((q << 1 | q >> 7) & 0xff) ^ ((q << 2 | q >> 6) & 0xff) ^ ((q << 3 | q >> 5) & 0xff) ^ ((q << 4 | q >> 4) & 0xff)
            box[p] = x ^ 0x63
            if p == 1:
                break
        box[0] = 0x63
        SBOX = box
    return SBOX


def _xtime(a):
    return ((a << 1) ^ 0x1b) & 0xff if a & 0x80 else a << 1


def _expand_key(key):
    box = _sbox()
    words = [list(key[i:i + 4]) for i in range(0, 32, 4)]
    rcon = 1
    for i in range(8, 60):
        word = list(words[i - 1])
        if i % 8 == 0:
            word = [box[b] for b in word[1:] + word[:1]]
            word[0] ^= rcon
            rcon = _xtime(rcon)
        elif i % 8 == 4:
            word = [box[b] for b in word]
        words.append([a ^ b for a, b in zip(words[i - 8], word)])
    return [sum(words[i:i + 4], []) for i in range(0, 60, 4)]


def _encrypt_block(round_keys, block):
    box = _sbox()
    state = [a ^ b for a, b in zip(block, round_keys[0])]
    for round_number in range(1, 15):
        state = [box[b] for b in state]
        state = [state[(i + 4 * (i % 4)) % 16] for i in range(16)]
        if round_number != 14:
            mixed = []
            for c in range(0, 16, 4):
                a = state[c:c + 4]
                t = a[0] ^ a[1] ^ a[2] ^ a[3]
                mixed += [a[i] ^ t ^ _xtime(a[i] ^ a[(i + 1) % 4]) for i in range(4)]
            state = mixed
        state = [a ^ b for a, b in zip(state, round_keys[round_number])]
    return bytes(state)


def _ghash_mul(x, h):
    z, v = 0, h
    for i in range(127, -1, -1):
        if (x >> i) & 1:
            z ^= v
        v = (v >> 1) ^ (0xe1 << 120) if v & 1 else v >> 1
    return z


def aes_256_gcm(key, nonce, plaintext, decrypt=False):
    """Seals (the ciphertext and its 16-byte tag) or, with decrypt, opens."""
    keys = _expand_key(key)
    h = int.from_bytes(_encrypt_block(keys, bytes(16)), 'big')
    data = plaintext[:-16] if decrypt else plaintext
    out = bytearray()
    for i in range(0, len(data), 16):
        stream = _encrypt_block(keys, nonce + struct.pack('>I', 2 + i // 16))
        out += bytes(a ^ b for a, b in zip(data[i:i + 16], stream))
    ciphertext = data if decrypt else bytes(out)
    y = 0
    padded = ciphertext + bytes(-len(ciphertext) % 16) + struct.pack('>QQ', 0, 8 * len(ciphertext))
    for i in range(0, len(padded), 16):
        y = _ghash_mul(y ^ int.from_bytes(padded[i:i + 16], 'big'), h)
    tag = bytes(a ^ b for a, b in zip(y.to_bytes(16, 'big'), _encrypt_block(keys, nonce + b'\x00\x00\x00\x01')))
    if decrypt:
        if not hmac.compare_digest(tag, plaintext[-16:]):
            raise ValueError('it does not open')
        return bytes(out)
    return ciphertext + tag


# ---- HPKE (RFC 9180), base mode: DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-256-GCM
KEM_SUITE = b'KEM\x00\x10'
HPKE_SUITE = b'HPKE\x00\x10\x00\x01\x00\x02'


def _extract(salt, ikm):
    return hmac.new(salt or bytes(32), ikm, hashlib.sha256).digest()


def _expand(prk, info, length):
    out, block, counter = b'', b'', 1
    while len(out) < length:
        block = hmac.new(prk, block + info + bytes([counter]), hashlib.sha256).digest()
        out += block
        counter += 1
    return out[:length]


def _labeled_extract(suite, salt, label, ikm):
    return _extract(salt, b'HPKE-v1' + suite + label + ikm)


def _labeled_expand(suite, prk, label, info, length):
    return _expand(prk, struct.pack('>H', length) + b'HPKE-v1' + suite + label + info, length)


def _key_schedule(dh, enc, recipient, info):
    eae_prk = _labeled_extract(KEM_SUITE, b'', b'eae_prk', dh)
    shared = _labeled_expand(KEM_SUITE, eae_prk, b'shared_secret', enc + recipient, 32)
    context = b'\x00' + _labeled_extract(HPKE_SUITE, b'', b'psk_id_hash', b'') + _labeled_extract(HPKE_SUITE, b'', b'info_hash', info)
    secret = _labeled_extract(HPKE_SUITE, shared, b'secret', b'')
    return _labeled_expand(HPKE_SUITE, secret, b'key', context, 32), _labeled_expand(HPKE_SUITE, secret, b'base_nonce', context, 12)


def hpke_seal(recipient, info, plaintext, ephemeral=None):
    """`recipient`: the 65-byte public key. Returns enc (65 bytes) || ciphertext || tag."""
    secret = ephemeral or (int.from_bytes(os.urandom(32), 'big') % (N - 1) + 1)
    enc = encode(mul(secret, G))
    dh = mul(secret, decode(recipient))[0].to_bytes(32, 'big')
    key, nonce = _key_schedule(dh, enc, recipient, info)
    return enc + aes_256_gcm(key, nonce, plaintext)


def hpke_open(recipient_secret, info, sealed):
    enc = sealed[:65]
    dh = mul(recipient_secret, decode(enc))[0].to_bytes(32, 'big')
    key, nonce = _key_schedule(dh, enc, encode(mul(recipient_secret, G)), info)
    return aes_256_gcm(key, nonce, sealed[65:], decrypt=True)


# ---- the page --------------------------------------------------------------
def parse_link(link):
    """The one-time public key (65 bytes), the port and the nonce (bytes) of a link's fragment."""
    fragment = dict(pair.split('=', 1) for pair in link.split('#', 1)[1].split('&'))
    if fragment.get('v') != '1':
        raise ValueError('a link of another version')
    port = int(fragment['p'])
    if not 1024 <= port <= 65535:
        raise ValueError('the port is not one a terminal listens on')
    public = unb64(fragment['k'])
    decode(public)
    return public, port, unb64(fragment['n'])


def code_of(public, nonce, port):
    """What the user reads off the terminal: a checksum of the link."""
    bits = int.from_bytes(hashlib.sha256(LABEL + public + nonce + struct.pack('>H', port)).digest()[:5], 'big')
    text = ''.join(ALPHABET[(bits >> (35 - 5 * i)) & 31] for i in range(8))
    return text[:4] + '-' + text[4:]


def seal_record(public, nonce, chain, account, key_type, private_key, expires, ephemeral=None):
    """The sealed record, base64url: what is posted as `b`, or pasted."""
    record = {'v': 1, 'chain': chain, 'account': account, 'keyType': key_type, 'privateKey': private_key, 'expires': expires}
    plaintext = json.dumps(record, separators=(',', ':')).encode()
    return b64(hpke_seal(public, LABEL + nonce, plaintext, ephemeral))


def post(port, sealed, nonce):
    """The form's POST, to exactly this address. Returns (status, page)."""
    body = urllib.parse.urlencode({'b': sealed, 'n': b64(nonce)}).encode()
    request = urllib.request.Request('http://127.0.0.1:%d/cli-login' % port, data=body,
                                     headers={'Content-Type': 'application/x-www-form-urlencoded'})
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        with opener.open(request, timeout=90) as reply:
            return reply.status, reply.read().decode()
    except urllib.error.HTTPError as error:
        return error.code, error.read().decode()


def main():
    args = sys.argv[1:]

    def option(name, default=None):
        return args[args.index(name) + 1] if name in args else default
    public, port, nonce = parse_link(args[0])
    print('code', code_of(public, nonce, port))
    key = option('--key')
    if os.path.exists(key):
        key = open(key).read().strip()
    now = int(option('--at', time.time()))
    ephemeral = option('--ephemeral')
    sealed = seal_record(public, nonce, option('--chain'), option('--account'), option('--key-type', 'secp256k1'), key,
                         now + int(option('--expires', '300')), int(ephemeral, 16) if ephemeral else None)
    if '--paste' in args:
        print('b', sealed)
        return
    send_nonce = unb64(option('--nonce')) if '--nonce' in args else nonce
    try:
        status, page = post(port, sealed, send_nonce)
    except (urllib.error.URLError, OSError) as error:
        print('refused', error)
        sys.exit(2)
    print('status', status)
    print(page)


if __name__ == '__main__':
    main()
