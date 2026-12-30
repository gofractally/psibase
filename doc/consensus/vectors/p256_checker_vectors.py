#!/usr/bin/env python3
"""Keys, digests and signatures of P-256 (secp256r1) at three edges of the rule (a key
coordinate written with the field prime added, r of zero, a digest of 0 modulo the group
order), and the maker of the vector file beside it:

    p256-checkers.json    for each case a key, a digest and a signature as a checker is
                          handed them, and whether the rule accepts or refuses

    p256_checker_vectors.py OUTPUT_DIRECTORY
    p256_checker_vectors.py --check [DIRECTORY]

The first writes the file into OUTPUT_DIRECTORY. The second writes nothing: it compares what
it would write with the file in DIRECTORY (the directory of this program where none is given),
byte for byte, and exits 1 where they differ.

Everything is worked out here in whole numbers: the curve, the points, the signatures and the
answer of the rule to each case. It imports no checker's code and no library of curves, so the
file is a reading of the rule by itself, and every checker is held to it.

Python 3, standard library only.
"""
import json
import os
import sys

FILE = "p256-checkers.json"

# ---------------------------------------------------------------------------------------------
# The curve: y^2 = x^3 - 3x + b modulo the field prime p, with n points
# ---------------------------------------------------------------------------------------------

P = 0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF
N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
B = 0x5AC635D8AA3A93E7B3EBBD55769886BC651D06B0CC53B0F63BCE3C3E27D2604B
G = (0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296,
     0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5)

assert P == 2**256 - 2**224 + 2**192 + 2**96 - 1 and P % 4 == 3


def inverse(a, m):
    """1/a modulo the prime m, for an a that is not 0 modulo m."""
    assert a % m
    return pow(a % m, m - 2, m)


def on_curve(x, y):
    return (y * y - (x * x * x - 3 * x + B)) % P == 0


def add(one, other):
    """The sum of two points. A point is (x, y); None is the point at infinity."""
    if one is None:
        return other
    if other is None:
        return one
    (x1, y1), (x2, y2) = one, other
    if x1 == x2:
        if (y1 + y2) % P == 0:
            return None
        slope = (3 * x1 * x1 - 3) * inverse(2 * y1, P) % P
    else:
        slope = (y2 - y1) * inverse(x2 - x1, P) % P
    x3 = (slope * slope - x1 - x2) % P
    return x3, (slope * (x1 - x3) - y1) % P


def times(k, point):
    """k times a point, for a k that is 0 or more."""
    result = None
    while k:
        if k & 1:
            result = add(result, point)
        point = add(point, point)
        k >>= 1
    return result


