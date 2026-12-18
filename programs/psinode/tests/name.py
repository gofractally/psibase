"""Psibase account IDs for the Python integration tests."""

import re
from psio._names import _seahash
from name_encoder import encode, decode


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
        payload = (1 << 55) | (_seahash(base.encode("ascii")) & ((1 << 55) - 1))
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
