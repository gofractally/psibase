#!/usr/bin/env python3
"""A change of an account's owner and the owner's freeze, as the `accounts` service keeps them
(gofractally/psibase#3643), and the maker of the vector file beside it:

    owner-change.json   cases, each one account on a chain of its own: the transactions sent
                        and the holds put on and released, each in a block of a stated time,
                        and after each whether it was taken or which refusal it met, the
                        account's row of owners as bytes, the byte `state` of its row,
                        whether it runs code, and of each sub-account the case names whether
                        it was made and whether it runs code

    owner_change_vectors.py OUTPUT_DIRECTORY
    owner_change_vectors.py --check [DIRECTORY]

It works every answer out from the rule as it is written below, not from a service (it imports
no code of the tree): the file is a further reading of the rule, and a test of a form of the
service makes the steps of a case on a chain and compares what the chain then holds. ONE FORM
OF THE SERVICE IS BUILT, the Rust one, and the file is the least the C++ form is held to when
it catches up.
`--check` writes nothing: it compares what it would write with the file in DIRECTORY (the
directory of this program where none is given), byte for byte, and exits 1 where they differ.

Python 3, standard library only.
"""
import copy
import json
import os
import sys

FILE = "owner-change.json"

# ---------------------------------------------------------------------------------------------
# The account, the keys and the times
# ---------------------------------------------------------------------------------------------

# An account's number is 64 bits. The numbers of the names below are stated, not worked out
# here (the coder of names is not this file's subject): a test that reads the file holds each
# to the name.
ACCOUNT = "alice"
NUMBERS = {"accounts": 0x0B1F639E7D000000, "alice": 0x09178F0000000000}


def sub_name(number):
    """A sub-account's name: the account's, a `+`, and the sub-account's own number, 1 to
    255."""
    assert 1 <= number <= 255
    return "%s+%d" % (ACCOUNT, number)


def sub_number(number):
    """A sub-account's 64 bits: the account's, with the sub-account's own number in the least
    significant byte, which is 0 in the account's."""
    assert 1 <= number <= 255 and NUMBERS[ACCOUNT] & 0xFF == 0
    return NUMBERS[ACCOUNT] + number


# A block's time is whole seconds since 1970 in 32 unsigned bits, and a request's number is
# counted in 32 bits too.
LAST = (1 << 32) - 1
DAY = 24 * 60 * 60
# From a request of the owner to its due time.
CHANGE_DELAY = 7 * DAY
# The time of the block of a case's first step. Every step of a case is in a block of its own,
# later than the one before.
T = 1000

# `state`, a byte of an account's row. Bit 0 says the account is held (the administration's
# hold), bit 2 that its owner froze it. (Bit 1 is of a sub-account's row, and no case sets
# it. Bit 2 is of an account's own row alone: a sub-account's row never has it.)
HELD = 1
OWNER_FROZEN = 4

# The curve of a K1 key (secp256k1): y^2 = x^3 + 7 over the field of P, and its base point.
P = 2**256 - 2**32 - 977
BASE = (0x79BE667EF9DCBBAC55A06295CE870B07029BFCDB2DCE28D959F2815B16F81798,
        0x483ADA7726A3C4655DA4FBFC0E1108A8FD17B448A68554199C47D08FFB10D4B8)
# What says, in a key's bytes, that it is a key of that curve.
K1_ALGORITHM = bytes.fromhex("301006072a8648ce3d020106052b8104000a")


def added(a, b):
    """The sum of two points of the curve; None is the point at infinity."""
    if a is None:
        return b
    if b is None:
        return a
    (x1, y1), (x2, y2) = a, b
    if x1 == x2 and (y1 + y2) % P == 0:
        return None
    if a == b:
        slope = 3 * x1 * x1 * pow(2 * y1, -1, P) % P
    else:
        slope = (y2 - y1) * pow(x2 - x1, -1, P) % P
    x3 = (slope * slope - x1 - x2) % P
    return (x3, (slope * (x1 - x3) - y1) % P)


def public_point(secret):
    point, doubled = None, BASE
    while secret:
        if secret & 1:
            point = added(point, doubled)
        doubled = added(doubled, doubled)
        secret >>= 1
    return point


def key_bytes(seed):
    """The bytes of the public key whose secret number is the byte `seed` 32 times, the most
    significant first: a DER SubjectPublicKeyInfo with the point compressed (02 or 03 by
    whether its y is even or odd, then its x)."""
    x, y = public_point(int.from_bytes(bytes([seed]) * 32, "big"))
    assert (y * y - x * x * x - 7) % P == 0
    point = bytes([2 + (y & 1)]) + x.to_bytes(32, "big")
    return (bytes([0x30, len(K1_ALGORITHM) + 3 + len(point)]) + K1_ALGORITHM
            + bytes([0x03, len(point) + 1, 0x00]) + point)


# The keys of the cases, by the name a case calls each: its seed. `manager` is the one key the
# account's auth service takes the word of; `owner` is the owner a case starts with.
SEEDS = {"manager": 120, "owner": 121, "next": 122, "other": 123}
KEYS = {name: key_bytes(seed) for name, seed in SEEDS.items()}

# A claim names the code that checks its key by the hash of that code as the chain stores it,
# all 32 bytes, and the hash is another on every chain whose checker was built from other
# sources. Where a row of this file holds the hash of the code the chain's `verify-k1` runs,
# these 32 bytes stand for it, and a test puts its chain's hash in their place.
CHECKER = bytes([0xC1]) * 32
# 32 bytes that are the hash of no code a chain holds.
NO_CHECKER = bytes([0x11]) * 32
CHECKERS = {"verify-k1": CHECKER, "none": NO_CHECKER}

# ---------------------------------------------------------------------------------------------
# The row, as bytes
# ---------------------------------------------------------------------------------------------

# The format is PSSZ. A record that may gain members begins with the size of its fixed part
# (4 bytes here: each record below holds bytes of no stated bound). The fixed part holds each
# member of a fixed size as it is, and for each other member the place of its bytes, counted
# from the start of the fixed part, in 4 bytes. Numbers are written least significant byte
# first. A last member that is absent is not written: it has no place in the fixed part.


def u32(n):
    return n.to_bytes(4, "little")


def u64(n):
    return n.to_bytes(8, "little")


def claim(key, checker=CHECKER):
    """A claim: 36 (the size of the fixed part: the 32 bytes and one place), the hash of the
    code that checks the key, 36 (where the key's bytes begin), and the key's bytes."""
    return u32(36) + checker + u32(36) + KEYS[key]


def owner(key):
    """An owner: one byte that says which kind (0: a key, the one kind there is) and the
    claim."""
    return b"\x00" + claim(key)


