#!/usr/bin/env python3
"""The name a primary account gives a sub-account, and what moves the number that ends what
was signed for an account before (`authSequence`), as the `accounts` and `setcode` services
keep them (gofractally/psibase#3612), and the maker of the vector file beside it:

    sub-accounts.json   calls of `accounts.setSubName`, each with what the sub-account's row
                        and the index of labels hold after it, or the words it is refused
                        with; and moves of an account (a change of its code, of its auth
                        service, a hold, ...), each with the `authSequence` and the `state` of
                        its row after it and how often the account is told; and actions
                        sent as a sub-account, each with the account it is run as, or the
                        words it is refused with

    sub_account_vectors.py OUTPUT_DIRECTORY
    sub_account_vectors.py --check [DIRECTORY]

It works every answer out from the rule as it is written below, not from a service (it imports
no code of the tree): the file is a further reading of the rule, and a test of each form of
the service makes the call of a case on a chain and compares what the chain then holds.
`--check` writes nothing: it compares what it would write with the file in DIRECTORY (the
directory of this program where none is given), byte for byte, and exits 1 where they differ.

Python 3, standard library only.
"""
import json
import os
import sys

FILE = "sub-accounts.json"

# ---------------------------------------------------------------------------------------------
# The accounts
# ---------------------------------------------------------------------------------------------

# An account's number is 64 bits. The low 8 are 0 for a primary account and 1 to 255 for one
# of its sub-accounts; the rest is the primary's. The numbers of the names below are stated,
# not worked out here (the coder of names is not this file's subject): a test that reads the
# file holds each to the name.
ACCOUNTS = 0x0B1F639E7D000000    # the service
PRIMARIES = {
    "alice": 0x09178F0000000000,
    "bob": 0x5C5DC00000000000,
    # (a name as long as a name may be: its number is of the kind made from a hash of the
    # name, and its sub-accounts are labelled as any other's)
    "z" * 24: 0x8DA85E6C7E29C900,
}

# ---------------------------------------------------------------------------------------------
# The rule
# ---------------------------------------------------------------------------------------------

# A label is a name as an account's is: 1 to 24 characters, each one of these, with no `-`
# first, last or after another. A character's digit is its place here, counted from 1.
DIGITS = "-0123456789abcdefghijklmnopqrstuvwxyz"
PLACES = 24

NOT_A_SUB_ACCOUNT = "expected subaccount"
NOT_A_LABEL = "invalid subaccount label"

# `state`, a byte of an account's row. Bit 0 says the account is held, bit 1 that it acts as
# its primary. Naming a sub-account neither reads nor writes the byte.
HELD = 1
ACTS_AS_PRIMARY = 2


def is_label(text):
    return (1 <= len(text) <= PLACES and all(c in DIGITS for c in text)
            and text[0] != "-" and text[-1] != "-" and "--" not in text)


def packed(label):
    """A label as one number: 24 digits of base 38, the first character the most significant,
    and 0 for each place after the last character. No label: 0."""
    value = 0
    for at in range(PLACES):
        value = value * 38 + (DIGITS.index(label[at]) + 1 if at < len(label) else 0)
    assert value < 1 << 126
    return value


def index_key(primary, label):
    """The key of a label in the index: the table (the service's number, table 4, index 0),
    the primary's number and the packed label, each with its most significant byte first."""
    return (ACCOUNTS.to_bytes(8, "big") + (4).to_bytes(2, "big") + bytes([0])
            + primary.to_bytes(8, "big") + packed(label).to_bytes(16, "big"))


def set_sub_name(primary, sub, label):
    """What `setSubName(child, label)` comes to where the primary sends it and both accounts
    have a row: ("refused", words), or ("named", fullName, rows of the index under the primary).
    The label a sub-account had is no part of the answer: its row of the index is removed, so
    the one row left is the new label's, and none where the new label is the empty one."""
    if primary == 0 or sub == 0:
        return ("refused", NOT_A_SUB_ACCOUNT)
    if label and not is_label(label):
        return ("refused", NOT_A_LABEL)
    if not label:
        return ("named", 0, [])
    return ("named", packed(label), [[index_key(primary, label).hex(), "%02x" % sub]])


