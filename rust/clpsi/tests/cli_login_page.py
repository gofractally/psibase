#!/usr/bin/env python3
"""A stand-in for the supervisor's `cli-login.html`: what the page does, with
nothing but Python's standard library, as a reference for its authors and
for clpsi's tests. (doc/src/specifications/app-architecture/client-plugins.md,
"Signing in to the terminal client through the browser".)

    cli_login_page.py <link> --account alice --key <WIF or PEM text, or a file> --chain <chain id>
        [--code <code>]      the code the person typed: unless it is this link's for this account,
                             nothing is sealed (exit 3), as on the page
        [--key-type secp256k1] [--expires <seconds from now, default 300>]
        [--paste]            print the sealed record (what a user would paste) instead of posting it
        [--nonce <n>]        post with another nonce than the link's
        [--ephemeral <hex>]  the ephemeral private key (default: random)
        [--at <unix seconds>] "now", for a reproducible record
    cli_login_page.py --rfc      check this file's HPKE against RFC 9180's own vectors (Appendix A.3.1)
    cli_login_page.py --vector   print the specification's test vector (cli-login-vector.txt)

It prints the code the page works out from the link and the account (the page
itself never shows it: the person types the terminal's), then the answer of
the terminal's listener (status and page), or the sealed record.

As a module: parse_link, code_of, seal_record, post, ROOTS.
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

LABEL = b'psibase cli-login v2'
ALPHABET = '23456789ABCDEFGHJKMNPQRSTUVWXYZ'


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


# ---- AES-128-GCM (any AES key size) -------------------------------------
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
    """The round keys of AES for a key of 16, 24 or 32 bytes."""
    box = _sbox()
    nk = len(key) // 4
    rounds = nk + 6
    words = [list(key[i:i + 4]) for i in range(0, len(key), 4)]
    rcon = 1
    for i in range(nk, 4 * (rounds + 1)):
        word = list(words[i - 1])
        if i % nk == 0:
            word = [box[b] for b in word[1:] + word[:1]]
            word[0] ^= rcon
            rcon = _xtime(rcon)
        elif nk > 6 and i % nk == 4:
            word = [box[b] for b in word]
        words.append([a ^ b for a, b in zip(words[i - nk], word)])
    return [sum(words[i:i + 4], []) for i in range(0, 4 * (rounds + 1), 4)]


def _encrypt_block(round_keys, block):
    box = _sbox()
    last = len(round_keys) - 1
    state = [a ^ b for a, b in zip(block, round_keys[0])]
    for round_number in range(1, last + 1):
        state = [box[b] for b in state]
        state = [state[(i + 4 * (i % 4)) % 16] for i in range(16)]
        if round_number != last:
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


def aes_gcm(key, nonce, plaintext, aad=b'', decrypt=False):
    """Seals (the ciphertext and its 16-byte tag) or, with decrypt, opens.
    The key's length chooses AES-128, -192 or -256; the nonce is 12 bytes."""
    keys = _expand_key(key)
    h = int.from_bytes(_encrypt_block(keys, bytes(16)), 'big')
    data = plaintext[:-16] if decrypt else plaintext
    out = bytearray()
    for i in range(0, len(data), 16):
        stream = _encrypt_block(keys, nonce + struct.pack('>I', 2 + i // 16))
        out += bytes(a ^ b for a, b in zip(data[i:i + 16], stream))
    ciphertext = data if decrypt else bytes(out)
    y = 0
    padded = aad + bytes(-len(aad) % 16) + ciphertext + bytes(-len(ciphertext) % 16) + struct.pack('>QQ', 8 * len(aad), 8 * len(ciphertext))
    for i in range(0, len(padded), 16):
        y = _ghash_mul(y ^ int.from_bytes(padded[i:i + 16], 'big'), h)
    tag = bytes(a ^ b for a, b in zip(y.to_bytes(16, 'big'), _encrypt_block(keys, nonce + b'\x00\x00\x00\x01')))
    if decrypt:
        if not hmac.compare_digest(tag, plaintext[-16:]):
            raise ValueError('it does not open')
        return bytes(out)
    return ciphertext + tag


# ---- HPKE (RFC 9180), base mode: DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-128-GCM
# (kem_id 0x0010, kdf_id 0x0001, aead_id 0x0001: the suite of the RFC's appendix A.3)
KEM_SUITE = b'KEM\x00\x10'
HPKE_SUITE = b'HPKE\x00\x10\x00\x01\x00\x01'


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


def derive_key_pair(ikm):
    """DeriveKeyPair of DHKEM(P-256) (RFC 9180, 7.1.3): the private key, a number."""
    prk = _labeled_extract(KEM_SUITE, b'', b'dkp_prk', ikm)
    for counter in range(256):
        secret = int.from_bytes(_labeled_expand(KEM_SUITE, prk, b'candidate', bytes([counter]), 32), 'big')
        if 0 < secret < N:
            return secret
    raise ValueError('no key could be derived')


def _shared_secret(dh, enc, recipient):
    eae_prk = _labeled_extract(KEM_SUITE, b'', b'eae_prk', dh)
    return _labeled_expand(KEM_SUITE, eae_prk, b'shared_secret', enc + recipient, 32)


def _key_schedule(shared, info):
    """Base mode: (key, base nonce, exporter secret, key schedule context, secret)."""
    context = b'\x00' + _labeled_extract(HPKE_SUITE, b'', b'psk_id_hash', b'') + _labeled_extract(HPKE_SUITE, b'', b'info_hash', info)
    secret = _labeled_extract(HPKE_SUITE, shared, b'secret', b'')
    return (_labeled_expand(HPKE_SUITE, secret, b'key', context, 16), _labeled_expand(HPKE_SUITE, secret, b'base_nonce', context, 12),
            _labeled_expand(HPKE_SUITE, secret, b'exp', context, 32), context, secret)


def _nonce(base_nonce, seq):
    return (int.from_bytes(base_nonce, 'big') ^ seq).to_bytes(12, 'big')


def hpke_seal(recipient, info, plaintext, ephemeral=None, aad=b'', seq=0):
    """`recipient`: the 65-byte public key. Returns enc (65 bytes) || ciphertext || tag.
    A sign-in's record is one message: sequence number 0, no associated data."""
    secret = ephemeral or (int.from_bytes(os.urandom(32), 'big') % (N - 1) + 1)
    enc = encode(mul(secret, G))
    dh = mul(secret, decode(recipient))[0].to_bytes(32, 'big')
    key, base_nonce = _key_schedule(_shared_secret(dh, enc, recipient), info)[:2]
    return enc + aes_gcm(key, _nonce(base_nonce, seq), plaintext, aad)


def hpke_open(recipient_secret, info, sealed, aad=b'', seq=0):
    enc = sealed[:65]
    recipient = encode(mul(recipient_secret, G))
    dh = mul(recipient_secret, decode(enc))[0].to_bytes(32, 'big')
    key, base_nonce = _key_schedule(_shared_secret(dh, enc, recipient), info)[:2]
    return aes_gcm(key, _nonce(base_nonce, seq), sealed[65:], aad, decrypt=True)


def rfc_9180_a_3_1():
    """RFC 9180, Appendix A.3.1 (base mode of this suite) and A.3.1.1: the
    numbers of the published text. Raises if this implementation differs."""
    h = bytes.fromhex
    info = h('4f6465206f6e2061204772656369616e2055726e')
    sk_e = derive_key_pair(h('4270e54ffd08d79d5928020af4686d8f6b7d35dbe470265f1f5aa22816ce860e'))
    sk_r = derive_key_pair(h('668b37171f1072f3cf12ea8a236a45df23fc13b82af3609ad1e354f6ef817550'))
    assert sk_e == int('4995788ef4b9d6132b249ce59a77281493eb39af373d236a1fe415cb0c2d7beb', 16), 'skEm'
    assert sk_r == int('f3ce7fdae57e1a310d87f1ebbde6f328be0a99cdbcadf4d6589cf29de4b8ffd2', 16), 'skRm'
    enc, pk_r = encode(mul(sk_e, G)), encode(mul(sk_r, G))
    assert enc.hex() == '04a92719c6195d5085104f469a8b9814d5838ff72b60501e2c4466e5e67b325ac98536d7b61a1af4b78e5b7f951c0900be863c403ce65c9bfcb9382657222d18c4', 'pkEm'
    assert pk_r.hex() == '04fe8c19ce0905191ebc298a9245792531f26f0cece2460639e8bc39cb7f706a826a779b4cf969b8a0e539c7f62fb3d30ad6aa8f80e30f1d128aafd68a2ce72ea0', 'pkRm'
    shared = _shared_secret(mul(sk_e, decode(pk_r))[0].to_bytes(32, 'big'), enc, pk_r)
    assert shared.hex() == 'c0d26aeab536609a572b07695d933b589dcf363ff9d93c93adea537aeabb8cb8', 'shared_secret'
    key, base_nonce, exporter, context, secret = _key_schedule(shared, info)
    assert context.hex() == '00b88d4e6d91759e65e87c470e8b9141113e9ad5f0c8ceefc1e088c82e6980500798e486f9c9c09c9b5c753ac72d6005de254c607d1b534ed11d493ae1c1d9ac85'
    assert secret.hex() == '2eb7b6bf138f6b5aff857414a058a3f1750054a9ba1f72c2cf0684a6f20b10e1', 'secret'
    assert key.hex() == '868c066ef58aae6dc589b6cfdd18f97e', 'key'
    assert base_nonce.hex() == '4e0bc5018beba4bf004cca59', 'base_nonce'
    assert exporter.hex() == '14ad94af484a7ad3ef40e9f3be99ecc6fa9036df9d4920548424df127ee0d99f', 'exporter_secret'
    pt = h('4265617574792069732074727574682c20747275746820626561757479')
    for seq, aad, ct in [
            (0, '436f756e742d30', '5ad590bb8baa577f8619db35a36311226a896e7342a6d836d8b7bcd2f20b6c7f9076ac232e3ab2523f39513434'),
            (1, '436f756e742d31', 'fa6f037b47fc21826b610172ca9637e82d6e5801eb31cbd3748271affd4ecb06646e0329cbdf3c3cd655b28e82'),
            (2, '436f756e742d32', '895cabfac50ce6c6eb02ffe6c048bf53b7f7be9a91fc559402cbc5b8dcaeb52b2ccc93e466c28fb55fed7a7fec'),
            (256, '436f756e742d323536', '10f179686aa2caec1758c8e554513f16472bd0a11e2a907dde0b212cbe87d74f367f8ffe5e41cd3e9962a6afb2')]:
        sealed = hpke_seal(pk_r, info, pt, sk_e, h(aad), seq)
        assert sealed[65:].hex() == ct, 'the ciphertext of sequence number %d' % seq
        assert hpke_open(sk_r, info, sealed, h(aad), seq) == pt
    return True


# ---- the page --------------------------------------------------------------
def parse_link(link):
    """The one-time public key (65 bytes), the port, the nonce (bytes) and the machine's name of a link's fragment."""
    fragment = dict(pair.split('=', 1) for pair in link.split('#', 1)[1].split('&'))
    if fragment.get('v') != '2':
        raise ValueError('a link of another version')
    if sorted(fragment) != ['k', 'm', 'n', 'p', 'v']:
        raise ValueError('not a link a terminal writes')
    machine = fragment['m']
    if not 1 <= len(machine) <= 63 or any(not (c.isascii() and (c.isalnum() or c in '.-')) for c in machine):
        raise ValueError('not a machine name a terminal writes')
    port = int(fragment['p'])
    if not 1024 <= port <= 65535:
        raise ValueError('the port is not one a terminal listens on')
    public = unb64(fragment['k'])
    decode(public)
    return public, port, unb64(fragment['n']), machine


def code_of(public, nonce, port, machine, account):
    """What the user reads off the terminal and types into the page: of the link and of the account."""
    def named(name):
        return bytes([len(name)]) + name.encode()
    data = LABEL + public + nonce + struct.pack('>H', port) + named(machine) + named(account)
    number = int.from_bytes(hashlib.sha256(data).digest()[:8], 'big') % 31 ** 12
    text = ''.join(ALPHABET[number // 31 ** (11 - i) % 31] for i in range(12))
    return text[:4] + '-' + text[4:8] + '-' + text[8:]


# Key roots for a stand-in account: two private keys of the curve with a chain code each, and a master.
# (No passkey made them; a terminal takes them as it takes the page's.)
ROOTS = {'enc': '01' * 32 + 'a1' * 32, 'sig': '02' * 32 + 'a2' * 32, 'master': '03' * 32}


def seal_record(public, nonce, chain, account, key_type, private_key, expires, ephemeral=None, roots=ROOTS, v=2):
    """The sealed record, base64url: what is posted as `b`, or pasted."""
    record = {'v': v, 'chain': chain, 'account': account, 'keyType': key_type, 'privateKey': private_key, 'expires': expires}
    if roots is not None:
        record['roots'] = roots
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


def vector():
    """The test vector of the specification, as the lines of cli-login-vector.txt."""
    recipient, ephemeral = int('11' * 32, 16), int('22' * 32, 16)
    public, nonce, port, machine, account = encode(mul(recipient, G)), bytes(range(16)), 49152, 'laptop.local', 'alice'
    plaintext = ('{"v":2,"chain":"c0ffee","account":"alice","keyType":"secp256k1",'
                 '"privateKey":"KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn","expires":2000000000,'
                 '"roots":{"enc":"%s","sig":"%s","master":"%s"}}' % ('aa' * 64, 'bb' * 64, 'cc' * 32)).encode()
    sealed = hpke_seal(public, LABEL + nonce, plaintext, ephemeral)
    assert hpke_open(recipient, LABEL + nonce, sealed) == plaintext
    return [
        'suite DHKEM(P-256, HKDF-SHA256) / HKDF-SHA256 / AES-128-GCM, base mode (RFC 9180: kem_id 0x0010, kdf_id 0x0001, aead_id 0x0001)',
        'recipient-private-key ' + '11' * 32,
        'recipient-public-key ' + public.hex(),
        'k ' + b64(public),
        'nonce ' + nonce.hex(),
        'n ' + b64(nonce),
        'port %d' % port,
        'machine ' + machine,
        'account ' + account,
        'code ' + code_of(public, nonce, port, machine, account),
        'info ' + (LABEL + nonce).hex(),
        'ephemeral-private-key ' + '22' * 32,
        'plaintext ' + plaintext.decode(),
        'sealed ' + sealed.hex(),
        'b ' + b64(sealed),
    ]


def main():
    args = sys.argv[1:]
    if args[:1] == ['--rfc']:
        rfc_9180_a_3_1()
        print('RFC 9180 A.3.1: this implementation gives the published numbers')
        return
    if args[:1] == ['--vector']:
        print('\n'.join(vector()))
        return

    def option(name, default=None):
        return args[args.index(name) + 1] if name in args else default
    public, port, nonce, machine = parse_link(args[0])
    print('machine', machine)
    print('code', code_of(public, nonce, port, machine, option('--account')))
    if '--code' in args and option('--code').replace('-', '').replace(' ', '').upper() != code_of(
            public, nonce, port, machine, option('--account')).replace('-', ''):
        print('refused: that is not the code of the terminal this link is from, for this account')
        sys.exit(3)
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