def request_bytes(request):
    """A request: `account` (8), `id` (4), `kind` (one byte, 0: a change of owner), the place
    of `newOwner`, `due` (4), `accepted` (one byte, 0 or 1), and, only while the request
    carries the mark of a hold, the place of `heldAt`; then `newOwner` and, with the mark,
    `heldAt` (4). So the fixed part is 22 bytes without the mark and 26 with it."""
    new_owner = owner(request["newOwner"])
    marked = request["heldAt"] is not None
    fixed = 26 if marked else 22
    out = (u32(fixed) + u64(NUMBERS[ACCOUNT]) + u32(request["id"]) + b"\x00" + u32(fixed)
           + u32(request["due"]) + bytes([1 if request["accepted"] else 0]))
    if marked:
        out += u32(fixed + len(new_owner))
    out += new_owner
    if marked:
        out += u32(request["heldAt"])
    assert len(out) == 4 + fixed + len(new_owner) + (4 if marked else 0)
    return out


def row_bytes(row):
    """The account's row of owners (table 2 of the service, by the account): `account` (8),
    `ownerSequence` (8), the place of `owner`, `requests` (4: how many requests the account
    ever made, which is the number of the last), the place of `pending`; then `owner`, and
    `pending`: for each request the place of its bytes, counted from the start of the list, in
    4 bytes, and then the requests. No pending request: no bytes."""
    own = owner(row["owner"])
    requests = [request_bytes(request) for request in row["pending"]]
    pending, at = b"", 4 * len(requests)
    for packed in requests:
        pending += u32(at)
        at += len(packed)
    pending += b"".join(requests)
    return (u32(28) + u64(NUMBERS[ACCOUNT]) + u64(row["ownerSequence"]) + u32(28)
            + u32(row["requests"]) + u32(28 + len(own)) + own + pending)


def row_key():
    """The key of the row: the service's number, table 2, index 0 and the account's number,
    each with its most significant byte first."""
    return (NUMBERS["accounts"].to_bytes(8, "big") + (2).to_bytes(2, "big") + bytes([0])
            + NUMBERS[ACCOUNT].to_bytes(8, "big"))


# ---------------------------------------------------------------------------------------------
# The rule
# ---------------------------------------------------------------------------------------------

# A refusal, by the name a case calls it, and words of the Rust service's refusal by which a
# test knows it. A form in another language need only refuse where a case says so: which
# actions are refused is a matter between nodes, and the words are not. The words of a
# refusal of the account hold its name, and so are not found in the refusal of the same kind
# of one of its sub-accounts.
TEXTS = {
    "notTheEntry": "it is sent through transact::asOwner",
    "held": "is held: nothing can be done as it until the hold is released",
    "frozen": "%s is frozen by its owner: nothing can be done as it" % ACCOUNT,
    "noOwner": "has no owner: nothing is done as its owner",
    "notTheOwner": "the transaction does not carry the claim of the owner's key of",
    "pending": "has a change of owner pending",
    "notAChecker": "the owner's key must name the code a verifier allowed for its type holds now",
    "countedOut": "has had every request a request's number can count",
    "pastTheLastTime": "a request's due time is past the last time a block can have",
    "notCalled": "acceptOwner is an action of a transaction itself: no service accepts for a key",
    "noRequest": "has no request",
    "notSigned": "the key that request names is not among the claims of the transaction",
    "notDue": "is not due yet",
    "notAccepted": "has not accepted it",
    "runsCode": "%s runs code: remove it first" % ACCOUNT,
    "notTheAccount": "sender must match service account",
    "notItsPrimary": "the code of a sub-account is set by its primary account",
    "consentByAPrimary": "only a primary account may authorise code",
    "frozenNoCode": "%s is frozen by its owner: the code it runs is not changed" % ACCOUNT,
    "subFrozen": "of %s, which is frozen by its owner: nothing can be done as it" % ACCOUNT,
    "subFrozenNoCode": ("of %s, which is frozen by its owner: the code it runs is not changed"
                        % ACCOUNT),
    "subRunsCode": "a sub-account of %s, runs code: remove it first" % ACCOUNT,
    "notAPrimary": "removeAllCode is sent by a primary account",
}

# THE ORDER OF THE REFUSALS: where more than one applies, the first of the list is the one
# that is met. `ownerAuth` is what `transact` asks before it runs an owner's entry, and
# `checkAuthSys` what it asks of the accounts service, which decides for an account that is
# held or frozen, before an action sent as the account. Each list is in the order in which
# the functions below refuse. The two lists `..OfASubAccount` are of a sub-account of the
# account: what the accounts service answers `transact` before an action sent as it, and what
# `setcode` and the accounts service answer a change of its code. `authCode` is what `setcode`
# answers a consent its sender may not give, and `removeAllCode` what it answers the sender
# of that action.
ORDER = {
    "ownerAuth": ["held", "frozen", "noOwner", "notTheOwner"],
    "checkAuthSys": ["held", "frozen"],
    "checkAuthSysOfASubAccount": ["subFrozen"],
    "changeOwner": ["notTheEntry", "held", "frozen", "noOwner", "pending", "notAChecker",
                    "countedOut", "pastTheLastTime"],
    "cancelRequest": ["notTheEntry", "noRequest"],
    "acceptOwner": ["notCalled", "noRequest", "notSigned"],
    "settle": ["noRequest", "held", "notDue", "notAccepted"],
    "ownerFreeze": ["notTheEntry", "runsCode", "subRunsCode", "noOwner"],
    "setCode": ["notTheAccount", "frozenNoCode"],
    "setCodeOfASubAccount": ["notItsPrimary", "subFrozenNoCode"],
    "authCode": ["consentByAPrimary"],
    "removeAllCode": ["notAPrimary"],
}
# What no case meets: a refusal that no transaction after a chain's boot reaches (the question
# `transact` asks first refuses before it), or that takes a state no case builds.
NOT_MET = ["countedOut", "pastTheLastTime", "notCalled"]


class Refused(Exception):
    """A refusal, by its name."""