def numbered_name(primary_name, sub):
    """The name an account's number is written as, by which the account is found: a primary
    account's registered name, and for a sub-account its primary's name, `+` and its number in
    decimal, whatever label it has. The primary's name is the one in the primary's row: a
    sub-account's row holds its label and not that name."""
    return primary_name if sub == 0 else "%s+%d" % (primary_name, sub)


def shown_name(primary_name, sub, label):
    """How an account is shown to a person: a sub-account that has a label as its primary's
    name, `/` and the label; every other account by `numbered_name`. It is for reading only:
    it is no account's number."""
    if sub != 0 and label:
        return "%s/%s" % (primary_name, label)
    return numbered_name(primary_name, sub)


# ---------------------------------------------------------------------------------------------
# The rule of `authSequence`
# ---------------------------------------------------------------------------------------------

# The number is 64 bits and only ever grows, by one at a time. At its end the move that would
# add to it is refused whole: it is never wrapped to 0.
END = (1 << 64) - 1
EXHAUSTED = "auth sequence exhausted"
ONLY_SETCODE = "only setcode may report code changes"
EMPTY_HASH = "empty code hash"
NOT_STORED = "code is not stored"
UNKNOWN_AUTH_SERVICE = "unknown auth service"

ALWAYS, NEVER, WITH_THE_BIT = "always", "never", "with the bit"
KEEP, CLEAR, SET = "keep", "clear", "set"

# A move of an account: who sends which action, what it is sent with, and what the move does
# to the account's row: whether the number moves (WITH_THE_BIT: only where bit 1 of `state`
# changes), what becomes of bit 1 (the account acts as its primary), and of bit 0 (it is held).
# `C1` and `C2` are two modules; "the version it is stored under" is the one `setCode` put in
# the place of a 0.
MOVE_STEPS = [
    # The code the account runs: every change of it moves the number and clears bit 1, in one
    # write; what leaves the code as it is does neither.
    ("firstCode", "the account", "setcode.setCode", "C1; the account has no code",
     ALWAYS, CLEAR, KEEP),
    ("otherCode", "the account", "setcode.setCode", "C2; the account runs C1",
     ALWAYS, CLEAR, KEEP),
    ("sameCode", "the account", "setcode.setCode", "C1; the account runs C1",
     NEVER, KEEP, KEEP),
    ("noCode", "the account", "setcode.setCode", "no bytes; the account runs C1",
     ALWAYS, CLEAR, KEEP),
    ("noCodeStill", "the account", "setcode.setCode", "no bytes; the account has no code",
     NEVER, KEEP, KEEP),
    ("stageCode", "another account", "setcode.stageCode", "C2 for the account, which runs C1",
     NEVER, KEEP, KEEP),
    ("stagedCode", "the account", "setcode.setCodeStaged",
     "C2, staged for it; the account runs C1", ALWAYS, CLEAR, KEEP),
    ("stagedSame", "the account", "setcode.setCodeStaged",
     "C1, staged for it; the account runs C1", NEVER, KEEP, KEEP),
    ("holdCode", "the account", "setcode.holdCode", "C1, which the account runs",
     NEVER, KEEP, KEEP),
    ("firstCodeByHash", "the account", "setcode.setCodeByHash",
     "the code another account runs, under the version it is stored under; the account has "
     "no code", ALWAYS, CLEAR, KEEP),
    ("otherCodeByHash", "the account", "setcode.setCodeByHash",
     "the code another account runs, under the version it is stored under; the account runs "
     "C1", ALWAYS, CLEAR, KEEP),
    ("sameCodeByHash", "the account", "setcode.setCodeByHash",
     "C1, under the version it is stored under; the account runs C1", NEVER, KEEP, KEEP),
    ("authServiceCode", "the account's auth service", "setcode.setCode",
     "other code for the auth service itself", NEVER, KEEP, KEEP),
    ("undone", "the account", "setcode.setCode",
     "C1; the account has no code; the next action of the transaction fails",
     NEVER, KEEP, KEEP),
    # Who decides for the account
    ("setAuthServ", "the account", "accounts.setAuthServ", "another auth service",
     ALWAYS, CLEAR, KEEP),
    # An auth service is an account that has a row. Code can run as an account that has none
    # (a sub-account its primary set code for and never made): no account takes it.
    ("setAuthServNoRow", "the account", "accounts.setAuthServ",
     "an account that runs code which says yes to every account, and has no row",
     NEVER, KEEP, KEEP),
    ("signOut", "the account", "accounts.signOut", "", ALWAYS, KEEP, KEEP),
    ("incAuthSeq", "the account's auth service", "accounts.incAuthSeq", "the account",
     ALWAYS, KEEP, KEEP),
    ("incAuthSeqOther", "an account that is not its auth service", "accounts.incAuthSeq",
     "the account", NEVER, KEEP, KEEP),
    ("setSubName", "the primary account", "accounts.setSubName", "the account and a label",
     NEVER, KEEP, KEEP),
    # A hold and its release change bit 0 and nothing else.
    ("freeze", "accounts", "accounts.freeze", "the account", NEVER, KEEP, SET),
    ("unfreeze", "accounts", "accounts.unfreeze", "the account", NEVER, KEEP, CLEAR),
    # The account is let act as its primary, or no more: the number moves where the bit does.
    ("actAsPrimary", "the primary account", "accounts.setActAs", "the account, to act as it",
     WITH_THE_BIT, SET, KEEP),
    ("actAsItself", "the primary account", "accounts.setActAs",
     "the account, to act as itself", WITH_THE_BIT, CLEAR, KEEP),
]
RULE = {step[0]: step[4:] for step in MOVE_STEPS}
assert len(RULE) == len(MOVE_STEPS)

