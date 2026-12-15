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


def account_to_number(s):
    if not s:
        return 0
    base, sep, suffix = s.partition("+")
    if sep and (not re.fullmatch("[1-9][0-9]{0,2}", suffix) or int(suffix) > 255):
        raise InvalidName(s)
    sub = int(suffix or "0")
    if re.fullmatch("#[89a-f][0-9a-f]{13}00", base):
        return int(base[1:], 16) | sub
    if not _valid(base):
        raise InvalidName(s)
    payload = encode(base)
    if payload is None:
        payload = (1 << 55) | (_seahash(base.encode("ascii")) & ((1 << 55) - 1))
    return (payload << 8) | sub


def number_to_account(n):
    if not 0 <= n < 1 << 64:
        raise InvalidName(n)
    if n >> 63:
        base = f"#{n & ~255:016x}"
    else:
        base = decode(n >> 8)
        if not _valid(base):
            return ""
    return base + (f"+{n & 255}" if n & 255 else "")