class Chain:
    """One account on a chain of its own: the byte `state` of its row, whether it runs code,
    and its row of owners (None: the account has no owner). And the sub-accounts a case
    names, each by its number: whether it was made (it has a row of the accounts service) and
    whether it runs code, which a sub-account that was never made can."""

    def __init__(self, first_owner, subs=()):
        self.state = 0
        self.runs_code = False
        # Whose code has a consent, given in the transaction that is running, that no account
        # has used yet: 0 for the account's own, a sub-account's number for that one's.
        self.consented = set()
        # The sub-accounts the account approved in the transaction that is running: any
        # sender makes one of them until the transaction ends.
        self.approved = set()
        self.subs = {number: {"made": False, "runsCode": False} for number in subs}
        self.row = None
        if first_owner is not None:
            self.row = {"ownerSequence": 1, "owner": first_owner, "requests": 0, "pending": []}

    # -- what is asked before an action runs --------------------------------------------------

    def owner_auth(self, signed):
        """Before an owner's entry (`transact::asOwner` sent as the account): the account is
        not held, not frozen, has an owner, and the transaction carries the claim of the
        owner's key. The account's auth service is not asked."""
        if self.state & HELD:
            raise Refused("held")
        if self.state & OWNER_FROZEN:
            raise Refused("frozen")
        if self.row is None:
            raise Refused("noOwner")
        if self.row["owner"] not in signed:
            raise Refused("notTheOwner")

    def sender_auth(self, signed):
        """Before an action sent as the account: who decides for an account that is held or
        frozen is the accounts service, which refuses; for any other it is the account's auth
        service, which takes the word of the key `manager`."""
        if self.state & HELD:
            raise Refused("held")
        if self.state & OWNER_FROZEN:
            raise Refused("frozen")
        assert "manager" in signed, "a case sends as the account with the manager's key"

    def sub_auth(self, number):
        """Before an action sent as a sub-account: who decides for it while its primary
        account is frozen by its owner is the accounts service, which refuses; otherwise it is
        the sub-account's own auth service, which here asks for nothing."""
        assert self.subs[number]["made"], "a case sends as a sub-account that was made"
        if self.state & OWNER_FROZEN:
            raise Refused("subFrozen")

    # -- the actions --------------------------------------------------------------------------

    def request(self, number):
        for request in self.row["pending"] if self.row else []:
            if request["id"] == number:
                return request
        raise Refused("noRequest")

    def change_owner(self, entry, to, checker, signed, at):
        """The owner asks for another owner. One request is pending at most. The key that is
        asked for has accepted where it signed this transaction too. The request is due
        CHANGE_DELAY after this block's time."""
        if not entry:
            raise Refused("notTheEntry")
        if self.state & HELD:
            raise Refused("held")
        if self.state & OWNER_FROZEN:
            raise Refused("frozen")
        if self.row is None:
            raise Refused("noOwner")
        if self.row["pending"]:
            raise Refused("pending")
        if checker != "verify-k1":
            raise Refused("notAChecker")
        if self.row["requests"] == LAST:
            raise Refused("countedOut")
        if at + CHANGE_DELAY > LAST:
            raise Refused("pastTheLastTime")
        self.row["requests"] += 1
        self.row["pending"].append({"id": self.row["requests"], "newOwner": to,
                                    "due": at + CHANGE_DELAY, "accepted": to in signed,
                                    "heldAt": None})

    def cancel_request(self, entry, number):
        if not entry:
            raise Refused("notTheEntry")
        self.row["pending"].remove(self.request(number))

    def accept_owner(self, number, signed):
        """The key a request names says yes, in a transaction it signs, whoever sends it. The
        due time is what it was."""
        request = self.request(number)
        if request["newOwner"] not in signed:
            raise Refused("notSigned")
        request["accepted"] = True

    def settle(self, number, at):
        """Anybody puts a request in force, from its due time on: in the second of `due`
        itself, and not in the second before."""
        request = self.request(number)
        if self.state & HELD:
            raise Refused("held")
        if at < request["due"]:
            raise Refused("notDue")
        if not request["accepted"]:
            raise Refused("notAccepted")
        self.row["pending"].remove(request)
        self.row["owner"] = request["newOwner"]
        self.row["ownerSequence"] += 1

    def owner_freeze(self, entry):
        """The owner freezes the account: bit 2 of `state`, and each request is ended. Refused
        while the account runs code, and while one of its sub-accounts does, made or not. No
        action clears the bit."""
        if not entry:
            raise Refused("notTheEntry")
        if self.runs_code:
            raise Refused("runsCode")
        if any(sub["runsCode"] for sub in self.subs.values()):
            raise Refused("subRunsCode")
        if self.row is None:
            raise Refused("noOwner")
        self.state |= OWNER_FROZEN
        self.row["pending"] = []

    def set_code(self, by_the_account, code, sub=0):
        """`setcode::setCode` for the account, or for its sub-account of the number `sub`:
        with code, or with none, which removes what it runs. WHO SETS AN ACCOUNT'S CODE IS
        ITS PRIMARY ACCOUNT: the account sends, for itself or for its sub-account. Any other
        sender, the sub-account itself too, sets code only with a consent to that code, given
        earlier in the same transaction by the account, and uses the consent up; there is no
        consent to a removal. `setcode` writes the change and then tells the accounts service
        (`codeChanged`), which refuses an account its owner froze and each sub-account of
        one, whether or not the sub-account was ever made: the change is undone with the
        whole transaction."""
        if not by_the_account:
            if not code or sub not in self.consented:
                raise Refused("notItsPrimary" if sub else "notTheAccount")
            self.consented.discard(sub)
        runs = self.subs[sub]["runsCode"] if sub else self.runs_code
        assert runs != code, "a case changes what the account runs"
        if self.state & OWNER_FROZEN:
            raise Refused("subFrozenNoCode" if sub else "frozenNoCode")
        if sub:
            self.subs[sub]["runsCode"] = code
        else:
            self.runs_code = code

    def remove_all_code(self, by):
        """`setcode::removeAllCode`, which an account sends for itself and which names no
        account: what the sender runs is removed, and what each of its sub-accounts runs,
        made or not, in one pass. Where none of them runs code nothing changes and nothing
        is refused. A sub-account is refused: it has no sub-accounts. Another account's send
        is about that account, and leaves this one as it is."""
        if by == "sub":
            raise Refused("notAPrimary")
        if by == "anybody":
            return
        assert not self.state & OWNER_FROZEN, "nothing is sent as a frozen account"
        self.runs_code = False
        for sub in self.subs.values():
            sub["runsCode"] = False

    def act(self, action, signed, at):
        by, name, sub = action["by"], action["action"], action.get("sub", 0)
        if by == "entry":
            self.owner_auth(signed)
        elif by == "account":
            self.sender_auth(signed)
        elif by == "sub":
            self.sub_auth(sub)
        else:
            assert by == "anybody" and name in ("acceptOwner", "settle", "giveCode", "makeSub",
                                                "removeCode", "removeAllCode")
        entry = by == "entry"
        if name == "changeOwner":
            self.change_owner(entry, action["to"], action.get("checker", "verify-k1"), signed, at)
        elif name == "cancelRequest":
            self.cancel_request(entry, action["id"])
        elif name == "ownerFreeze":
            self.owner_freeze(entry)
        elif name == "acceptOwner":
            self.accept_owner(action["id"], signed)
        elif name == "settle":
            self.settle(action["id"], at)
        elif name in ("giveCode", "removeCode"):
            # (sent as the account, for itself or for its sub-account, it is the primary
            # account's send; a sub-account's own send is another sender's)
            self.set_code(by in ("entry", "account"), name == "giveCode", sub)
        elif name == "removeAllCode":
            self.remove_all_code(by)
        elif name == "consentCode":
            # (`setcode::authCode`, sent as the account, for its own code or a sub-account's:
            # the consent to the code of "giveCode", kept until the transaction ends or
            # another sender sets that code. A sub-account consents to no code.)
            assert by != "anybody"
            if by == "sub":
                raise Refused("consentByAPrimary")
            self.consented.add(sub)
        elif name == "approveSub":
            # (`accounts::preapproveAcc`, sent as the account for its sub-account's name:
            # kept until the transaction ends)
            assert by in ("entry", "account")
            self.approved.add(sub)
        elif name == "makeSub":
            # (`accounts::newAccount` for the sub-account: the account's own send, or
            # anybody's for a name the account approved earlier in the transaction)
            assert by != "sub" and (by != "anybody" or sub in self.approved)
            assert not self.subs[sub]["made"], "a case makes a sub-account once"
            self.subs[sub]["made"] = True
        else:
            # (an action of a service that is neither `accounts` nor `setcode`, which leaves
            # the account as it is)
            assert name == "other"

    # -- a step -------------------------------------------------------------------------------

    def transaction(self, at, signed, actions):
        """A transaction in a block of time `at`: its actions in their order, each judged when
        its turn comes. The name of the first refusal, which refuses the whole transaction
        and leaves everything as it was; None where it is taken."""
        kept = copy.deepcopy((self.state, self.runs_code, self.row, self.subs))
        self.consented, self.approved = set(), set()
        try:
            for action in actions:
                self.act(action, signed, at)
        except Refused as refusal:
            self.state, self.runs_code, self.row, self.subs = kept
            return refusal.args[0]
        finally:
            self.consented, self.approved = set(), set()
        return None

    def hold(self, at):
        """The administration holds the account. A hold marks each request that has no mark
        with its time; an account that is held already is left as it is."""
        if self.state & HELD:
            return
        self.state |= HELD
        for request in self.row["pending"] if self.row else []:
            if request["heldAt"] is None:
                request["heldAt"] = at

    def release(self, at):
        """The administration releases the hold, and no other bit. A release moves the due
        time of each request that has a mark by the time since the mark, and takes the mark."""
        if not self.state & HELD:
            return
        self.state &= ~HELD
        for request in self.row["pending"] if self.row else []:
            if request["heldAt"] is not None:
                request["due"] += at - request["heldAt"]
                assert request["due"] <= LAST
                request["heldAt"] = None