# A move that is refused for every row, and the words: nothing of the row changes, whatever
# number and `state` it has (the number at its end too: this refusal comes first).
REFUSED = {"setAuthServNoRow": UNKNOWN_AUTH_SERVICE}
assert all(RULE[move] == (NEVER, KEEP, KEEP) for move in REFUSED)

# An action the services do not have yet: a case of its moves is stated, and marked as waiting
# for it (`waits`).
NOT_YET = {"accounts.setActAs": "setActAs"}


def bit(state, mask, what):
    return {KEEP: state, CLEAR: state & ~mask, SET: state | mask}[what]


def moved(auth_sequence, state, move):
    """What a move comes to for a row with this number and this `state`: ("refused", words),
    or ("moved", authSequence, state, how often the account is told that its number moved)."""
    if move in REFUSED:
        return ("refused", REFUSED[move])
    number, acts, held = RULE[move]
    after = bit(bit(state, ACTS_AS_PRIMARY, acts), HELD, held)
    moves = number == ALWAYS or (number == WITH_THE_BIT
                                 and (after ^ state) & ACTS_AS_PRIMARY != 0)
    if not moves:
        return ("moved", auth_sequence, after, 0)
    if auth_sequence == END:
        return ("refused", EXHAUSTED)
    return ("moved", auth_sequence + 1, after, 1)


# ---------------------------------------------------------------------------------------------
# The rule of an action sent as a sub-account
# ---------------------------------------------------------------------------------------------

# An action of a transaction is run as its sender where WHO DECIDES for the sender says yes:
# the sender's auth service, and the accounts service itself while the sender is held, which
# says no to everything. A sender that is a sub-account is held, besides, to the account it
# was when the question was asked: code decides for it, and code can change the account it
# decides for while it is asked. So where the auth service, the number or the `state` of the
# sub-account's row is other after the question than before it, the action is refused. A
# primary account is asked about once and its row is not read.
SUB, PRIMARY = "alice+2", "carol"
NO_ROW = "account <sender> does not exist"
HELD_NO = "<sender> is held: nothing can be done as it until the hold is released"
NOT_AUTHORIZED = "Authorization for <sender> -> <action> failed"
CHANGED = "subaccount authority changed"
NOT_BY_A_WALK = "runAs: caller is not authorized"
NO_CALLBACK_AS = {"objective": "Objective callbacks must have 'transact' as sender",
                  "subjective": "Subjective callbacks must not have a sender"}