def square_root(v):
    """A y with y^2 = v modulo p, or None where there is none (p is 3 modulo 4)."""
    y = pow(v % P, (P + 1) // 4, P)
    return y if (y * y - v) % P == 0 else None


def only_root(c):
    """The x with x^3 - 3x + c = 0 modulo p where there is exactly one, else None.

    The roots modulo p of a polynomial are the roots it shares with x^p - x. So x^p is worked
    out modulo the cubic (a polynomial below it is three numbers, lowest first; x^3 is 3x - c
    there), and the greatest common divisor of x^p - x and the cubic is taken: of degree 1
    where the cubic has one root, which is then read off it."""
    def product(u, v):
        w = [0] * 5
        for i in range(3):
            for j in range(3):
                w[i + j] += u[i] * v[j]
        # x^4 = 3x^2 - cx, then x^3 = 3x - c
        w[2] += 3 * w[4]
        w[1] -= c * w[4]
        w[1] += 3 * w[3]
        w[0] -= c * w[3]
        return [w[0] % P, w[1] % P, w[2] % P]

    power = [1, 0, 0]
    for bit in bin(P)[2:]:
        power = product(power, power)
        if bit == "1":
            power = product(power, [0, 1, 0])

    def trimmed(u):
        u = [a % P for a in u]
        while u and u[-1] == 0:
            u.pop()
        return u

    def remainder(u, v):
        u = trimmed(u)
        while len(u) >= len(v):
            factor = u[-1] * inverse(v[-1], P) % P
            shift = len(u) - len(v)
            u = trimmed([a - factor * v[i - shift] if i >= shift else a
                         for i, a in enumerate(u)])
        return u

    high, low = [c % P, P - 3, 0, 1], trimmed([power[0], power[1] - 1, power[2]])
    while low:
        high, low = low, remainder(high, low)
    if len(high) != 2:
        return None
    x = -high[0] * inverse(high[1], P) % P
    assert (x * x * x - 3 * x + c) % P == 0
    return x


# ---------------------------------------------------------------------------------------------
# The rule
# ---------------------------------------------------------------------------------------------


def number(b):
    return int.from_bytes(b, "big")


def bytes32(n):
    return n.to_bytes(32, "big")


def key_point(point):
    """The point of the curve that the bytes of a key name, or None where they name none:
    04, X, Y or 02/03, X, each coordinate a number BELOW p in 32 bytes."""
    if len(point) == 65 and point[0] == 4:
        x, y = number(point[1:33]), number(point[33:])
        return (x, y) if x < P and y < P and on_curve(x, y) else None
    if len(point) == 33 and point[0] in (2, 3):
        x = number(point[1:])
        y = square_root(x * x * x - 3 * x + B) if x < P else None
        if y is None:
            return None
        return (x, y if y & 1 == point[0] & 1 else P - y)
    return None


def rule_accepts(point, digest, signature):
    """ECDSA verification (FIPS 186-5, 6.4.2), with the chain's two rules of form: a key is
    written one way (key_point), and s is at most n/2."""
    assert len(digest) == 32 and len(signature) == 64
    q = key_point(point)
    r, s = number(signature[:32]), number(signature[32:])
    if q is None or not 1 <= r < N or not 1 <= s <= N // 2:
        return False
    e = number(digest) % N
    w = inverse(s, N)
    at = add(times(e * w % N, G), times(r * w % N, q))
    return at is not None and at[0] % N == r


# ---------------------------------------------------------------------------------------------
# The keys and the signatures
# ---------------------------------------------------------------------------------------------


def low(s):
    return s if s <= N // 2 else N - s


def backwards(q, u1, u2):
    """A digest and a signature that verify under a point nobody knows the private key of:
    the equation of verification read backwards. With R = u1*G + u2*q: r is R's x modulo n,
    s is r/u2 and the digest is u1*s. (r, n - s) verifies for the same digest, since it
    gives -R, whose x is R's.)"""
    at = add(times(u1, G), times(u2, q))
    r = at[0] % N
    s = r * inverse(u2, N) % N
    e = u1 * s % N
    assert r and s and e
    return bytes32(e), bytes32(r) + bytes32(low(s))


def signed(d, k, digest):
    """The signature of a digest by the private key d with the number k."""
    r = times(k, G)[0] % N
    s = inverse(k, N) * (number(digest) + r * d) % N
    assert r and s
    return bytes32(r) + bytes32(low(s))


def uncompressed(x, y):
    """04, X, Y with each coordinate as the number it is handed, which may be p or more."""
    return b"\x04" + bytes32(x) + bytes32(y)


def compressed(x, y):
    return bytes([2 + (y & 1)]) + bytes32(x)


# The key with the smallest X above 0, and the key with the smallest Y above 0 that has one X.
SMALL_X = next((x, y) for x in range(1, 100)
               for y in [square_root(x * x * x - 3 * x + B)] if y is not None)
SMALL_Y = next((x, y) for y in range(1, 100)
               for x in [only_root(B - y * y)] if x is not None)
assert on_curve(*SMALL_X) and on_curve(*SMALL_Y)
# Each has room for p above it in 32 bytes.
assert SMALL_X[0] + P < 2**256 and SMALL_Y[1] + P < 2**256

# A key whose private key is written here, and the number its signatures are made with. Both
# are made up for this file and guard nothing.
D = 0x0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF
K = 0xFEDCBA9876543210FEDCBA9876543210FEDCBA9876543210FEDCBA9876543210
assert 0 < D < N and 0 < K < N
KNOWN = times(D, G)

# The DER SubjectPublicKeyInfo of a P-256 key, up to the point: a claim holds the whole.
SPKI = {65: bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200"),
        33: bytes.fromhex("3039301306072a8648ce3d020106082a8648ce3d030107032200")}

ACCEPTED, REFUSED = "accepted", "refused"


def cases():
    x_digest, x_signature = backwards(SMALL_X, 11, 13)
    y_digest, y_signature = backwards(SMALL_Y, 17, 19)
    plain = bytes([0x5A]) * 32
    zero = bytes(32)
    order = bytes32(N)
    assert number(plain) % N and number(zero) % N == 0 and number(order) % N == 0
    of_plain = signed(D, K, plain)
    of_zero = signed(D, K, zero)
    known = uncompressed(*KNOWN)
    r_zero = bytes32(0)
    one = bytes32(1)

    # (the name, the point, the digest, the signature, what the rule says)
    table = [
        ("a key with a small X, written as it is: 04, X, Y",
         uncompressed(*SMALL_X), x_digest, x_signature, ACCEPTED),
        ("the same key with X written as X + p",
         uncompressed(SMALL_X[0] + P, SMALL_X[1]), x_digest, x_signature, REFUSED),
        ("the same key compressed, written as it is: 02 or 03, X",
         compressed(*SMALL_X), x_digest, x_signature, ACCEPTED),
        ("the same key compressed, with X written as X + p",
         compressed(SMALL_X[0] + P, SMALL_X[1]), x_digest, x_signature, REFUSED),
        ("a key with a small Y, written as it is: 04, X, Y",
         uncompressed(*SMALL_Y), y_digest, y_signature, ACCEPTED),
        ("the same key with Y written as Y + p",
         uncompressed(SMALL_Y[0], SMALL_Y[1] + P), y_digest, y_signature, REFUSED),
        ("a key whose private key is known, a digest that is not 0 modulo n",
         known, plain, of_plain, ACCEPTED),
        ("that signature with r of zero",
         known, plain, r_zero + of_plain[32:], REFUSED),
        ("r of zero and s of 1 over that digest",
         known, plain, r_zero + one, REFUSED),
        ("the known key's signature of a digest of 32 zero bytes",
         known, zero, of_zero, ACCEPTED),
        ("the same signature over the bytes of n, which are 0 modulo n",
         known, order, of_zero, ACCEPTED),
        ("r of zero and s of 1 over a digest of 32 zero bytes",
         known, zero, r_zero + one, REFUSED),
        ("r of zero and s of 1 over the bytes of n",
         known, order, r_zero + one, REFUSED),
        ("r of zero and s of 1 over a digest of 32 zero bytes, under the key with a small X",
         uncompressed(*SMALL_X), zero, r_zero + one, REFUSED),
    ]
    made = []
    for name, point, digest, signature, outcome in table:
        # The table states each answer and the rule works it out: they are the same.
        assert rule_accepts(point, digest, signature) == (outcome == ACCEPTED), name
        made.append({"name": name, "key": (SPKI[len(point)] + point).hex(),
                     "digest": digest.hex(), "signature": signature.hex(), "outcome": outcome})
    assert len({case["name"] for case in made}) == len(made)
    return made


def file_bytes():
    value = {
        "about": "Keys, digests and signatures of P-256 (secp256r1) at three edges of the "
                 "rule, and what the rule says of each: a key coordinate written with the "
                 "field prime added, r of zero, and a digest of 0 modulo the group order. "
                 "Written by p256_checker_vectors.py beside this file: do not edit. Bytes are "
                 "lower-case hex.",
        "rule": [
            "a case is what a checker of the curve is handed: `key`, the DER "
            "SubjectPublicKeyInfo a claim holds; `digest`, the 32 bytes that were signed; "
            "`signature`, r then s, 32 bytes each",
            "`outcome` is the rule's answer, accepted or refused. The test that puts the "
            "cases to the checkers names each case that a checker answers otherwise",
            "the rule is ECDSA verification over P-256 (FIPS 186-5, 6.4.2) with two rules of "
            "form: each coordinate of a key is written as a number below the field prime p, "
            "so that a key has one uncompressed and one compressed writing; and s is at most "
            "n/2",
            "r and s are from 1 to n - 1; the digest is read as a number and reduced modulo "
            "n, and 0 is a number like any other there",
            "p = %064x" % P,
            "n = %064x" % N,
            "a coordinate below 2^256 - p can be written with p added to it in 32 bytes: the "
            "same number modulo p, and no writing of a key. The two keys with a small "
            "coordinate are the point with the smallest X above 0 and the point with the "
            "smallest Y above 0 that has one X",
            "nobody knows the private key of those two points. Their digests and signatures "
            "are the equation of verification read backwards: with R = 11*G + 13*Q (17 and "
            "19 for the second), r is R's x modulo n, s is r/13 and the digest is 11*s",
            "the third key's private key is in the maker; it is made up for this file",
            "a digest of 0 modulo n (32 zero bytes, or the bytes of n) is the SHA-256 of no "
            "known input: a checker is handed one only by a caller that chooses the 32 bytes "
            "itself. A valid signature of it is valid; r of zero is no signature of anything",
        ],
        "cases": cases(),
    }
    return (json.dumps(value, indent=1) + "\n").encode("ascii")


def main():
    arguments = sys.argv[1:]
    check = arguments[:1] == ["--check"]
    if len(arguments) != 1 and not (check and len(arguments) == 2):
        sys.exit("usage: p256_checker_vectors.py OUTPUT_DIRECTORY | "
                 "p256_checker_vectors.py --check [DIRECTORY]")
    made = file_bytes()
    if not check:
        # (written as the bytes the check compares: no platform's line ending is put in)
        with open(os.path.join(arguments[0], FILE), "wb") as f:
            f.write(made)
        return
    directory = arguments[1] if len(arguments) == 2 else os.path.dirname(os.path.abspath(__file__))
    path = os.path.join(directory, FILE)
    with open(path, "rb") as f:
        stored = f.read()
    if stored != made:
        at = next((i for i, (a, b) in enumerate(zip(stored, made)) if a != b),
                  min(len(stored), len(made)))
        sys.exit("%s is not what p256_checker_vectors.py writes: they first differ at byte %d "
                 "(line %d)" % (path, at, stored[:at].count(b"\n") + 1))


if __name__ == "__main__":
    main()