# ---------------------------------------------------------------------------------------------
# The cases
# ---------------------------------------------------------------------------------------------

WEEK = CHANGE_DELAY


def entry(action, **more):
    return dict(by="entry", action=action, **more)


def account(action, **more):
    return dict(by="account", action=action, **more)


def anybody(action, **more):
    return dict(by="anybody", action=action, **more)


def as_sub(number, action):
    return dict(by="sub", action=action, sub=number)


def tx(at, signed, *actions):
    return ("transaction", at, signed, list(actions))


def hold(at):
    return ("hold", at)


def release(at):
    return ("release", at)


OWNER, NEXT, OTHER, MANAGER = ["owner"], ["next"], ["other"], ["manager"]

# (case, what it shows, the owner the account starts with, the steps)
CASES = [
    ("C01", "a request is put in force from its due time on, by anybody: not in the second "
            "before, and in the second itself; the key that was the owner is the owner no "
            "more",
     "owner", [
         tx(T, OWNER + NEXT, entry("changeOwner", to="next")),
         tx(T + WEEK - 1, [], anybody("settle", id=1)),
         tx(T + WEEK, [], anybody("settle", id=1)),
         tx(T + WEEK + 1, OWNER, entry("other")),
         tx(T + WEEK + 2, NEXT, entry("other")),
     ]),
    ("C02", "a key that did not sign is made nobody's owner: the key a request names accepts "
            "in a transaction it signs, and the week runs from the request, whenever the "
            "yes comes",
     "owner", [
         tx(T, OWNER, entry("changeOwner", to="next")),
         tx(T + 1, OTHER, anybody("acceptOwner", id=1)),
         tx(T + WEEK, [], anybody("settle", id=1)),
         tx(T + WEEK + 1, NEXT, anybody("acceptOwner", id=1)),
         tx(T + WEEK + 2, [], anybody("settle", id=1)),
     ]),
    ("C03", "only the owner's entry asks, cancels and freezes: the account's own send does "
            "not, whatever key signs it, and the entry does not run for the manager's key",
     "owner", [
         tx(T, MANAGER, account("changeOwner", to="next")),
         tx(T + 1, MANAGER + NEXT, entry("changeOwner", to="next")),
         tx(T + 2, OWNER, entry("changeOwner", to="next")),
         tx(T + 3, MANAGER, account("cancelRequest", id=1)),
         tx(T + 4, MANAGER + OWNER, account("ownerFreeze")),
     ]),
    ("C04", "a request that was cancelled is never put in force, and its number is not given "
            "again",
     "owner", [
         tx(T, OWNER + NEXT, entry("changeOwner", to="next")),
         tx(T + 1, OWNER, entry("cancelRequest", id=2)),
         tx(T + 2, OWNER, entry("cancelRequest", id=1)),
         tx(T + WEEK, [], anybody("settle", id=1)),
         tx(T + WEEK + 1, NEXT, anybody("acceptOwner", id=1)),
         tx(T + WEEK + 2, OWNER + OTHER, entry("changeOwner", to="other")),
     ]),
    ("C05", "one request is pending at a time; the owner cancels it and asks again in one "
            "transaction, and the week starts again",
     "owner", [
         tx(T, OWNER, entry("changeOwner", to="next")),
         tx(T + 1, OWNER + OTHER, entry("changeOwner", to="other")),
         tx(T + 2, OWNER + OTHER, entry("cancelRequest", id=1),
            entry("changeOwner", to="other")),
     ]),
    ("C06", "a hold stops the clock of a request: nothing is sent as the account and no "
            "request is put in force while it stands, and at the release the due time has "
            "moved by the time the hold lasted",
     "owner", [
         tx(T, OWNER + NEXT, entry("changeOwner", to="next")),
         hold(T + 6 * DAY),
         tx(T + 6 * DAY + 1, OWNER, entry("other")),
         tx(T + 6 * DAY + 2, MANAGER, account("other")),
         tx(T + 6 * DAY + 3, OWNER, entry("cancelRequest", id=1)),
         tx(T + 8 * DAY, [], anybody("settle", id=1)),
         release(T + 9 * DAY),
         tx(T + 10 * DAY - 1, [], anybody("settle", id=1)),
         tx(T + 10 * DAY, [], anybody("settle", id=1)),
     ]),
    ("C07", "each hold stops the clock once: a hold of an account that is held and a release "
            "of one that is not change nothing, the key accepts while the hold stands, and "
            "a second hold adds its own time",
     "owner", [
         tx(T, OWNER, entry("changeOwner", to="next")),
         hold(T + 1000),
         hold(T + 2000),
         tx(T + 2500, NEXT, anybody("acceptOwner", id=1)),
         release(T + 4000),
         release(T + 5000),
         hold(T + 6000),
         release(T + 7000),
         tx(T + WEEK + 4000 - 1, [], anybody("settle", id=1)),
         tx(T + WEEK + 4000, [], anybody("settle", id=1)),
     ]),
    ("C08", "a request whose due time had passed when the hold came is put in force after "
            "the release",
     "owner", [
         tx(T, OWNER + NEXT, entry("changeOwner", to="next")),
         hold(T + 8 * DAY),
         tx(T + 8 * DAY + 1, [], anybody("settle", id=1)),
         release(T + 9 * DAY),
         tx(T + 9 * DAY + 1, [], anybody("settle", id=1)),
     ]),
    ("C09", "an account that has no owner: its entry runs for no key, and there is no "
            "request of it to accept or to put in force",
     None, [
         tx(T, MANAGER + NEXT, entry("changeOwner", to="next")),
         tx(T + 1, MANAGER, entry("cancelRequest", id=1)),
         tx(T + 2, MANAGER, entry("ownerFreeze")),
         tx(T + 3, NEXT, anybody("acceptOwner", id=1)),
         tx(T + 4, [], anybody("settle", id=1)),
     ]),
    ("C10", "a key that names no code a verifier of its type holds is asked for by no "
            "request",
     "owner", [
         tx(T, OWNER + NEXT, entry("changeOwner", to="next", checker="none")),
     ]),
    ("C11", "the owner's freeze: the request that stood is ended, nothing is sent as the "
            "account by its manager's key or by its owner's, and no action of the owner "
            "undoes it",
     "owner", [
         tx(T, OWNER + NEXT, entry("changeOwner", to="next")),
         tx(T + 1000, OWNER, entry("ownerFreeze")),
         tx(T + 1001, MANAGER, account("other")),
         tx(T + 1002, OWNER, entry("other")),
         tx(T + 1003, OWNER + OTHER, entry("changeOwner", to="other")),
         tx(T + 1004, OWNER, entry("ownerFreeze")),
         tx(T + 1005, NEXT, anybody("acceptOwner", id=1)),
         tx(T + WEEK, [], anybody("settle", id=1)),
     ]),
    ("C12", "a hold of a frozen account, and its release: the hold is what is said while "
            "both stand, the release clears the hold alone, and the request the freeze "
            "ended is not there to go on",
     "owner", [
         tx(T, OWNER + NEXT, entry("changeOwner", to="next")),
         tx(T + 500, OWNER, entry("ownerFreeze")),
         hold(T + 1000),
         tx(T + 1001, MANAGER, account("other")),
         tx(T + 1002, OWNER, entry("other")),
         release(T + 2000),
         tx(T + 2001, MANAGER, account("other")),
         tx(T + 2002, OWNER, entry("other")),
         tx(T + WEEK + 1000, [], anybody("settle", id=1)),
     ]),
    ("C13", "an account that runs code is not frozen: the owner removes the code through "
            "the entry ahead of the freeze, in one transaction, and after it nobody gives "
            "the account code",
     "owner", [
         tx(T, MANAGER, account("giveCode")),
         tx(T + 1, OWNER, entry("ownerFreeze")),
         tx(T + 2, OWNER, entry("removeCode"), entry("ownerFreeze")),
         tx(T + 3, MANAGER, account("giveCode")),
         tx(T + 4, OWNER, entry("giveCode")),
     ]),
    ("C14", "an owner's entry is judged when its turn comes: the new key's entry ahead of "
            "the settle refuses the whole transaction, and after the settle it runs",
     "owner", [
         tx(T, OWNER + NEXT, entry("changeOwner", to="next")),
         tx(T + WEEK, NEXT, entry("other"), anybody("settle", id=1)),
         tx(T + WEEK + 1, NEXT, anybody("settle", id=1), entry("other")),
     ]),
    ("C15", "a consent to code given ahead of the freeze gives no code after it: another "
            "account sets code for the account only with its consent of the same "
            "transaction, and with the freeze between the consent and the code the whole "
            "transaction is refused, the freeze with it",
     "owner", [
         tx(T, [], anybody("giveCode")),
         tx(T + 1, OWNER, entry("consentCode"), anybody("giveCode")),
         tx(T + 2, OWNER, entry("removeCode")),
         tx(T + 3, OWNER, entry("consentCode"), entry("ownerFreeze"), anybody("giveCode")),
         tx(T + 4, OWNER, entry("consentCode")),
         tx(T + 5, [], anybody("giveCode")),
         tx(T + 6, OWNER, entry("ownerFreeze")),
         tx(T + 7, [], anybody("giveCode")),
     ]),
    ("C16", "the owner's freeze reaches the account's sub-accounts: one made before the "
            "freeze, and one made ahead of it in the freeze's own transaction, send nothing "
            "after it, in that transaction either, and a frozen account makes no other",
     "owner", [
         tx(T, MANAGER, account("makeSub", sub=1)),
         tx(T + 1, [], as_sub(1, "other")),
         tx(T + 2, OWNER, as_sub(1, "other"), entry("ownerFreeze"), as_sub(1, "other")),
         tx(T + 3, OWNER, entry("makeSub", sub=2), as_sub(2, "other"), entry("ownerFreeze"),
            as_sub(2, "other")),
         tx(T + 4, OWNER, entry("makeSub", sub=2), as_sub(2, "other"), entry("ownerFreeze")),
         tx(T + 5, [], as_sub(1, "other")),
         tx(T + 6, [], as_sub(2, "other")),
         tx(T + 7, MANAGER, account("makeSub", sub=3)),
         tx(T + 8, OWNER, entry("makeSub", sub=3)),
     ]),
    ("C17", "a sub-account made after the freeze, on an approval the account gave "
            "ahead of it in the same transaction, is frozen from the start: it sends "
            "nothing and is given no code",
     "owner", [
         tx(T, MANAGER, account("approveSub", sub=3), anybody("makeSub", sub=3),
            as_sub(3, "other")),
         tx(T + 1, MANAGER + OWNER, account("approveSub", sub=2), entry("ownerFreeze"),
            anybody("makeSub", sub=2), as_sub(2, "other")),
         tx(T + 2, MANAGER + OWNER, account("approveSub", sub=2),
            account("consentCode", sub=2), entry("ownerFreeze"), anybody("makeSub", sub=2),
            anybody("giveCode", sub=2)),
         tx(T + 3, MANAGER + OWNER, account("approveSub", sub=2), entry("ownerFreeze"),
            anybody("makeSub", sub=2)),
         tx(T + 4, [], as_sub(2, "other")),
         tx(T + 5, [], as_sub(3, "other")),
     ]),
    ("C18", "a consent to code given ahead of the freeze gives a sub-account no code after "
            "it, one that was made and one that was never made; a sub-account's own consent "
            "is refused whatever follows it; and after the freeze's transaction nobody gives "
            "one code",
     "owner", [
         tx(T, MANAGER, account("makeSub", sub=1)),
         tx(T + 1, OWNER, entry("consentCode", sub=1), entry("ownerFreeze"),
            anybody("giveCode", sub=1)),
         tx(T + 2, OWNER, entry("consentCode", sub=7), entry("ownerFreeze"),
            anybody("giveCode", sub=7)),
         tx(T + 3, OWNER, as_sub(1, "consentCode"), entry("ownerFreeze"),
            anybody("giveCode", sub=1)),
         tx(T + 4, OWNER, entry("ownerFreeze")),
         tx(T + 5, [], anybody("giveCode", sub=1)),
         tx(T + 6, [], anybody("giveCode", sub=7)),
         tx(T + 7, [], as_sub(1, "giveCode")),
     ]),
    ("C19", "an account is not frozen while one of its sub-accounts runs code, one that was "
            "never made too; the code of a sub-account is the account's to set and to "
            "remove, by its own send, made or not: the sub-account's own send and another "
            "account's remove none; and with each removed ahead of the freeze in one "
            "transaction the freeze is taken",
     "owner", [
         tx(T, MANAGER, account("makeSub", sub=1)),
         tx(T + 1, MANAGER, account("giveCode", sub=1), account("consentCode", sub=7),
            anybody("giveCode", sub=7)),
         tx(T + 2, OWNER, entry("ownerFreeze")),
         tx(T + 3, OWNER, entry("removeCode", sub=1), entry("ownerFreeze")),
         tx(T + 4, [], as_sub(1, "removeCode")),
         tx(T + 5, [], anybody("removeCode", sub=7)),
         tx(T + 6, OWNER, entry("removeCode", sub=1), entry("removeCode", sub=7),
            entry("ownerFreeze")),
         tx(T + 7, [], as_sub(1, "other")),
     ]),
    ("C20", "the administration's hold of an account does not reach its sub-account, which "
            "sends; the sub-account's code is the account's to set, so its own send gives "
            "it none, nothing is sent as the held account, and after the release the "
            "account's send gives it code",
     "owner", [
         tx(T, MANAGER, account("makeSub", sub=1)),
         hold(T + 1),
         tx(T + 2, MANAGER, account("other")),
         tx(T + 3, [], as_sub(1, "other")),
         tx(T + 4, [], as_sub(1, "giveCode")),
         tx(T + 5, MANAGER, account("giveCode", sub=1)),
         release(T + 6),
         tx(T + 7, MANAGER, account("giveCode", sub=1)),
     ]),
    ("C21", "the owner's two actions: removeAllCode ahead of the freeze, through the entry in "
            "one transaction, removes what the account runs and what each sub-account runs, "
            "made or not, one given code after the owner looked too, and the freeze is "
            "taken; where nothing runs code it is taken and changes nothing, another "
            "account's removes nothing of this one, a sub-account's is refused, and after "
            "the freeze it is not sent",
     "owner", [
         tx(T, MANAGER, account("makeSub", sub=1)),
         tx(T + 1, MANAGER, account("removeAllCode")),
         tx(T + 2, MANAGER, account("giveCode"), account("consentCode", sub=1),
            anybody("giveCode", sub=1), account("consentCode", sub=7),
            anybody("giveCode", sub=7)),
         tx(T + 3, [], anybody("removeAllCode")),
         tx(T + 4, [], as_sub(1, "removeAllCode")),
         tx(T + 5, OWNER, entry("ownerFreeze")),
         tx(T + 6, MANAGER, account("consentCode", sub=255), anybody("giveCode", sub=255)),
         tx(T + 7, OWNER, entry("removeAllCode"), entry("ownerFreeze")),
         tx(T + 8, OWNER, entry("removeAllCode")),
         tx(T + 9, MANAGER, account("removeAllCode")),
         tx(T + 10, [], as_sub(1, "removeAllCode")),
     ]),
]