# What the sender's auth service does when it is asked
YES, NO, YES_MOVED = "says yes", "says no", "says yes, having moved the number of the account"

# How the action is sent
IN_A_TRANSACTION = "an action of a transaction"
SECOND = "the second action of a transaction"
SEQUENCED = "the first action of a sequenced transaction"
BY_ITS_PRIMARY = "its primary account has transact run it (runAs)"
ASKED_FIRST = "the first action of a transaction that transact is asked about (checkFirstAuth)"
CALLBACKS = {"objective": "an objective callback of transact (addCallback)",
             "subjective": "a subjective callback of transact (addCallback)"}
WAYS = [IN_A_TRANSACTION, SECOND, SEQUENCED, BY_ITS_PRIMARY, ASKED_FIRST] + \
    sorted(CALLBACKS.values())


def sent(way, sender, row, state, decider):
    """What becomes of an action that is sent this way as `sender`, whose row (if it has one)
    has this `state` and whose auth service does this when it is asked: ("runs", the account it
    is run as), ("asked",) where the question is all there is and the answer is yes, or
    ("refused", words)."""
    sub = "+" in sender
    for kind, how in CALLBACKS.items():
        # A callback is transact's own or nobody's: none is ever sent as an account
        if way == how:
            return ("refused", NO_CALLBACK_AS[kind])
    if not row:
        return ("refused", NO_ROW)
    if way == BY_ITS_PRIMARY:
        # The primary account may act as its sub-account, which is not asked, unless the
        # sub-account is held: then the primary is one more account that stands behind it,
        # and nobody stands behind a held account.
        assert sub
        return ("refused", NOT_BY_A_WALK) if state & HELD else ("runs", sender)
    if state & HELD:
        return ("refused", HELD_NO)
    if decider == NO:
        return ("refused", NOT_AUTHORIZED)
    if way == ASKED_FIRST:
        assert decider == YES
        return ("asked",)
    if decider == YES_MOVED and sub:
        return ("refused", CHANGED)
    return ("runs", sender)


# ---------------------------------------------------------------------------------------------
# The cases
# ---------------------------------------------------------------------------------------------

# (case, primary, the low byte of the account named, the label it has before the call, its
# `state` before the call, the label given)
LABELS = [
    ("N01", "bob", 2, "", 0, "pit"),
    ("N02", "bob", 2, "", ACTS_AS_PRIMARY, "pit"),
    ("N03", "bob", 1, "", 0, "invites"),
    ("N04", "bob", 1, "invites", 0, "welcome"),
    ("N05", "alice", 255, "", 0, "pit"),
    ("N06", "z" * 24, 255, "", ACTS_AS_PRIMARY, "z" * 24),
    ("N07", "bob", 2, "pit", ACTS_AS_PRIMARY, ""),
    ("N08", "bob", 2, "", 0, ""),
    ("N09", "bob", 0, "", 0, "pit"),
    ("N10", "bob", 2, "", 0, "0"),
    ("N11", "bob", 2, "", 0, "ab-10"),
    # The label is the name of another account (`alice`, and `alice+2` is how the number of
    # that account's sub-account 2 is written): the sub-account's names are its primary's
    ("N12", "bob", 2, "", 0, "alice"),
    ("NB0", "bob", 2, "", 0, "-a"),
    ("NB1", "bob", 2, "", 0, "ab-"),
    ("NB2", "bob", 2, "", 0, "a--b"),
    ("NB3", "bob", 2, "", 0, "a/pit"),
    ("NB4", "bob", 2, "", 0, "a+b"),
    ("NB5", "bob", 2, "", 0, "Pit"),
    ("NB6", "bob", 2, "", 0, "a" * 25),
]

