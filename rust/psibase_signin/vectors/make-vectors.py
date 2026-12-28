#!/usr/bin/env python3
"""Writes vectors/sign-in.json from Python's own hashlib, hmac and unicodedata.

    python3 -I make-vectors.py > sign-in.json

Nothing of the Rust crate is used here: the crate's tests hold it to what this
program wrote, and a browser's or a tool's stretch is held to the same file.
The formulas are the ones at the top of src/lib.rs. The two byte strings of
host data, HOST_DATA_WITH_NO_PASSWORD and HOST_DATA_BEFORE_A_RECORD (the pSSZ of
the host data around a record), are built here by the format's own rule
(external/psio/docs/pssz-spec.md, sections 3, 5.1, 5.5 and 7.2), not copied
from what the Rust types pack.
"""
import hashlib
import hmac
import json
import sys
import unicodedata

LOG_N, R, P, LENGTH = 17, 8, 1, 32

# An account's number as the chain packs it: 8 bytes, little endian.
ACCOUNTS = {
    "alice": bytes.fromhex("00000000008f1709"),
    "bob": bytes.fromhex("0000000000c05d5c"),
}


def sha256(data):
    return hashlib.sha256(data).digest()


def mac(key, data):
    return hmac.new(key, data, hashlib.sha256).digest()


def hkdf(secret, info):
    """HKDF-SHA256 (RFC 5869) with no salt, 32 bytes out."""
    extracted = mac(bytes(32), secret)
    return mac(extracted, info + b"\x01")


def salt(chain, account):
    return b"psibase password v1\x00" + chain + ACCOUNTS[account]


def stretch(password, chain, account):
    return hashlib.scrypt(
        password,
        salt=salt(chain, account),
        n=1 << LOG_N,
        r=R,
        p=P,
        maxmem=1 << 28,
        dklen=LENGTH,
    )


def keys(secret):
    record_key = hkdf(secret, b"psibase sign-in record v1")
    return {
        "secret": secret.hex(),
        "token_key": hkdf(secret, b"psibase sign-in token v1").hex(),
        "key": mac(record_key, b"psibase sign-in key id v1")[:8].hex(),
    }


def record(secret, account, stretched):
    record_key = hkdf(secret, b"psibase sign-in record v1")
    key = mac(record_key, b"psibase sign-in key id v1")[:8]
    tag = mac(record_key, b"psibase password record v1\x00" + ACCOUNTS[account] + stretched)
    return {
        "secret": secret.hex(),
        "account": account,
        "stretched": stretched.hex(),
        "key": key.hex(),
        "mac": tag.hex(),
    }


# HOST DATA AS pSSZ. HostData { version: u8, password: optional<PasswordRecord> }
# declares a cap, the most auth-any keeps for an account; PasswordRecord
# { key: 8 bytes, mac: 32 bytes } declares none.
VERSION = 1
HOST_DATA_CAP = 2048
KEY_AND_MAC = 8 + 32


def width(largest):
    """The bytes of a record's header and of each of its offsets: chosen from
    the record's largest size, its declared cap where it has one (section 3)."""
    return 1 if largest <= 0xFF else 2 if largest <= 0xFFFF else 4


def number(value, size):
    return value.to_bytes(size, "little")


# A record is the size of its fixed region, the fixed region, then the payloads
# its offsets name; an offset counts from the start of the fixed region (5.1).
W = width(HOST_DATA_CAP)
# PasswordRecord: all of it is fixed, and its largest size is its one size.
W_RECORD = width(1 + KEY_AND_MAC)
assert (W, W_RECORD) == (2, 1)

# HostData { version: 1, password: none }. The fixed region is `version`
# alone: the slot of a last member that is absent is left out (7.2).
HOST_DATA_WITH_NO_PASSWORD = number(1, W) + number(VERSION, 1)