def subs_named(steps):
    """The numbers of the sub-accounts the steps of a case name, in their order."""
    return sorted({action["sub"] for step in steps if step[0] == "transaction"
                   for action in step[3] if "sub" in action})


def shown(chain):
    """What a chain holds after a step, as the file says it."""
    row = chain.row
    held = {"state": chain.state, "runsCode": 1 if chain.runs_code else 0}
    if chain.subs:
        held["subAccounts"] = [{"sub": number, "made": 1 if sub["made"] else 0,
                                "runsCode": 1 if sub["runsCode"] else 0}
                               for number, sub in sorted(chain.subs.items())]
    if row is None:
        held["row"] = None
        return held
    held["owner"] = row["owner"]
    held["ownerSequence"] = row["ownerSequence"]
    held["requests"] = row["requests"]
    held["pending"] = [{"id": request["id"], "newOwner": request["newOwner"],
                        "due": request["due"], "accepted": 1 if request["accepted"] else 0,
                        "heldAt": request["heldAt"]} for request in row["pending"]]
    held["row"] = row_bytes(row).hex()
    return held


def made():
    """(the cases, the steps): every step of every case, run on the rule."""
    cases, steps, met = [], [], set()
    for name, shows, first_owner, listed in CASES:
        chain = Chain(first_owner, subs_named(listed))
        start = {"case": name, "shows": shows}
        start.update(shown(chain))
        cases.append(start)
        before = T - 1
        for number, step in enumerate(listed, 1):
            kind, at = step[0], step[1]
            assert before < at <= LAST, "each step is in a later block than the one before"
            before = at
            entry_ = {"case": name, "step": number, "at": at}
            if kind == "transaction":
                signed, actions = step[2], step[3]
                entry_["signed"] = signed
                entry_["actions"] = actions
                refusal = chain.transaction(at, signed, actions)
                if refusal is None:
                    entry_["taken"] = 1
                else:
                    assert refusal not in NOT_MET
                    met.add(refusal)
                    entry_["refused"] = refusal
            else:
                entry_["administration"] = kind
                (chain.hold if kind == "hold" else chain.release)(at)
            entry_.update(shown(chain))
            steps.append(entry_)
    # Every refusal of the rule is met by a case, or named as one that none meets.
    assert met == set(TEXTS) - set(NOT_MET), sorted(set(TEXTS) - set(NOT_MET) - met)
    assert all(name in TEXTS for names in ORDER.values() for name in names)
    return cases, steps