# (case, `authSequence` and `state` of the account's row before the move, the move)
MOVES = [
    ("S00", 0, 0, "firstCode"),
    ("S01", 1, 0, "setAuthServ"),
    ("S02", 2, 0, "setSubName"),
    ("S03", 2, 0, "sameCode"),
    ("S04", 2, 0, "otherCode"),
    ("S05", 3, 0, "otherCode"),
    ("S06", 4, 0, "signOut"),
    ("S07", 7, ACTS_AS_PRIMARY, "noCode"),
    ("S08", 7, ACTS_AS_PRIMARY, "setAuthServ"),
    ("S09", 7, ACTS_AS_PRIMARY, "signOut"),
    ("S10", 7, ACTS_AS_PRIMARY, "setSubName"),
    ("S11", 7, 0, "actAsPrimary"),
    ("S12", 7, ACTS_AS_PRIMARY, "actAsPrimary"),
    ("S13", 7, ACTS_AS_PRIMARY, "actAsItself"),
    ("S14", 7, 0, "actAsItself"),
    ("S15", 7, 0, "authServiceCode"),
    ("S16", 7, ACTS_AS_PRIMARY, "freeze"),
    ("S17", 7, HELD, "unfreeze"),
    ("S18", 7, 0, "incAuthSeq"),
    ("S19", 7, 0, "incAuthSeqOther"),
    ("S20", 7, 0, "stageCode"),
    ("S21", 7, 0, "holdCode"),
    ("S22", 7, 0, "stagedSame"),
    ("S23", 7, ACTS_AS_PRIMARY, "stagedCode"),
    ("S24", 7, ACTS_AS_PRIMARY, "undone"),
    ("S25", END, 0, "setAuthServ"),
    ("S26", END, 0, "sameCode"),
    # An auth service that has no row is refused, and the bit and the number stay
    ("A01", 7, ACTS_AS_PRIMARY, "setAuthServNoRow"),
    ("A02", END, 0, "setAuthServNoRow"),
    # Code taken by its hash moves the number as code that is sent does
    ("H01", 0, 0, "firstCodeByHash"),
    ("H02", 7, ACTS_AS_PRIMARY, "otherCodeByHash"),
    ("H03", 7, ACTS_AS_PRIMARY, "sameCodeByHash"),
    # The release of an account that acts as its primary and is held
    ("H04", 7, ACTS_AS_PRIMARY | HELD, "unfreeze"),
    # No code where there was none is no change of code
    ("H05", 7, ACTS_AS_PRIMARY, "noCodeStill"),
    # At the end of the number: every move that adds to it is refused
    ("E01", END, 0, "signOut"),
    ("E02", END, 0, "incAuthSeq"),
    ("E03", END, ACTS_AS_PRIMARY, "firstCode"),
    ("E04", END, 0, "otherCode"),
    ("E05", END, 0, "noCode"),
    ("E06", END, 0, "stagedCode"),
    ("E07", END, 0, "firstCodeByHash"),
    # ... and the ones that add nothing are taken
    ("E08", END, ACTS_AS_PRIMARY, "freeze"),
    ("E09", END, 0, "sameCodeByHash"),
]

# A sub-account from its making on: (case, the steps). A step is a move of the sub-account
# (`child`) or of a service it names as its auth service (`service`); "newAccount" is the
# making of the row, by `accounts.newAccount`, with the number 0.
LINKS = [
    # The sub-account runs code taken by its hash and is its own auth service; it then takes
    # other code and the first again: the number does not come back.
    ("L01", [("child", "newAccount"), ("child", "setSubName"), ("child", "firstCodeByHash"),
             ("child", "setAuthServ"), ("child", "otherCodeByHash"),
             ("child", "otherCodeByHash")]),
    # The sub-account names a service as its auth service; the service's code changes later,
    # and with it the service's number alone.
    ("L02", [("service", "newAccount"), ("service", "firstCodeByHash"), ("child", "newAccount"),
             ("child", "setAuthServ"), ("service", "otherCode")]),
]

