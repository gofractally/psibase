"""Psibase account IDs for the Python integration tests."""

import re
from name_encoder import encode, decode


_M = (1 << 64) - 1
_P1, _P2, _P3, _P4, _P5 = (0x9E3779B185EBCA87, 0xC2B2AE3D27D4EB4F, 0x165667B19E3779F9,
                           0x85EBCA77C2B2AE63, 0x27D4EB2F165667C5)


def _rotl(x, r):
    return ((x << r) | (x >> (64 - r))) & _M


def _round(acc, word):
    return (_rotl((acc + word * _P2) & _M, 31) * _P1) & _M


def xxh64(data):
    """XXH64 (xxHash, 64 bits) with seed 0: the hash of a name whose
    arithmetic code does not fit. PSIO's method codec uses the same function."""
    n, i, h = len(data), 0, _P5
    word = lambda at, size: int.from_bytes(data[at:at + size], "little")
    if n >= 32:
        v = [(_P1 + _P2) & _M, _P2, 0, (-_P1) & _M]
        while i + 32 <= n:
            v = [_round(v[k], word(i + 8 * k, 8)) for k in range(4)]
            i += 32
        h = (_rotl(v[0], 1) + _rotl(v[1], 7) + _rotl(v[2], 12) + _rotl(v[3], 18)) & _M
        for lane in v:
            h = ((h ^ _round(0, lane)) * _P1 + _P4) & _M
    h = (h + n) & _M
    while i + 8 <= n:
        h ^= _round(0, word(i, 8))
        h = (_rotl(h, 27) * _P1 + _P4) & _M
        i += 8
    if i + 4 <= n:
        h ^= (word(i, 4) * _P1) & _M
        h = (_rotl(h, 23) * _P2 + _P3) & _M
        i += 4
    while i < n:
        h ^= (data[i] * _P5) & _M
        h = (_rotl(h, 11) * _P1) & _M
        i += 1
    h ^= h >> 33
    h = (h * _P2) & _M
    h ^= h >> 29
    h = (h * _P3) & _M
    return h ^ (h >> 32)


class InvalidName(Exception):
    pass


def _valid(name):
    return (0 < len(name) <= 24 and not name.startswith("-")
            and not name.endswith("-") and "--" not in name
            and re.fullmatch("[a-z0-9-]+", name))


# The text of an ID with no spelling: "#" and 13 of these (lower-case RFC 4648
# base32), the number big-endian, the first character its top 4 bits.
_BASE32 = "abcdefghijklmnopqrstuvwxyz234567"


def account_to_number(s):
    if not s:
        return 0
    base, sep, suffix = s.partition("+")
    if sep and (not re.fullmatch("[1-9][0-9]{0,2}", suffix) or int(suffix) > 255):
        raise InvalidName(s)
    sub = int(suffix or "0")
    if re.fullmatch("#[a-p][a-z2-7]{10}[aiqy]a", base):
        # One text per ID: the # form of a primary that has a spelling is
        # refused, and so is the null account's without a suffix.
        n = 0
        for c in base[1:]:
            n = (n << 5) | _BASE32.index(c)
        if not n >> 63 and (_valid(decode(n >> 8)) or not n | sub):
            raise InvalidName(s)
        return n | sub
    if not _valid(base):
        raise InvalidName(s)
    payload = encode(base)
    if payload is None:
        payload = (1 << 55) | (xxh64(base.encode("ascii")) & ((1 << 55) - 1))
    return (payload << 8) | sub


def number_to_account(n):
    if not 0 <= n < 1 << 64:
        raise InvalidName(n)
    if not n:
        return ""
    base = "" if n >> 63 else decode(n >> 8)
    if not _valid(base):
        n0 = n & ~255
        base = "#" + _BASE32[n0 >> 60] + "".join(_BASE32[(n0 >> i) & 31] for i in range(55, -1, -5))
    return base + (f"+{n & 255}" if n & 255 else "")