NOTES = [
    "ONE FORM OF THE ACCOUNTS SERVICE IS BUILT, the Rust one, and this file is the least the "
    "C++ form is held to when it catches up. It is worked out from the rule as its maker "
    "(owner_change_vectors.py) writes it down, not from the service.",
    "A case is one account, `alice`, on a chain of its own. Her auth service takes the word of "
    "the key `manager` and of no other. Where the case's `owner` is a key, she took it as her "
    "owner before the first step (`accounts.claimOwner`, in a transaction both keys signed); "
    "where it is null she has no owner. She runs no code, and no sub-account of hers was made "
    "or runs code: a case that names sub-accounts makes them in its steps. The case's other "
    "members are what the chain holds before the first step, as after a step.",
    "A key is named as `keys` names it: `seed` is the byte its secret number is made of, 32 "
    "times, and `key` the bytes of the public key (a DER SubjectPublicKeyInfo of a K1 key, its "
    "point compressed). A claim of a key names the code that checks it by the hash of that "
    "code, and `checker` stands, in every row of this file, for the hash of the code the "
    "chain's `verify-k1` runs: a test puts its chain's hash in the place of those 32 bytes.",
    "A step of `steps` is one block of the case, of the time `at` (seconds since 1970), later "
    "than the block of the step before: one transaction, or one move of the administration. A "
    "transaction carries the claim of each key of `signed`, and each is signed for; its "
    "`actions` run in their order. `by` says how an action is sent: \"entry\" through the "
    "owner's entry (transact's asOwner of it, sent as the account, for which transact asks "
    "accounts.ownerAuth and no auth service); \"account\" as the account itself, for which "
    "whoever decides for it is asked; \"anybody\" by another account, whose auth service asks "
    "for nothing. `action` is an action of the accounts service, or: \"other\", an action of a "
    "service that is neither accounts nor setcode and holds no privilege, which leaves the "
    "account as it is; \"giveCode\", setcode's setCode for the account with a module; "
    "\"removeCode\", setCode with no code; \"consentCode\", setcode's authCode, the account's "
    "consent to the module of \"giveCode\", which setcode keeps until the transaction ends "
    "and which another account's \"giveCode\" uses up; \"removeAllCode\", setcode's "
    "removeAllCode, which names no account and is about its sender: the account by "
    "\"entry\" and \"account\", the other account by \"anybody\". changeOwner asks for the key `to`, in a claim that "
    "names the checker of `verify-k1`, or, where `checker` is \"none\", `noChecker`, the hash "
    "of no code. An `administration` step is \"hold\" (accounts.freeze of the account, sent as "
    "the accounts service) or \"release\" (accounts.unfreeze); it is always taken.",
    "A SUB-ACCOUNT. An action that has the member `sub`, a number N from 1 to 255, is about "
    "the account's sub-account of that number, `alice+N`: `subAccounts` has the 64 bits of "
    "each one a case names, which are the account's with N in the least significant byte. "
    "\"makeSub\" is accounts.newAccount for it under auth-any, an auth service that asks "
    "for nothing: sent as the account, or by \"anybody\" after the account's "
    "\"approveSub\" earlier in the same transaction (accounts.preapproveAcc for that name, "
    "which the accounts service keeps until the transaction ends). `by` \"sub\" sends the "
    "action as the sub-account itself, with no key. \"consentCode\" with `sub` is the "
    "consent to the sub-account's code: the account's for it, and by \"sub\" the "
    "sub-account's own, which setcode refuses (\"consentByAPrimary\"). \"giveCode\" and "
    "\"removeCode\" with `sub` are setCode for the sub-account, with a module or with no "
    "code: by \"entry\" or \"account\" the account's send (its primary account's, which "
    "needs no consent), by \"sub\" the sub-account's own and by \"anybody\" another "
    "account's, each taken only on the account's consent to that module; there is no "
    "consent to a removal. \"removeAllCode\" by \"sub\" is the sub-account's own send of "
    "it.",
    "After a transaction that is `taken` and after a move of the administration the chain "
    "holds what the step says. A transaction that is `refused` is refused whole, by the "
    "refusal of that name, and the chain holds what it held: the step says it again. `texts` "
    "has, for each name, words of the Rust service's refusal by which a test knows it; a form "
    "in another language need only refuse. WHICH SENDS ARE REFUSED IS WHAT TWO FORMS MUST "
    "AGREE ON.",
    "What the chain holds: `state` is the byte of the account's row (1: held; 4: frozen by its "
    "owner; 5: both); `runsCode` is 1 where the account's code row names code; `subAccounts`, "
    "in a case that names sub-accounts, says of each by its number whether it was `made` (the "
    "accounts service has a row for it) and whether it `runsCode`; `row` is the "
    "account's row of owners as it lies in the service's database under `rowKey`, in "
    "hexadecimal, and null where the account has none. `owner`, `ownerSequence`, `requests` "
    "and `pending` say what those bytes hold: the owner's key, the count of the owners the "
    "account has had, the count of the requests it ever made, and each request that is "
    "pending (`id`, the key it asks for, `due`, `accepted` as 0 or 1, and `heldAt`, the time "
    "of the hold it carries the mark of, or null).",
    "THE DUE TIME. A request is due 604800 seconds after the time of the block that made it, "
    "and is put in force (settle, by anybody) in a block whose time is not before `due`: in "
    "the second of `due` itself, and not in the second before. The key it asks for must have "
    "accepted: it signed the transaction that made the request, or one with acceptOwner.",
    "THE HOLD. A hold marks each pending request that has no mark with the time of its block, "
    "and a release moves `due` of each request that has a mark by the time since the mark and "
    "takes the mark: the time a request had left at the hold is the time it has left at the "
    "release. A hold of an account that is held, and a release of one that is not, change "
    "nothing. A release clears bit 0 of `state` and no other bit.",
    "THE OWNER'S FREEZE sets bit 2 of `state` and ends each pending request. From then on "
    "nothing is sent as the account: the accounts service decides for it and refuses, and the "
    "owner's entry is refused too. No action clears the bit.",
    "A FROZEN ACCOUNT RUNS NO CODE: ownerFreeze is refused while the account runs code. Code "
    "is called, not sent as the account, so no freeze stops it: whoever held a key of the "
    "account before the freeze could have given it code that sends what its caller names, and "
    "would go on acting as the frozen account by calling that code. The owner removes the "
    "code through the entry ahead of the freeze, in one transaction. After the freeze a send "
    "as the account is refused, and so is every change of its code, whoever sends it: "
    "setcode tells the accounts service of each change of an account's code (codeChanged), "
    "the accounts service refuses an account whose `state` has bit 2, and the transaction is "
    "undone whole. That is what refuses code another account sets with a consent the account "
    "gave ahead of its freeze, in the transaction that freezes it.",
    "THE FREEZE REACHES THE ACCOUNT'S SUB-ACCOUNTS: every one, made before the freeze or "
    "after it, and one that was never made. The bit is in the account's own row and in no "
    "other, and a sub-account is judged by it. Nothing is sent as a sub-account of a frozen "
    "account: the accounts service decides for it and refuses (\"subFrozen\"). The code of "
    "one is not changed (\"subFrozenNoCode\"): codeChanged refuses before it looks for the "
    "sub-account's own row, because setcode sets code for a sub-account that was never made. "
    "And ownerFreeze is refused while one of the account's sub-accounts runs code "
    "(\"subRunsCode\"). The owner removes all of it with setcode's removeAllCode ahead of "
    "the freeze, two actions through the entry in one transaction: removeAllCode removes "
    "what its sender runs and what each of the sender's sub-accounts runs, made or not, in "
    "one pass, so code given to one more sub-account after the owner looked does not stop "
    "the freeze. The owner sends the two in a transaction that is not sequenced: a "
    "sequenced one is held to the account's own sequence whoever signs it, and whoever "
    "holds the manager's key could use a higher sequence first (how a transaction is "
    "sequenced is transact's, and no case here shows it). "
    "Where none of them runs code it is taken and changes nothing. It is "
    "refused for a sender that is a sub-account (\"notAPrimary\"), and another account's "
    "removes nothing of this one. The code of one name is the account's to remove too: "
    "its own setCode with no code for the sub-account, made or not. The sub-account's own "
    "send, and another account's, remove none (\"notItsPrimary\"). The "
    "administration's hold is of the account it names and of no other: a sub-account of a "
    "held account sends. Its code is the account's to set, so it is not changed while "
    "nothing is sent as the account.",
    "`order`: THE ORDER OF THE REFUSALS. Where more than one applies, the first of the list is "
    "the one a case names. `ownerAuth` is what transact asks before an owner's entry; "
    "`checkAuthSys` is what it asks of the accounts service, which decides for an account "
    "that is held or frozen, before an action sent as the account. The two lists "
    "`..OfASubAccount` are of a sub-account of the account: what the accounts service answers "
    "transact before an action sent as it, and what setcode and the accounts service answer a "
    "change of its code. `authCode` is what setcode answers a consent its sender may not "
    "give, and `removeAllCode` what it answers the sender of that action. "
    "`notMet` names the "
    "refusals no case meets: after a chain's boot transact's question refuses before them "
    "(\"held\", \"frozen\" and \"noOwner\" of the owner's own actions are met here as "
    "ownerAuth's), or they take a state no case builds (a request's number or a due time at "
    "the end of 32 bits; acceptOwner called by a service).",
]