# (case, how the action is sent, the sender, whether the sender has a row, the `state` of the
# row, what the sender's auth service does when it is asked)
SENDS = [
    # In a transaction: run as the sender where who decides for it says yes
    ("T01", IN_A_TRANSACTION, SUB, 1, 0, YES),
    ("T02", IN_A_TRANSACTION, SUB, 1, HELD, YES),
    ("T03", IN_A_TRANSACTION, SUB, 1, 0, NO),
    ("T04", IN_A_TRANSACTION, SUB, 0, 0, YES),
    # The sub-account is not the account it was when its decider was asked: at any place in a
    # transaction, and in a sequenced one
    ("T05", IN_A_TRANSACTION, SUB, 1, 0, YES_MOVED),
    ("T06", SECOND, SUB, 1, 0, YES_MOVED),
    ("T07", SEQUENCED, SUB, 1, 0, YES_MOVED),
    ("T08", SEQUENCED, SUB, 1, 0, YES),
    ("T09", SEQUENCED, SUB, 1, HELD, YES),
    # ... which is a rule of sub-accounts: a primary account's row is not read
    ("T10", IN_A_TRANSACTION, PRIMARY, 1, 0, YES_MOVED),
    # By its primary account, which does not ask the sub-account's auth service
    ("R01", BY_ITS_PRIMARY, SUB, 1, 0, NO),
    ("R02", BY_ITS_PRIMARY, SUB, 1, HELD, YES),
    # Asked about and not run
    ("F01", ASKED_FIRST, SUB, 1, 0, YES),
    ("F02", ASKED_FIRST, SUB, 1, HELD, YES),
    ("F03", ASKED_FIRST, SUB, 1, 0, NO),
    # No callback is sent as an account
    ("C01", CALLBACKS["objective"], SUB, 1, 0, YES),
    ("C02", CALLBACKS["subjective"], SUB, 1, 0, YES),
]

# The actions as a caller packs them: the action's number, and its arguments (for
# `setSubName` and `getSub` those of the first case: the sub-account `bob+2`, or its primary,
# and the label `pit`; for `codeChanged` the account `bob+2`; for `setCodeByHash` the account
# `bob+2`, a hash of 32 bytes 11, type 0 and version 1). They are stated, not worked out
# here: the numbering of actions and the packing of arguments are the format's, and a test
# that reads the file holds what its own packer makes to them.
CALLS = [
    ("setSubName", 0x6DC71278E9000000, "0c0000000200000000c05d5c0c000000706974"),
    ("getSub", 0x4801E13600000000, "0c0000000000000000c05d5c0c000000706974"),
    ("codeChanged", 0x34A526C000000000, "080200000000c05d5c"),
    ("setCodeByHash", 0x6DD38FD7D9000000, "2a0200000000c05d5c" + "11" * 32 + "0001"),
]

DEFINITION = (
    "The name a primary account gives one of its sub-accounts: accounts.setSubName(child, "
    "label) writes the label, packed, into `fullName` of the sub-account's row, and keeps one "
    "row for it in the index of labels (table 4 of the service), by which accounts.getSub("
    "parent, label) finds the sub-account. The empty label takes the name away. And the "
    "number of an account's row that ends what was signed for the account before "
    "(`authSequence`): which moves of an account add one to it, which leave it, and what "
    "becomes of the byte `state` of the row with each. And an action sent as a sub-account: "
    "the account transact runs it as, or the words it is refused with.")