# What stands before the record's key and mac in HostData { version: 1,
# password: some }. The fixed region is `version` and the offset of `password`,
# whose payload follows it at once: the record itself (5.5: no byte between),
# which begins with the size of its own fixed region.
FIXED = 1 + W
HOST_DATA_BEFORE_A_RECORD = (
    number(FIXED, W) + number(VERSION, 1) + number(FIXED, W) + number(KEY_AND_MAC, W_RECORD)
)

CHAIN_A = sha256(b"psibase sign-in vectors: chain A")
CHAIN_B = sha256(b"psibase sign-in vectors: chain B")
SECRET_1 = sha256(b"psibase sign-in vectors: a provider's secret")
SECRET_2 = sha256(b"psibase sign-in vectors: another provider's secret")

PLAIN = "correct horse battery staple"
# As a keyboard may give it: e with a combining acute accent, the ligature fi,
# the angstrom sign. NFKC makes them U+00E9, "fi" and U+00C5.
TYPED = "cafe\u0301 \ufb01n \u212b"
NORMALIZED = unicodedata.normalize("NFKC", TYPED)
assert NORMALIZED == "caf\u00e9 fin \u00c5" and NORMALIZED != TYPED


def stretched_vector(name, chain, account, password, typed=None):
    packed = password.encode("utf-8")
    vector = {"name": name, "chain": chain.hex(), "account": account}
    vector["account_number"] = ACCOUNTS[account].hex()
    if typed is not None:
        vector["typed"] = typed.encode("utf-8").hex()
    vector["password"] = packed.hex()
    vector["stretched"] = stretch(packed, chain, account).hex()
    return vector


stretched = [
    stretched_vector("alice on chain A", CHAIN_A, "alice", PLAIN),
    stretched_vector("bob on chain A, the same password", CHAIN_A, "bob", PLAIN),
    stretched_vector(
        "alice on chain B, a password with an accent", CHAIN_B, "alice", NORMALIZED, TYPED
    ),
]
of_alice = bytes.fromhex(stretched[0]["stretched"])
of_bob = bytes.fromhex(stretched[1]["stretched"])

ABOUT = [
    "The sign-in rules of a host's password accounts (rust/psibase_signin). Every value",
    "is hex. stretched = scrypt(password, salt, N = 2^17, r = 8, p = 1, 32 bytes); salt =",
    "'psibase password v1', a zero byte, the chain's id, the account's number (8 bytes,",
    "little endian). `password` is the NFKC form as UTF-8: where a vector has `typed`, a",
    "client starts from those bytes and must reach `password` before it stretches.",
    "token_key = HKDF-SHA256(secret, no salt, info 'psibase sign-in token v1'); the record",
    "key is the same with info 'psibase sign-in record v1'; key = the first 8 bytes of",
    "HMAC-SHA256(record key, 'psibase sign-in key id v1'); mac = HMAC-SHA256(record key,",
    "'psibase password record v1', a zero byte, the account's number, stretched). The",
    "host data of an account with a record is host_data_before_a_record, then key, then",
    "mac (pSSZ of HostData { version: 1, password }, a record whose declared cap is 2,048",
    "bytes, so its header and offsets are 2 bytes wide). Written by",
    "vectors/make-vectors.py from Python's hashlib and hmac and from the format's rule,",
    "not by the crate.",
]

json.dump(
    {
        "about": ABOUT,
        "scrypt": {"log_n": LOG_N, "r": R, "p": P, "length": LENGTH},
        "stretched": stretched,
        "keys": [keys(SECRET_1), keys(SECRET_2)],
        "records": [
            record(SECRET_1, "alice", of_alice),
            record(SECRET_1, "bob", of_bob),
            record(SECRET_2, "alice", of_alice),
        ],
        "host_data_with_no_password": HOST_DATA_WITH_NO_PASSWORD.hex(),
        "host_data_before_a_record": HOST_DATA_BEFORE_A_RECORD.hex(),
    },
    sys.stdout,
    indent=1,
    ensure_ascii=True,
)
sys.stdout.write("\n")