def file_bytes():
    cases, steps = made()
    members = [
        ("definition", "A change of an account's owner and the owner's freeze, as the accounts "
                       "service keeps them: accounts.changeOwner, acceptOwner, cancelRequest, "
                       "settle and ownerFreeze, what the administration's hold does to a "
                       "request, what the freeze does to the account's sub-accounts, and "
                       "setcode.removeAllCode, by which an owner removes all code under the "
                       "account's names ahead of the freeze, each case with the account's "
                       "row of owners as bytes after every step."),
        ("note", NOTES),
        ("account", {"name": ACCOUNT, "number": "%016x" % NUMBERS[ACCOUNT]}),
        ("subAccounts", [{"sub": number, "name": sub_name(number),
                          "number": "%016x" % sub_number(number)}
                         for number in sorted({number for _, _, _, listed in CASES
                                               for number in subs_named(listed)})]),
        ("rowKey", row_key().hex()),
        ("changeDelay", CHANGE_DELAY),
        ("keys", {name: {"seed": SEEDS[name], "key": KEYS[name].hex()} for name in SEEDS}),
        ("checker", CHECKER.hex()),
        ("noChecker", NO_CHECKER.hex()),
        ("texts", TEXTS),
        ("order", ORDER),
        ("notMet", NOT_MET),
        ("cases", cases),
        ("steps", steps),
    ]
    lines = ["{"]
    for at, (name, value) in enumerate(members):
        end = "," if at + 1 < len(members) else ""
        if isinstance(value, list) and name != "notMet":
            lines.append(" %s: [" % json.dumps(name))
            lines += ["  %s%s" % (json.dumps(entry_), "," if n + 1 < len(value) else "")
                      for n, entry_ in enumerate(value)]
            lines.append(" ]%s" % end)
        else:
            lines.append(" %s: %s%s" % (json.dumps(name), json.dumps(value), end))
    lines.append("}")
    text = "\n".join(lines) + "\n"
    assert json.loads(text) == dict(members)
    return text.encode("ascii")


def main():
    arguments = sys.argv[1:]
    check = arguments[:1] == ["--check"]
    if len(arguments) != 1 and not (check and len(arguments) == 2):
        sys.exit("usage: owner_change_vectors.py OUTPUT_DIRECTORY | "
                 "owner_change_vectors.py --check [DIRECTORY]")
    made_bytes = file_bytes()
    if not check:
        # (written as the bytes the check compares: no platform's line ending is put in)
        with open(os.path.join(arguments[0], FILE), "wb") as f:
            f.write(made_bytes)
        return
    directory = arguments[1] if len(arguments) == 2 else os.path.dirname(os.path.abspath(__file__))
    path = os.path.join(directory, FILE)
    with open(path, "rb") as f:
        stored = f.read()
    if stored != made_bytes:
        at = next((i for i, (a, b) in enumerate(zip(stored, made_bytes)) if a != b),
                  min(len(stored), len(made_bytes)))
        sys.exit("%s is not what owner_change_vectors.py writes: they first differ at "
                 "byte %d (line %d)" % (path, at, stored[:at].count(b"\n") + 1))


if __name__ == "__main__":
    main()