NOTE = [
    "An account's number is written as 16 hexadecimal digits and `fullName` as 32, the most "
    "significant first. A key and a value are the bytes as they lie in the service's "
    "database, in hexadecimal; the key is whole, with the table before it (`labelTable`).",
    "A case of `labels` is one call of setSubName(`child`, `label`), sent by the primary "
    "account, on a chain of its own where `primary` is registered by that name, as is every "
    "other primary account a case of `labels` names, and, where `child` is a sub-account, "
    "`child` has a row too. Before the call the sub-account has the "
    "label `had` (the empty text: none), given by a call of the same action, and the byte "
    "`state` of its row is `state` (2: the bit that says the account acts as its primary).",
    "After a call that is taken: `fullName` of the sub-account's row is `fullName`; `index` "
    "is every row the index holds under the primary, key and value (so the row of the label "
    "it had is there no more); the row's `state`, auth service and `authSequence` are what "
    "they were, and no event is emitted. `numbered` is then the name the sub-account's number "
    "is written as, by which it is found: its primary's name as the primary's row holds it, "
    "`+` and its number, whatever its label. `shown` is how it is shown to a person: its "
    "primary's name, `/` and its label, and `numbered` while it has none. Of the primary "
    "account both are its name, `primary`. No name of a sub-account begins with its label: "
    "the label and `+` and a number is how a sub-account of the account of that name is "
    "written, where there is one (N12).",
    "After a call that is `refused` (the words the service aborts with), nothing is changed.",
    "`calls`: each action as a caller packs it. `method` is the action's number, written as "
    "an account's number is; `arguments` the packed arguments of setSubName(5c5dc00000000002, "
    "\"pit\"), of getSub(5c5dc00000000000, \"pit\"), of codeChanged(5c5dc00000000002) and of "
    "setCodeByHash(5c5dc00000000002, 32 bytes 11, 0, 1), in hexadecimal.",
    "`moveSteps`: what each move is. `sender` sends `action`, with `with`; `number` says "
    "whether the move adds one to the account's `authSequence` (\"with the bit\": only where "
    "bit 1 of `state` changes), `actsAsPrimary` what becomes of bit 1 of `state` and `held` "
    "what becomes of bit 0. Where the number moves, the row is written once and the account "
    "is told once (the event of `accounts` that says an account's number moved, for that "
    "account alone); where it does not, the account is not told. A move that has `refused` "
    "is refused for every row, with those words.",
    "A case of `moves` is one move of an account whose row has `authSequence` and `state` "
    "before it, on a chain of its own; the number is written in decimal. After a move that "
    "is taken the row has `after.authSequence` and `after.state`, and the account was told "
    "`after.told` times. After a move that is `refused` nothing is changed: not the row, and "
    "not what the action was to change (the code the account runs, its auth service). `waits` "
    "names an action no service has yet: the case is of that action's rule and no test runs "
    "it until the action is there.",
    "A case of `sends` is one action sent as `sender` (a sub-account, or a primary account "
    "where the case is of one), on a chain of its own. `way` is how it is sent, one of "
    "`ways`. `row` says whether the sender has a row (1) or none (0: nobody made the "
    "account), `state` is the byte of that row, and `authService` is what the sender's auth "
    "service does when it is asked whether the action may be sent: it says yes, it says no, "
    "or it says yes having first had the accounts service add one to the sender's "
    "`authSequence` (incAuthSeq, which an account's auth service may send). The action is "
    "then run as `runsAs`; or it is `refused`, with these words, and nothing is changed; or "
    "`asked` is 1: the question is all there is, its answer is yes, and no action is run. In "
    "the words of a refusal `<sender>` stands for the sender's name as its number is written "
    "and `<action>` for the service and the action the way transact writes them. A primary "
    "account that is run as itself after its auth service moved its number has the number "
    "that was moved: nothing holds it to the number it had.",
    "A case of `links` is one sub-account from its making on: after each step, `child` is "
    "the sub-account's `authSequence` and `service` that of the service it names as its auth "
    "service, in decimal. A step is a move of `account`, as in `moveSteps`; \"newAccount\" is "
    "the making of the row.",
]


def number(value):
    return "%016x" % value


def file_bytes():
    cases = []
    for name, primary, sub, had, state, label in LABELS:
        base = PRIMARIES[primary]
        assert base & 255 == 0 and 0 <= sub <= 255
        assert had == "" or is_label(had)
        case = {"case": name, "primary": primary, "child": number(base | sub), "had": had,
                "state": state, "label": label}
        answer = set_sub_name(base, sub, label)
        if answer[0] == "refused":
            case["refused"] = answer[1]
        else:
            case["fullName"] = "%032x" % answer[1]
            case["index"] = answer[2]
            case["numbered"] = numbered_name(primary, sub)
            case["shown"] = shown_name(primary, sub, label)
        cases.append(case)
    assert len({case["case"] for case in cases}) == len(cases)
    steps = [{"move": name, "sender": sender, "action": action, "with": sent, "number": moves,
              "actsAsPrimary": acts, "held": held}
             for name, sender, action, sent, moves, acts, held in MOVE_STEPS]
    for step in steps:
        if step["move"] in REFUSED:
            step["refused"] = REFUSED[step["move"]]
    moves = []
    for name, auth_sequence, state, move in MOVES:
        case = {"case": name, "authSequence": str(auth_sequence), "state": state, "move": move}
        answer = moved(auth_sequence, state, move)
        if answer[0] == "refused":
            case["refused"] = answer[1]
        else:
            case["after"] = {"authSequence": str(answer[1]), "state": answer[2],
                             "told": answer[3]}
        action = next(step[2] for step in MOVE_STEPS if step[0] == move)
        if action in NOT_YET:
            case["waits"] = NOT_YET[action]
        moves.append(case)
    assert len({case["case"] for case in moves} | {case["case"] for case in cases}) \
        == len(moves) + len(cases)
    links = []
    for name, line in LINKS:
        numbers, said = {}, []
        for account, move in line:
            if move == "newAccount":
                assert account not in numbers
                numbers[account] = 0
            else:
                answer = moved(numbers[account], 0, move)
                assert answer[0] == "moved"
                numbers[account] = answer[1]
            step = {"account": account, "move": move}
            step.update((who, str(value)) for who, value in sorted(numbers.items()))
            said.append(step)
        links.append({"case": name, "steps": said})
    sends = []
    for name, way, sender, row, state, decider in SENDS:
        assert way in WAYS and sender in (SUB, PRIMARY) and decider in (YES, NO, YES_MOVED)
        case = {"case": name, "way": way, "sender": sender, "row": row, "state": state,
                "authService": decider}
        answer = sent(way, sender, row, state, decider)
        if answer[0] == "refused":
            case["refused"] = answer[1].replace("<sender>", sender)
        elif answer[0] == "asked":
            case["asked"] = 1
        else:
            case["runsAs"] = answer[1]
        sends.append(case)
    assert len({case["case"] for case in sends} | {case["case"] for case in moves}
               | {case["case"] for case in cases}) == len(sends) + len(moves) + len(cases)
    members = [
        ("definition", DEFINITION),
        ("note", NOTE),
        ("labelTable", index_key(0, "")[:11].hex()),
        ("texts", {"notASubAccount": NOT_A_SUB_ACCOUNT, "notALabel": NOT_A_LABEL,
                   "exhausted": EXHAUSTED, "onlySetcode": ONLY_SETCODE,
                   "emptyHash": EMPTY_HASH, "notStored": NOT_STORED,
                   "unknownAuthService": UNKNOWN_AUTH_SERVICE,
                   "authorityChanged": CHANGED}),
        ("calls", [{"action": name, "method": number(method), "arguments": arguments}
                   for name, method, arguments in CALLS]),
        ("labels", cases),
        ("moveSteps", steps),
        ("moves", moves),
        ("links", links),
        ("ways", WAYS),
        ("sends", sends),
    ]
    lines = ["{"]
    for at, (name, value) in enumerate(members):
        end = "," if at + 1 < len(members) else ""
        if isinstance(value, list):
            lines.append(" %s: [" % json.dumps(name))
            lines += ["  %s%s" % (json.dumps(entry), "," if n + 1 < len(value) else "")
                      for n, entry in enumerate(value)]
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
        sys.exit("usage: sub_account_vectors.py OUTPUT_DIRECTORY | "
                 "sub_account_vectors.py --check [DIRECTORY]")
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
        sys.exit("%s is not what sub_account_vectors.py writes: they first differ at "
                 "byte %d (line %d)" % (path, at, stored[:at].count(b"\n") + 1))


if __name__ == "__main__":
    main()
