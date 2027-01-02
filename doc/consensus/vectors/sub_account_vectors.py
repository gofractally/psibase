#!/usr/bin/env python3
"""The name a primary account gives a sub-account, and what moves the number that ends what
was signed for an account before (`authSequence`), as the `accounts` and `setcode` services
keep them (gofractally/psibase#3612), and the maker of the vector file beside it:

    sub-accounts.json   calls of `accounts.setSubName`, each with what the sub-account's row
                        and the index of labels hold after it, or the words it is refused
                        with; and moves of an account (a change of its code, of its auth
                        service, a hold, ...), each with the `authSequence` and the `state` of
                        its row after it and how often the account is told; calls of
                        `accounts.setActAs`, which lets a sub-account act as its primary,
                        each with the row after it or the words it is refused with; and
                        actions sent as a sub-account, each with the account it is run as,
                        or the words it is refused with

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
# add to it is refused whole: it is never wrapped to 0. But for one: where a primary account
# takes back the bit by which a sub-account acts as it (its setActAs with false, and every
# move of its own number), the bit of a sub-account whose number is at its end is cleared and
# the number is left. A primary is never locked by a sub-account's row.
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
# the place of a 0. Who sends for an account's code is its primary account, which a primary
# account is itself (`setcode` takes no code from a sub-account's own send); what is staged
# for an account is taken by the account, which, where it is a sub-account, needs its
# primary account's consent to that code (`setcode.authCode`) earlier in the transaction.
ITS_PRIMARY = "the account's primary account"
CONSENTED = "; for a sub-account, on its primary account's consent to that code"
MOVE_STEPS = [
    # The code the account runs: every change of it moves the number and clears bit 1, in one
    # write; what leaves the code as it is does neither.
    ("firstCode", ITS_PRIMARY, "setcode.setCode", "C1; the account has no code",
     ALWAYS, CLEAR, KEEP),
    ("otherCode", ITS_PRIMARY, "setcode.setCode", "C2; the account runs C1",
     ALWAYS, CLEAR, KEEP),
    ("sameCode", ITS_PRIMARY, "setcode.setCode", "C1; the account runs C1",
     NEVER, KEEP, KEEP),
    ("noCode", ITS_PRIMARY, "setcode.setCode", "no bytes; the account runs C1",
     ALWAYS, CLEAR, KEEP),
    ("noCodeStill", ITS_PRIMARY, "setcode.setCode", "no bytes; the account has no code",
     NEVER, KEEP, KEEP),
    ("stageCode", "another account", "setcode.stageCode", "C2 for the account, which runs C1",
     NEVER, KEEP, KEEP),
    ("stagedCode", "the account", "setcode.setCodeStaged",
     "C2, staged for it; the account runs C1" + CONSENTED, ALWAYS, CLEAR, KEEP),
    ("stagedSame", "the account", "setcode.setCodeStaged",
     "C1, staged for it; the account runs C1" + CONSENTED, NEVER, KEEP, KEEP),
    ("holdCode", "the account", "setcode.holdCode", "C1, which the account runs",
     NEVER, KEEP, KEEP),
    ("firstCodeByHash", ITS_PRIMARY, "setcode.setCodeByHash",
     "the code another account runs, under the version it is stored under; the account has "
     "no code", ALWAYS, CLEAR, KEEP),
    ("otherCodeByHash", ITS_PRIMARY, "setcode.setCodeByHash",
     "the code another account runs, under the version it is stored under; the account runs "
     "C1", ALWAYS, CLEAR, KEEP),
    ("sameCodeByHash", ITS_PRIMARY, "setcode.setCodeByHash",
     "C1, under the version it is stored under; the account runs C1", NEVER, KEEP, KEEP),
    ("authServiceCode", "the account's auth service", "setcode.setCode",
     "other code for the auth service itself", NEVER, KEEP, KEEP),
    ("undone", ITS_PRIMARY, "setcode.setCode",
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
    # (To set the bit the account's auth service is asked, and here it answers that it takes
    # it: the rule of the action is below, under `set_act_as`.)
    ("actAsPrimary", "the primary account", "accounts.setActAs",
     "the account, to act as it; the account's auth service takes it",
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


def bit(state, mask, what):
    return {KEEP: state, CLEAR: state & ~mask, SET: state | mask}[what]


def moved(auth_sequence, state, move):
    """What a move comes to for a row with this number and this `state`: ("refused", words),
    or ("moved", authSequence, state, how often the account is told that its number moved)."""
    if move in REFUSED:
        return ("refused", REFUSED[move])
    number, acts, held = RULE[move]
    after = bit(bit(state, ACTS_AS_PRIMARY, acts), HELD, held)
    if move == "actAsPrimary" and after != state and state & HELD:
        # The bit is not set for an account that is held
        return ("refused", NOT_AVAILABLE)
    moves = number == ALWAYS or (number == WITH_THE_BIT
                                 and (after ^ state) & ACTS_AS_PRIMARY != 0)
    if not moves:
        return ("moved", auth_sequence, after, 0)
    if auth_sequence == END:
        if move == "actAsItself":
            # The bit is taken back and the number is left: nobody is told of a number
            return ("moved", END, after, 0)
        return ("refused", EXHAUSTED)
    return ("moved", auth_sequence + 1, after, 1)


# THE BIT DOES NOT OUTLIVE THE PRIMARY THAT GAVE IT. A primary account lets a sub-account act
# as it (bit 1 of the sub-account's `state`) while it is the account it is. Every move that
# adds one to the PRIMARY's own number takes the bit from every sub-account of that primary
# that has it, in the same action, the way setActAs(.., false, ..) takes it: the bit and the
# sub-account's number, by one, in one write, and the sub-account is told. A sub-account that
# has not the bit is not written. A move that leaves the primary's number leaves its
# sub-accounts, and so does a move of a sub-account's own number: the other sub-accounts are
# not its to end. The PRIMARY's own number at its end refuses the move whole. That of a
# sub-account that has the bit does not: its bit is cleared, its number is left, it is not
# told, and the primary's move is taken (the primary could else not change its keys, its auth
# service or its code while one sub-account that acts as it had that number).
def family_moved(rows, who, move):
    """What a move of one account comes to for it, its primary and the primary's other
    sub-accounts. `rows`: the low byte of each account's number (0: the primary) to its
    (authSequence, state) before the move; `who`: the low byte of the account that moves.
    ("refused", words), or ("moved", the same of every row after it, with how often the
    account is told: (authSequence, state, told))."""
    answer = moved(rows[who][0], rows[who][1], move)
    if answer[0] == "refused":
        return answer
    after = {low: row + (0,) for low, row in rows.items()}
    after[who] = answer[1:]
    if who == 0 and answer[3]:
        for low, (auth_sequence, state) in rows.items():
            if low and state & ACTS_AS_PRIMARY:
                if auth_sequence == END:
                    after[low] = (END, state & ~ACTS_AS_PRIMARY, 0)
                else:
                    after[low] = (auth_sequence + 1, state & ~ACTS_AS_PRIMARY, 1)
    return ("moved", after)


# ---------------------------------------------------------------------------------------------
# The rule of `setActAs`
# ---------------------------------------------------------------------------------------------

# accounts.setActAs(child, enabled, expectedAuth, expectedSeq) sets bit 1 of the `state` of a
# sub-account's row, or clears it. Its primary account sends it, and names the auth service
# and the `authSequence` of the sub-account's row as it read them: the bit is SET for that
# account and no other. Where the bit is as asked already nothing is written, and nobody is
# asked. To set it, neither account is held, and the sub-account's auth service is asked
# whether it takes it (`canActAsSys(child, parent)`): only its `true` is a yes, and a service
# that fails the call fails the action. The bit and the number, which moves by one, are
# written together.
#
# TO CLEAR IT NEEDS NONE OF THAT, and what the primary names is not looked at: who decides for
# a sub-account moves its number when it likes, and a sub-account whose number never stands
# still between the primary's reading and its action would keep the bit for good. Nor does
# the sub-account's number at its end stand in the way: the bit is cleared and the number is
# left (to SET the bit there is refused, as every other addition to a number is).
ONLY_PRIMARY = "only primary may manage subaccount"
UNKNOWN_PRIMARY = "unknown primary account"
UNKNOWN_SUB = "unknown subaccount"
STALE = "stale subaccount authority"
NOT_AVAILABLE = "delegation unavailable"
NOT_SUPPORTED = "parent authority unsupported"

# Who sends it
BY_PRIMARY, BY_ANOTHER, BY_ITSELF = \
    "the primary account", "another account", "the sub-account itself"
# The account named
A_SUB, A_SUB_NO_ROW, A_PRIMARY, A_SUB_NO_PRIMARY = (
    "a sub-account", "a sub-account that has no row", "a primary account",
    "a sub-account whose primary has no row")
# The auth service and the number named
THE_ROWS, OTHER_AUTH, OTHER_NUMBER = "the row's", "another auth service", "another number"
# ... and what an OLD WORD of the primary names: the row's while a bit the primary gave before
# stood. The word lay unsent (an approved proposal of a shared account, an accepted staged
# transaction); the bit was taken back and given again since; and the word is run now
THE_ROWS_BEFORE = "the row's while the bit stood before"
# What the sub-account's auth service does with `canActAsSys`. An auth service may not have
# accounts change a row while accounts asks it: the call it makes is refused, and it fails.
TAKES, TAKES_NOT, NO_SUCH_ACTION, TAKES_HAVING_MOVED = (
    "answers true", "answers false", "has no such action",
    "answers true, having had accounts add one to the number of the sub-account")


def set_act_as(sender, child, enabled, named, auth_sequence, state, primary_state, policy):
    """What `setActAs` comes to: ("refused", words); ("fails",) where the action fails in the
    call of the auth service; or ("moved", authSequence, state, how often the sub-account is
    told) of the sub-account's row. `state` and `primary_state` are the bytes of the two rows
    before it."""
    if child == A_PRIMARY:
        return ("refused", NOT_A_SUB_ACCOUNT)
    if sender != BY_PRIMARY:
        return ("refused", ONLY_PRIMARY)
    if child == A_SUB_NO_PRIMARY:
        return ("refused", UNKNOWN_PRIMARY)
    if child == A_SUB_NO_ROW:
        return ("refused", UNKNOWN_SUB)
    assert child == A_SUB
    if enabled and named != THE_ROWS:
        return ("refused", STALE)
    if bool(state & ACTS_AS_PRIMARY) == bool(enabled):
        return ("moved", auth_sequence, state, 0)
    if not enabled:
        if auth_sequence == END:
            return ("moved", END, state & ~ACTS_AS_PRIMARY, 0)
        return ("moved", auth_sequence + 1, state & ~ACTS_AS_PRIMARY, 1)
    if (state | primary_state) & HELD:
        return ("refused", NOT_AVAILABLE)
    if policy in (NO_SUCH_ACTION, TAKES_HAVING_MOVED):
        return ("fails",)
    if policy == TAKES_NOT:
        return ("refused", NOT_SUPPORTED)
    assert policy == TAKES
    if auth_sequence == END:
        return ("refused", EXHAUSTED)
    return ("moved", auth_sequence + 1, state | ACTS_AS_PRIMARY, 1)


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
#
# A SUB-ACCOUNT THAT ACTS AS ITS PRIMARY (bit 1 of `state`) has an action of a transaction run
# with the primary account as its sender, where all of this holds; the first that does not is
# the refusal:
#  1. the primary has a row and is not held;
#  2. the action is not one of the accounts service (`BY_NAME`), nor of a service that can
#     itself act as another account: one whose code holds the privilege, the flag of its code
#     row by which the node lets a service call another as any sender (`PRIVILEGED`: the ones
#     the cases name). An action sent by a sub-account as its primary never reaches such a
#     service: it would do as the primary what is refused here (`staged-tx` runs, as an
#     account that accepted it, each staged action that account's auth service lets its own
#     word do, and takes its sender's word for the acceptance; `setcode` gives an account
#     code that runs as it). The rule is said by what a service can do and by no
#     list of names. Nobody is asked about these;
#  3. who decides for the sub-account says yes, asked about the sub-account;
#  4. who decides for the PRIMARY says that the primary's own word is enough for the action
#     (isAuthSys(primary, [primary], the action's service and method): what the acceptance of
#     a staged transaction asks, "the account itself stands behind this, by a route that does
#     not say with which key"). What an auth service keeps for its account's keys is so not
#     done by a sub-account, and this rule holds no list of such actions: the answer is taken
#     as it comes;
#  5. after BOTH questions BOTH rows, the sub-account's and the primary's, are what they were
#     before the first.
# WHO DECIDES FOR THE PRIMARY is asked for when the question of 4 is put, after 3: a primary
# that came to be held while the sub-account's decider was asked has the accounts service
# decide for it, which says no. And the primary's row of 5 is the whole of it that counts for
# authority, the hold too: a primary that came to be held while its own decider was asked is
# refused by 5 alone. The accounts service alone sends the hold; code that holds the privilege
# sends as any account, as the accounts service too, and so can have it come at either place.
# That is of an action of a transaction alone: what the primary has transact run as the
# sub-account, and a question that runs nothing, are the sub-account's own, and nobody is asked
# about the primary there.
SUB, PRIMARY = "alice+2", "carol"
# A sub-account that has a row, of a name nobody registered: its primary has none
ORPHAN = "dave+2"
NO_ROW = "account <sender> does not exist"
HELD_NO = "<sender> is held: nothing can be done as it until the hold is released"
NOT_AUTHORIZED = "Authorization for <sender> -> <action> failed"
CHANGED = "subaccount authority changed"
NOT_BY_A_WALK = "runAs: caller is not authorized"
NOT_FOR_ONE_THAT_ACTS = ("a sub-account that acts as its primary cannot call accounts or a "
                         "service that can act as any account")
BY_NAME = ["accounts"]
# The services of the cases whose code holds the privilege. `who-priv` runs the code of
# "another service" and was given the flag: the flag is what differs. `staged-tx` is on the
# chains of `byAuthService` alone.
PRIVILEGED = ["cpu-limit", "db", "producers", "root", "setcode", "staged-tx", "transact",
              "who-priv"]
ELSEWHERE = "another service"


def under_the_floor(to):
    """Whether no action of this service is run as the primary account of a sub-account
    that sends it."""
    return to in BY_NAME or to in PRIVILEGED


# The primary account of the sender
LIVE, PRIMARY_HELD, PRIMARY_NO_ROW = "has a row", "is held", "has no row"
NO_CALLBACK_AS = {"objective": "Objective callbacks must have 'transact' as sender",
                  "subjective": "Subjective callbacks must not have a sender"}

# What the sender's auth service does when it is asked
YES, NO, YES_MOVED = "says yes", "says no", "says yes, having moved the number of the account"
# (who it is asked about is the account that sent, and the action is the one that was sent,
# whatever account the action is then run as: an auth service that looks says yes to that
# alone)
YES_TO_THIS = "says yes where it is asked about the sender and the action sent, and no else"
# (an auth service moves the number of an account it is the auth service of: here it is the
# primary's too)
YES_MOVED_PRIMARY = "says yes, having moved the number of the primary account"
# (code that holds the privilege sends as any account: this one has the accounts service
# hold the sender's primary account, `freeze`, which that service alone sends)
YES_HELD_PRIMARY = "says yes, having had the accounts service hold the primary account"

# What who decides for the primary account answers when it is asked whether the primary's own
# word is enough for the action
ENOUGH, NOT_ENOUGH = "is enough", "is not enough"
# (a service moves the number of an account it is the auth service of: for the first it is
# the sub-account's auth service too)
ENOUGH_MOVED = "is enough, said having moved the number of the sub-account"
ENOUGH_MOVED_PRIMARY = "is enough, said having moved the number of the primary account"
# (and one that holds the privilege has the accounts service hold the primary, as above: the
# hold moves no number, so the sub-account's row is as it was)
ENOUGH_HELD_PRIMARY = "is enough, said having had the accounts service hold the primary account"
OWN_WORDS = [ENOUGH, NOT_ENOUGH, ENOUGH_MOVED, ENOUGH_MOVED_PRIMARY, ENOUGH_HELD_PRIMARY]
NOT_ITS_OWN_WORD = "the primary's auth service does not let a sub-account do this as the primary"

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


def sent(way, sender, row, state, decider, primary=LIVE, to=ELSEWHERE, own=ENOUGH):
    """What becomes of an action of the service `to` that is sent this way as `sender`, whose
    row (if it has one) has this `state`, whose auth service does this when it is asked, whose
    primary account is this and has an auth service that says this (`own`) of the primary's
    own word: ("runs", the account it is run as), ("asked",) where the question is all there
    is and the answer is yes, or ("refused", words)."""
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
        # The action is the sub-account's own, whatever bit 1 says.
        assert sub and primary == LIVE
        return ("refused", NOT_BY_A_WALK) if state & HELD else ("runs", sender)
    acts = sub and state & ACTS_AS_PRIMARY != 0 and way != ASKED_FIRST
    if acts:
        # Before anybody is asked
        if primary != LIVE:
            return ("refused", NOT_AVAILABLE)
        if under_the_floor(to):
            return ("refused", NOT_FOR_ONE_THAT_ACTS)
    if state & HELD:
        return ("refused", HELD_NO)
    if decider == NO:
        return ("refused", NOT_AUTHORIZED)
    # (YES_TO_THIS is a yes: the sender and the action sent are what it is asked about)
    if way == ASKED_FIRST:
        # A question, and of the sub-account: nothing is run, as anybody
        assert decider == YES
        return ("asked",)
    # (a hold of the primary that comes while somebody is asked: stated for a sub-account
    # that acts as it, the one whose action the primary's hold stops)
    assert acts or (decider != YES_HELD_PRIMARY and own != ENOUGH_HELD_PRIMARY)
    if decider == YES_HELD_PRIMARY:
        # Who decides for the primary is asked for after the sub-account's decider answered:
        # it is the accounts service now, which says no, whatever the primary's auth service
        # would say
        return ("refused", NOT_ITS_OWN_WORD)
    if acts and own == NOT_ENOUGH:
        # Asked after the sub-account's decider, and before either row is read again
        return ("refused", NOT_ITS_OWN_WORD)
    if decider == YES_MOVED and sub:
        return ("refused", CHANGED)
    if decider == YES_MOVED_PRIMARY and acts:
        return ("refused", CHANGED)
    if acts and own in (ENOUGH_MOVED, ENOUGH_MOVED_PRIMARY):
        # Either row, whichever of the two services changed it. (A move of the primary's
        # number is a change of both: it takes the bit from the sub-account, whose number
        # moves with it: `family_moved`.)
        return ("refused", CHANGED)
    if own == ENOUGH_HELD_PRIMARY:
        # The primary's row alone: a hold moves no number and takes no bit, so the
        # sub-account's row is what it was
        return ("refused", CHANGED)
    return ("runs", sender.split("+")[0] if acts else sender)


# WHAT THE AUTH SERVICES OF THE TREE SAY OF THEIR ACCOUNT'S OWN WORD. The rule above takes the
# answer of who decides for the primary as it comes. These cases state that answer for a
# primary account under each auth service, and what follows from it for an action its
# sub-account sends. The answers are STATED here, not worked out: what an account's own word
# is enough for is each auth service's own rule, written in that service and in no other
# place. A test that reads a case holds the service to the stated answer and the transaction
# to what follows.
# (names of eight characters and more: auth-sig makes no account of a shorter name for
# whoever asks)
THE_PRIMARY, ITS_SUB = "keyholder", "keyholder+2"
U_ANY, U_SIG, U_SIG_PAUSED = "auth-any", "auth-sig", "auth-sig, paused"
U_DELG, U_NONE, U_MULTI = "auth-delg, of an owner under auth-sig", "auth-none", "auth-multi"
U_DELG_PAUSED = "auth-delg, of an owner under auth-sig that is paused"
UNDER = [U_ANY, U_SIG, U_SIG_PAUSED, U_DELG, U_DELG_PAUSED, U_NONE, U_MULTI]
# What refuses, where an action has more than one refusal waiting for it. This question is
# asked at the root, before the action is run; a check the action makes itself comes when it
# runs.
BY_BOTH = (" Refused by this question, which comes first. The action would refuse too when it "
           "ran: it looks for its sender's keys among the claims of the transaction, and a "
           "sub-account's transaction has none of the primary's (")
BY_THIS_ALONE = " Nothing else would refuse it: this question alone stands in its way."
STAND_IN = (" The sub-account's own auth service is a stand-in of the test that says yes: no "
            "auth service of the tree takes it that a sub-account acts as its primary "
            "(canActAsSys).")
# An action that is run as the primary and refuses ITSELF: the service whose action it is, and
# its words. STATED, as the answers are: they are that service's own.
OWNED = "an account the primary owns, which is under auth-delg"
NOT_COVERED = ("auth-delg", "the owner's authorization does not cover <action>")
BY_AUTH_SERVICE = [
    ("Q01", U_ANY, ELSEWHERE, None, ENOUGH,
     "auth-any asks nothing of anybody."),
    ("Q02", U_SIG, ELSEWHERE, None, ENOUGH,
     "What the active key may do: an action that changes nothing of who controls the "
     "account, of an account that is not paused or frozen."),
    ("Q03", U_SIG, "auth-sig", "setActive", NOT_ENOUGH,
     "The active key is changed by the owner key alone." + BY_BOTH
     + "this action requires the owner key)."),
    ("Q04", U_SIG, "auth-sig", "requestOwnerChange", NOT_ENOUGH,
     "The owner key is changed by the owner key alone." + BY_BOTH
     + "this action requires the owner key)."),
    ("Q05", U_SIG_PAUSED, ELSEWHERE, None, NOT_ENOUGH,
     "The account's owner key paused it: nothing is done as it while the pause lasts, an "
     "action that changes nothing of who controls it either. A pause moves the account's "
     "number, and so takes the bit from every sub-account that has it (`familyMoves`); and "
     "while it lasts auth-sig lets no key send setActAs for the account. The bit of this "
     "case is set during the pause by an action that no key sent: where the two stand "
     "together all the same, this question alone refuses."),
    ("Q06", U_DELG, ELSEWHERE, None, ENOUGH,
     "auth-delg has who decides for the owner say what the owner's own word is enough for: "
     "auth-sig, of an owner that is not paused."),
    ("Q07", U_DELG, "auth-delg", "setOwner", NOT_ENOUGH,
     "Who owns the account is not changed by the owner's own word: auth-sig keeps that "
     "action for the owner's owner key. setOwner itself takes its sender's word."
     + BY_THIS_ALONE),
    ("Q08", U_DELG_PAUSED, ELSEWHERE, None, NOT_ENOUGH,
     "The owner's owner key paused the owner: nothing is done as the owner while the pause "
     "lasts, and so nothing as an account it owns. The pause moves the owner's number, not "
     "that of the account it owns, whose sub-account keeps the bit." + BY_THIS_ALONE),
    ("Q09", U_NONE, ELSEWHERE, None, NOT_ENOUGH,
     "auth-none says no to everything: nobody acts for an account under it."
     + BY_THIS_ALONE),
    ("Q10", U_MULTI, ELSEWHERE, None, ENOUGH,
     "What the approvals of a send may do."),
    ("Q11", U_MULTI, "auth-multi", "setRecord", NOT_ENOUGH,
     "The members of the account and the numbers of approvals it needs are changed by its "
     "control rule alone." + BY_BOTH
     + "changing who controls the account needs its control rule)."),
    ("Q12", U_MULTI, "auth-multi", "setDefiner", NOT_ENOUGH,
     "Who defines the members of the account is changed by its control rule alone." + BY_BOTH
     + "changing who controls the account needs its control rule)."),
    ("Q13", U_MULTI, "auth-multi", "inviteMembers", NOT_ENOUGH,
     "Who is invited to be a member is said by the account's control rule alone." + BY_BOTH
     + "changing who controls the account needs its control rule)."),
    ("Q14", U_SIG, "staged-tx", "propose", ENOUGH,
     "THE ROAD ROUND THE FLOOR, refused at its first step. The action proposes a staged "
     "transaction of one action, the primary's own setcode.setCode for the primary, to be run "
     "as soon as it is accepted. staged-tx takes its sender's word as the acceptance of the "
     "account it is run as and then runs the staged action as the primary; auth-sig says that "
     "the primary's own word is enough for propose and for setCode, neither of which it "
     "keeps for the owner key; and code that runs as the primary names another auth service "
     "for it with nobody asked. So the action is refused before anybody is asked: the code "
     "of staged-tx holds the privilege."),
    ("Q15", U_SIG, "setcode", "setCode", ENOUGH,
     "NO CODE FOR THE PRIMARY. A sub-account that acts as its primary can never give the "
     "primary code: every action of a service that holds the privilege is refused, and "
     "setcode holds it. The action is setCode for the primary itself, which setcode takes "
     "from an account for its own code; auth-sig keeps it for no key, and says that the "
     "primary's own word is enough for it. The refusal is this one, before anybody is asked, "
     "and not one of setcode's own: nothing else stands in the way."),
    ("Q16", U_SIG, "setcode", "authCode", ENOUGH,
     "NOR THE PRIMARY'S CONSENT TO CODE. authCode is an account's consent that another "
     "sender gives it the code of one hash in the same transaction (a deploy through the "
     "file store asks for it). Sent by the sub-account it would be the primary's consent, "
     "and the next action of the transaction, of any sender, would give the primary that "
     "code. Refused the same way, and the transaction with it."),
    ("Q17", U_SIG, "auth-delg", "actAs", ENOUGH,
     "THE ONE THING THE PRIMARY'S ACTIVE KEY REACHES AND ITS SUB-ACCOUNT DOES NOT: "
     + OWNED + ". The action is actAs for that account, of one action of another service. "
     "auth-sig keeps actAs for no key and says that the primary's own word is enough for it, "
     "so the action is run as the primary, the owner. It is refused by the action itself: "
     "actAs asks who decides for the owner whether the KEYS OF THE TRANSACTION cover the "
     "action it is to send (checkAuthSys, with the claims of the transaction), and a "
     "sub-account's transaction has none of the primary's. THE REFUSAL RESTS ON THAT ONE "
     "CALL. A road for an owner that has no keys (a shared account), built on the sender's "
     "word in its place, would open every account the primary owns to the sub-account, the "
     "actions that change who controls those accounts too: auth-delg decides for an owned "
     "account, and runs what it sends with nobody else asked. Sent by the primary itself, "
     "with its key, the same action is run.", NOT_COVERED),
    # EVERY ACTION OF ITS OWN THAT AUTH-SIG KEEPS FOR THE OWNER KEY, sent as the primary by
    # its sub-account: with Q03 and Q04 the eight of them. setKeys first: it asks for no key.
    ("Q18", U_DELG, "auth-sig", "setKeys", NOT_ENOUGH,
     "setKeys writes the keys auth-sig keeps for an account that is under ANOTHER auth "
     "service: the ones the account has from the moment it takes auth-sig. It takes its "
     "sender's word and asks for no key. The primary here is under auth-delg, so the "
     "question goes to who decides for its owner, and auth-sig keeps setKeys for the owner "
     "key. Sent as the primary by its sub-account it would give the primary keys of the "
     "sub-account's choosing, to count when the primary takes auth-sig." + BY_THIS_ALONE),
    ("Q19", U_SIG, "auth-sig", "setKeys", NOT_ENOUGH,
     "The same action for a primary that is under auth-sig. Refused by this question, which "
     "comes first. The action would refuse too when it ran, and for no key: an account that "
     "is under auth-sig does not write its keys by setKeys (account already uses auth-sig: "
     "use setActive or requestOwnerChange)."),
    ("Q20", U_SIG, "auth-sig", "pause", NOT_ENOUGH,
     "The owner key pauses the account: nothing is done as it while the pause lasts."
     + BY_BOTH + "this action requires the owner key)."),
    ("Q21", U_SIG, "auth-sig", "freeze", NOT_ENOUGH,
     "An owner key freezes the account, the one in force or one it replaced." + BY_BOTH
     + "this action requires an owner key)."),
    ("Q22", U_SIG, "auth-sig", "proposeRecovery", NOT_ENOUGH,
     "An owner key of a frozen account names the keys its recovery partner is to put in "
     "place." + BY_BOTH + "this action requires an owner key)."),
    ("Q23", U_SIG, "auth-sig", "requestPartnerChange", NOT_ENOUGH,
     "Who may recover the account is changed by the owner key alone." + BY_BOTH
     + "this action requires the owner key)."),
    ("Q24", U_SIG, "auth-sig", "requestDelays", NOT_ENOUGH,
     "How long a pause and a freeze window last is changed by the owner key alone."
     + BY_BOTH + "this action requires the owner key)."),
    # THE RECORD ANOTHER AUTH SERVICE WILL GO BY (gofractally/psibase#3661). An action by
    # which an auth service takes or replaces, on the sender's word alone, the record it will
    # go by for an account that is not under it, is a control action in the list of every
    # other auth service that keeps one. Sent as the primary by its sub-account, each is
    # refused by the question. Every such name of the two lists has its case here. The twin
    # of Q18 first
    ("Q25", U_MULTI, "auth-sig", "setKeys", NOT_ENOUGH,
     "The twin of Q18 for a primary that is a shared account. setKeys takes its sender's "
     "word and asks for no key, and this primary is not under auth-sig: the action would "
     "write the keys the account has from the moment it takes auth-sig. auth-multi keeps "
     "it for the approvals of a change of control." + BY_THIS_ALONE),
    ("Q26", U_SIG, "auth-multi", "setRecord", NOT_ENOUGH,
     "setRecord writes the members auth-multi keeps for an account that is under another "
     "auth service: the ones it has from the moment it takes auth-multi. auth-multi asks "
     "for its control rule only where the record is in force, so for this primary it would "
     "take its sender's word. auth-sig keeps the action for the owner key." + BY_THIS_ALONE),
    ("Q27", U_SIG, "auth-multi", "setDefiner", NOT_ENOUGH,
     "setDefiner names who answers the members of the account, for a record that is there; "
     "where that record is not in force auth-multi takes its sender's word for it. auth-sig "
     "keeps the action for the owner key. Refused by this question, which comes first; this "
     "primary has no record at auth-multi, so the action would refuse too when it ran "
     "(account has no record in auth-multi)."),
    ("Q28", U_SIG, "auth-dyn", "set_mgmt", NOT_ENOUGH,
     "set_mgmt names the manager auth-dyn keeps for an account: the first by the account's "
     "own word, every later one by the manager alone, so whoever writes first holds it. "
     "auth-sig keeps the action for the owner key. Nothing else would refuse it, for a "
     "manager that says it has a policy for the account."),
    ("Q29", U_MULTI, "auth-dyn", "set_mgmt", NOT_ENOUGH,
     "The same for a primary that is a shared account: auth-multi keeps the action for the "
     "approvals of a change of control."),
    ("Q30", U_SIG, "auth-delg", "setOwner", NOT_ENOUGH,
     "setOwner names the owner auth-delg keeps for an account, on its sender's word. "
     "auth-sig keeps the action for the owner key. (Q07 puts the same question to auth-sig "
     "about an account that is owned already.)" + BY_THIS_ALONE),
    ("Q31", U_MULTI, "auth-delg", "setOwner", NOT_ENOUGH,
     "The same for a primary that is a shared account: auth-multi keeps the action for the "
     "approvals of a change of control." + BY_THIS_ALONE),
]


# WHO SETS THE BIT. accounts.setActAs says who may act as the account, and that is a change of
# who controls it. Each auth service of the tree that keeps for its account's control what
# changes who controls the account has the action among those: under auth-sig the owner key
# sends it and the active key does not, and a staged transaction that the account accepted
# does not run it (the account's own word is not enough for it); under auth-multi it needs
# the approvals of a change of control, not those of a send. To clear the bit is the same
# action and needs the same. STATED, as the answers above are: each list is that service's
# own, written in that service and in no other place.
BY_ACTIVE, BY_OWNER = "the active key signs", "the owner key signs"
BY_STAGED = ("the active key signs the proposal of a staged transaction of it, to be run when "
             "it is accepted")
BY_SEND = "as many member keys sign as a send needs"
BY_CONTROL = "as many member keys sign as a change of control needs"
SETTER = "principal"
TAKEN, STAYS_STAGED = "taken", "staged, and not run"
# What staged-tx says to whoever has it run a staged transaction that the account's own word
# is not enough for (its `execute`, which anybody may send). STATED: the words are its own.
EXECUTE_REFUSED = "Authorization for <sender> failed"
WHO_SETS = [
    ("K01", U_SIG, BY_ACTIVE, NOT_AUTHORIZED),
    ("K02", U_SIG, BY_OWNER, TAKEN),
    ("K03", U_SIG, BY_STAGED, STAYS_STAGED),
    ("K04", U_MULTI, BY_SEND, NOT_AUTHORIZED),
    ("K05", U_MULTI, BY_CONTROL, TAKEN),
]

# THE OWNER'S ENTRY IS NO WAY ROUND WHAT THE ACTION ASKS BY ITSELF. An account may have an
# owner: a key the accounts service keeps for it. The owner's entry (transact.asOwner) runs
# an action as the account on that key's word. For it transact asks the accounts service
# whether the transaction carries the owner's claim (ownerAuth) and asks NO auth service, so
# no list of control actions binds it: the key of K02 is not needed, and the account's auth
# service is not asked at all. THE ENTRY STANDS IN THE PLACE OF THE AUTH SERVICE'S WORD FOR
# THE TRANSACTION'S ACTION, and of nothing else: the action it runs is the account's own and
# asks what it asks whoever sent it. So setActAs sent through the entry of a primary account
# is that primary's setActAs (`set_act_as`, with the primary as its sender), and the
# sub-account's auth service is asked whether it takes it, as ever: without its yes the
# owner gives the bit no more than the primary's own keys do.
BY_OWNERS_ENTRY = ("the key the accounts service keeps as the account's owner signs, alone, "
                   "and the action is sent through the owner's entry (transact's asOwner)")
# (case, what the sub-account's auth service does with canActAsSys)
OWNER_SETS = [
    ("O01", TAKES),
    ("O02", TAKES_NOT),
    ("O03", NO_SUCH_ACTION),
]

# WHO WRITES THE RECORD ANOTHER AUTH SERVICE WILL GO BY (gofractally/psibase#3661). An auth
# service keeps a record for an account that is not under it: the keys auth-sig will go by,
# the members auth-multi will go by, the manager auth-dyn will go by, the owner auth-delg
# will go by. THE RULE: an action by which an auth service takes or replaces, on the
# sender's word alone, the record it will go by for an account that is not under it, is a
# control action in every other auth service's list. An action that asks a key of the record
# already in wait is not. So the account's ordinary word (the active key under auth-sig, the
# approvals of a send of a shared account, a sub-account let act as either) does not write
# who has the account from the moment it is moved there by a setAuthServ that does not
# write the record in the same transaction. STATED, as the answers above are: each list is
# that service's own, written in that service and in no other place. (A list goes by service
# and action and does not read whose record an action writes: who is another account's
# definer or manager needs its own control for setDefiner or set_mgmt too.) The names each
# service keeps for control that are actions of ANOTHER auth service:
KEPT_FOR_CONTROL = {
    U_SIG: [("auth-multi", "setRecord"), ("auth-multi", "setDefiner"),
            ("auth-dyn", "set_mgmt"), ("auth-delg", "setOwner")],
    U_MULTI: [("auth-sig", "setKeys"), ("auth-dyn", "set_mgmt"), ("auth-delg", "setOwner")],
}
# How an account's ordinary word is sent under each, and how its control
ORDINARY = {U_SIG: BY_ACTIVE, U_MULTI: BY_SEND}
BY_ITS_CONTROL = {U_SIG: BY_OWNER, U_MULTI: BY_CONTROL}
# (case, the auth service the account is under, the service and the action, how it is sent)
IN_WAIT = [
    # The twin of Q18 by the keys: setKeys as a shared account
    ("G01", U_MULTI, "auth-sig", "setKeys", BY_SEND),
    ("G02", U_MULTI, "auth-sig", "setKeys", BY_CONTROL),
    # The mirror: the members, and who answers them, of an account under auth-sig
    ("G03", U_SIG, "auth-multi", "setRecord", BY_ACTIVE),
    ("G04", U_SIG, "auth-multi", "setRecord", BY_OWNER),
    ("G05", U_SIG, "auth-multi", "setDefiner", BY_ACTIVE),
    ("G06", U_SIG, "auth-multi", "setDefiner", BY_OWNER),
    # The first manager, under each
    ("G07", U_SIG, "auth-dyn", "set_mgmt", BY_ACTIVE),
    ("G08", U_SIG, "auth-dyn", "set_mgmt", BY_OWNER),
    ("G09", U_MULTI, "auth-dyn", "set_mgmt", BY_SEND),
    ("G10", U_MULTI, "auth-dyn", "set_mgmt", BY_CONTROL),
    # The owner, which both lists had before the rule was said
    ("G11", U_SIG, "auth-delg", "setOwner", BY_ACTIVE),
    ("G12", U_SIG, "auth-delg", "setOwner", BY_OWNER),
    ("G13", U_MULTI, "auth-delg", "setOwner", BY_SEND),
    ("G14", U_MULTI, "auth-delg", "setOwner", BY_CONTROL),
]


def in_wait(under, to, action, by):
    """What an action of another auth service comes to, sent by an account under `under`
    in the way `by`: ("refused", words) or ("taken",)."""
    assert by in (ORDINARY[under], BY_ITS_CONTROL[under])
    if by == ORDINARY[under] and (to, action) in KEPT_FOR_CONTROL[under]:
        return ("refused", NOT_AUTHORIZED)
    return ("taken",)


# WHY SEVEN ACTIONS OF AUTH-SIG ARE ON NO OTHER SERVICE'S LIST: the rule's second sentence.
# Besides setKeys, seven actions of auth-sig change the sender's own record, and none of
# them asks that the sender is under auth-sig: an account that is under another auth service
# changes the record that waits for it there. But each asks an owner key of THAT RECORD
# among the claims of its transaction (the owner key; pause, freeze and proposeRecovery a
# replaced owner key too). So the account's ordinary word under its present auth service
# does not send them, whatever that service's list says, and auth-sig refuses in its own
# words. With setKeys kept for control a record in wait is made by the account's control,
# and from then on its own owner key guards it: with a claim of that key beside the
# approvals of a send, the same action is past that check. STATED: the words are auth-sig's
# own.
NEEDS_THE_OWNER_KEY = "this action requires the owner key"
NEEDS_AN_OWNER_KEY = "this action requires an owner key"
NOT_FROZEN = "account is not frozen"
# (case, the action, what auth-sig refuses it with where no claim is of the record's owner
# key, what it comes to where one is)
OWN_RECORD_IN_WAIT = [
    ("J01", "setActive", NEEDS_THE_OWNER_KEY, TAKEN),
    ("J02", "requestOwnerChange", NEEDS_THE_OWNER_KEY, TAKEN),
    ("J03", "requestPartnerChange", NEEDS_THE_OWNER_KEY, TAKEN),
    ("J04", "requestDelays", NEEDS_THE_OWNER_KEY, TAKEN),
    ("J05", "pause", NEEDS_THE_OWNER_KEY, TAKEN),
    ("J06", "freeze", NEEDS_AN_OWNER_KEY, TAKEN),
    # (recovery is proposed for a record that is frozen, and this one is not: the key is
    # counted first, and with it the action refuses for the state)
    ("J07", "proposeRecovery", NEEDS_AN_OWNER_KEY, NOT_FROZEN),
]

# A LIST GOES BY SERVICE AND ACTION: IT READS NEITHER WHOSE RECORD AN ACTION WRITES NOR AS
# WHOM THE ACTION IS SENT. An auth service answers by its list wherever it is asked about
# its account, and it is asked about actions that are sent as ANOTHER account on four roads:
# (a) a shared account's own transaction is signed with its members' keys, and auth-multi
#     puts the shared account's action to the auth service of each member that is an
#     account, one key at a time: a member under auth-sig counts only by its owner key for
#     an action of auth-sig's list. The shared account's own setRecord and setDefiner are on
#     that list by the rule above; its inviteMembers is not, and still takes the member's
#     active key;
# (b) a member so asked that is itself a shared account answers by its own list: with the
#     number of a change of control, which one key never meets where it is two or more;
# (c) an account under auth-delg is its owner's: what is sent as the owned account is put
#     to the owner's auth service;
# (d) what is sent as an account under the producers service is put to each producer's auth
#     service.
# And an account sends such an action as itself for ANOTHER account's record: set_mgmt as an
# account's manager (auth-dyn), setDefiner as its definer (auth-multi). On every one of
# these the names of a list are kept for control as on the account's own road, by the same
# answer (`in_wait`, which reads the auth service of the account that is ASKED, the service
# and the action, and nothing else). Taken as built: the older names of the lists
# (setAuthServ) already went so. STATED, as the lists are. Three of these have a case, each
# with an account under auth-sig that has an owner key and another key as its active key:
A_MEMBER = ("a shared account whose one member is the account, in a transaction of its own "
            "signed with the member's key")
AN_OWNED = ("an account under auth-delg whose owner is the account, in a transaction of its "
            "own signed with the owner's key")
A_MANAGER = ("the account itself, for another account, which is under auth-dyn and has it as "
             "its manager")
# (case, the road, the account the action is sent as, the account whose record the action
# writes, the service and the action)
FOR_ANOTHER = [
    ("Y01", A_MEMBER, "team", "team", "auth-multi", "setRecord"),
    ("Y02", AN_OWNED, "ownedone", "ownedone", "auth-dyn", "set_mgmt"),
    ("Y03", A_MANAGER, SETTER, "tendedone", "auth-dyn", "set_mgmt"),
]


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
    # The bit of an account that is held: cleared, not set, and left where it is as asked
    ("H06", 7, ACTS_AS_PRIMARY | HELD, "actAsItself"),
    ("H07", 7, HELD, "actAsPrimary"),
    ("H08", 7, ACTS_AS_PRIMARY | HELD, "actAsPrimary"),
    # ... and at the end of the number: not set; taken back all the same, and the number left
    # (E11); and left where it is as asked
    ("E10", END, 0, "actAsPrimary"),
    ("E11", END, ACTS_AS_PRIMARY, "actAsItself"),
    ("E12", END, ACTS_AS_PRIMARY, "actAsPrimary"),
    # (a held account's bit, at the end of its number, is taken back as well)
    ("E13", END, ACTS_AS_PRIMARY | HELD, "actAsItself"),
]

# (case, the low byte of the account that moves (0: the primary), the move, and the rows
# before it: the low byte of each account's number to its `authSequence` and `state`)
SOME = {0: (7, 0), 1: (3, ACTS_AS_PRIMARY), 2: (4, 0), 255: (5, ACTS_AS_PRIMARY | HELD)}
TWO = {0: (7, 0), 1: (3, ACTS_AS_PRIMARY), 2: (4, ACTS_AS_PRIMARY)}
FAMILY_MOVES = [
    # Every move of the primary's own number takes the bit from each sub-account that has it:
    # the first and the last of them by number, a held one too; one that has not the bit is
    # not written
    ("V01", 0, "setAuthServ", SOME),
    ("V02", 0, "incAuthSeq", SOME),
    ("V03", 0, "signOut", SOME),
    ("V04", 0, "firstCode", SOME),
    ("V05", 0, "otherCode", SOME),
    # ... of a primary that is held too (its auth service moves its number all the same)
    ("V06", 0, "incAuthSeq", {0: (7, HELD), 1: (3, ACTS_AS_PRIMARY)}),
    # A move that leaves the primary's number leaves its sub-accounts
    ("V07", 0, "sameCode", SOME),
    ("V08", 0, "incAuthSeqOther", SOME),
    ("V09", 0, "freeze", SOME),
    ("V10", 0, "setAuthServNoRow", SOME),
    # No sub-account has the bit, and none is written; a primary that has no sub-account
    ("V11", 0, "setAuthServ", {0: (7, 0), 1: (3, 0), 2: (4, HELD)}),
    ("V12", 0, "signOut", {0: (7, 0)}),
    # At the end of the PRIMARY's number the move is refused whole (the bit of its sub-account
    # stays, as the primary's number does)
    ("V13", 0, "setAuthServ", {0: (END, 0), 1: (3, ACTS_AS_PRIMARY)}),
    # A PRIMARY IS NEVER LOCKED BY A SUB-ACCOUNT'S ROW: the number of a sub-account that has
    # the bit, at its end, does not refuse the primary's move. Its bit is cleared, its number
    # is left and it is not told; the other sub-account loses the bit with its number
    ("V14", 0, "incAuthSeq", {0: (7, 0), 1: (3, ACTS_AS_PRIMARY), 2: (END, ACTS_AS_PRIMARY)}),
    # ... and a sub-account that has not the bit is not written, whatever its number
    ("V15", 0, "incAuthSeq", {0: (7, 0), 1: (END, 0), 2: (3, ACTS_AS_PRIMARY)}),
    # A sub-account's own move ends nothing of the others: one that keeps its bit, one that
    # loses it, and the primary's taking of one sub-account's bit
    ("V16", 1, "signOut", TWO),
    ("V17", 1, "setAuthServ", TWO),
    ("V18", 1, "actAsItself", TWO),
    # V14 again by the primary's other moves: every sub-account that has the bit at the end
    # of its number, the last by number and a held one among them
    ("V19", 0, "setAuthServ", {0: (7, 0), 1: (END, ACTS_AS_PRIMARY),
                               255: (END, ACTS_AS_PRIMARY | HELD)}),
    ("V20", 0, "signOut", {0: (7, 0), 2: (END, ACTS_AS_PRIMARY)}),
    ("V21", 0, "firstCode", {0: (7, 0), 2: (END, ACTS_AS_PRIMARY), 3: (4, ACTS_AS_PRIMARY)}),
]

# (case, who sends, the account named, whether it is to act as its primary, the auth service
# and number named, the `state` of the sub-account's row and of its primary's before, what
# the sub-account's auth service does with `canActAsSys`). The sub-account's number is 7.
ACTS = [
    ("B01", BY_PRIMARY, A_SUB, 1, THE_ROWS, 0, 0, TAKES),
    # To clear it asks nobody
    ("B02", BY_PRIMARY, A_SUB, 0, THE_ROWS, ACTS_AS_PRIMARY, 0, NO_SUCH_ACTION),
    # Only the primary, and of a sub-account that is there
    ("B03", BY_ANOTHER, A_SUB, 1, THE_ROWS, 0, 0, TAKES),
    ("B04", BY_ITSELF, A_SUB, 1, THE_ROWS, 0, 0, TAKES),
    ("B05", BY_ITSELF, A_SUB, 0, THE_ROWS, ACTS_AS_PRIMARY, 0, TAKES),
    ("B06", BY_PRIMARY, A_PRIMARY, 1, THE_ROWS, 0, 0, TAKES),
    ("B07", BY_PRIMARY, A_SUB_NO_ROW, 1, THE_ROWS, 0, 0, TAKES),
    ("B08", BY_PRIMARY, A_SUB_NO_PRIMARY, 1, THE_ROWS, 0, 0, TAKES),
    # The account the primary named is the one the row is of, TO SET the bit (B09, B10), and
    # where it is set already (B12). TO CLEAR IT needs no name that fits: the bit is taken
    # back from whatever account the sub-account is now (B11)
    ("B09", BY_PRIMARY, A_SUB, 1, OTHER_AUTH, 0, 0, TAKES),
    ("B10", BY_PRIMARY, A_SUB, 1, OTHER_NUMBER, 0, 0, TAKES),
    ("B11", BY_PRIMARY, A_SUB, 0, OTHER_NUMBER, ACTS_AS_PRIMARY, 0, TAKES),
    ("B12", BY_PRIMARY, A_SUB, 1, OTHER_NUMBER, ACTS_AS_PRIMARY, 0, TAKES),
    # Neither account is held, to set it; to clear it both may be
    ("B13", BY_PRIMARY, A_SUB, 1, THE_ROWS, HELD, 0, TAKES),
    ("B14", BY_PRIMARY, A_SUB, 1, THE_ROWS, 0, HELD, TAKES),
    ("B15", BY_PRIMARY, A_SUB, 0, THE_ROWS, ACTS_AS_PRIMARY | HELD, HELD, TAKES),
    # The auth service is asked, and only its `true` is a yes
    ("B16", BY_PRIMARY, A_SUB, 1, THE_ROWS, 0, 0, TAKES_NOT),
    ("B17", BY_PRIMARY, A_SUB, 1, THE_ROWS, 0, 0, NO_SUCH_ACTION),
    ("B18", BY_PRIMARY, A_SUB, 1, THE_ROWS, 0, 0, TAKES_HAVING_MOVED),
    # ... after everything else, and not where the bit is as asked already
    ("B19", BY_PRIMARY, A_SUB, 1, THE_ROWS, ACTS_AS_PRIMARY, 0, TAKES_NOT),
    ("B20", BY_PRIMARY, A_SUB, 1, THE_ROWS, HELD, HELD, TAKES_NOT),
    # To clear it, with another auth service named; of a held sub-account of a held primary,
    # with another number named; and where it is clear already, which writes nothing
    ("B21", BY_PRIMARY, A_SUB, 0, OTHER_AUTH, ACTS_AS_PRIMARY, 0, TAKES),
    ("B22", BY_PRIMARY, A_SUB, 0, OTHER_NUMBER, ACTS_AS_PRIMARY | HELD, HELD, TAKES_NOT),
    ("B23", BY_PRIMARY, A_SUB, 0, OTHER_NUMBER, 0, 0, TAKES),
    # ... and nobody but the primary clears it by naming something else
    ("B24", BY_ANOTHER, A_SUB, 0, OTHER_NUMBER, ACTS_AS_PRIMARY, 0, TAKES),
    # A WORD TO CLEAR THAT LAY UNSENT TAKES A BIT THE PRIMARY GAVE AFTER IT. What is so, and
    # meant: to clear looks at neither name, so that the primary takes its name back from
    # whatever account the sub-account is now, and an old word of the primary to clear is
    # such a word still. Whoever has it run then (anybody may, for an approved proposal of a
    # shared account and for an accepted staged transaction) ends a bit given later
    ("B25", BY_PRIMARY, A_SUB, 0, THE_ROWS_BEFORE, ACTS_AS_PRIMARY, 0, TAKES),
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
# row, what the sender's auth service does when it is asked; and, where they are not a primary
# that has a row and another service, what the sender's primary is and whose action it is)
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
    # A sub-account that acts as its primary: run as the primary, at any place in a
    # transaction and in a sequenced one
    ("P01", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES),
    ("P02", SECOND, SUB, 1, ACTS_AS_PRIMARY, YES),
    ("P03", SEQUENCED, SUB, 1, ACTS_AS_PRIMARY, YES),
    # ... where who decides for the sub-account says yes
    ("P04", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, NO),
    ("P05", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY | HELD, YES),
    # ... and the primary has a row and is not held, which is settled before anybody is asked
    ("P06", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, PRIMARY_HELD),
    ("P07", IN_A_TRANSACTION, ORPHAN, 1, ACTS_AS_PRIMARY, YES, PRIMARY_NO_ROW),
    ("P08", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, NO, PRIMARY_HELD),
    ("P09", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY | HELD, YES, PRIMARY_HELD),
    # Neither account is another than it was when the question was asked
    ("P10", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES_MOVED),
    ("P11", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES_MOVED_PRIMARY),
    # ... and the primary's row is read for a sub-account that acts as it, and no other
    ("P12", IN_A_TRANSACTION, SUB, 1, 0, YES_MOVED_PRIMARY),
    # By its primary account, and asked about: the sub-account's own
    ("P13", BY_ITS_PRIMARY, SUB, 1, ACTS_AS_PRIMARY, NO),
    ("P14", ASKED_FIRST, SUB, 1, ACTS_AS_PRIMARY, YES),
    # No action of the accounts service, and none of a service that can itself act as another
    # account, is run as the primary this way, whatever the sub-account's decider would say
    ("X01", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "accounts"),
    ("X02", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "setcode"),
    ("X03", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "transact"),
    ("X04", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, NO, LIVE, "accounts"),
    ("X05", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, PRIMARY_HELD, "accounts"),
    # ... which is of the action run as the primary alone: the sub-account's own is run
    ("X06", IN_A_TRANSACTION, SUB, 1, 0, YES, LIVE, "accounts"),
    ("X07", BY_ITS_PRIMARY, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "accounts"),
    # The privilege is what is looked at, whatever the service: the code of "another service"
    # is not reached where its account holds the flag (P01: where it does not), and every
    # other service of the chain that holds it is not reached
    ("X08", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "who-priv"),
    ("X09", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "db"),
    ("X10", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "producers"),
    ("X11", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "cpu-limit"),
    ("X12", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "root"),
    # ... by an action that would be run as the primary: the sub-account's own reaches it
    ("X13", IN_A_TRANSACTION, SUB, 1, 0, YES, LIVE, "who-priv"),
    # An action is run as the primary only where who decides for the primary says that the
    # primary's own word is enough for it: at any place in a transaction and in a sequenced one
    ("W01", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, ELSEWHERE, NOT_ENOUGH),
    ("W02", SECOND, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, ELSEWHERE, NOT_ENOUGH),
    ("W03", SEQUENCED, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, ELSEWHERE, NOT_ENOUGH),
    # ... which is asked last: after the primary's hold, the services nobody is asked about
    # and who decides for the sub-account
    ("W04", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, PRIMARY_HELD, ELSEWHERE, NOT_ENOUGH),
    ("W05", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, "accounts", NOT_ENOUGH),
    ("W06", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, NO, LIVE, ELSEWHERE, NOT_ENOUGH),
    # Neither account is another after both questions than it was before the first
    ("W07", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, ELSEWHERE, ENOUGH_MOVED),
    ("W08", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, ELSEWHERE,
     ENOUGH_MOVED_PRIMARY),
    # A HOLD OF THE PRIMARY THAT COMES WHILE SOMEBODY IS ASKED stops the action, at either
    # place. While the primary's own decider is asked: the sub-account's row is as it was,
    # and the second reading of the PRIMARY's row is all that refuses. While the
    # sub-account's decider is asked: who decides for the primary is asked for after that,
    # and is the accounts service, which says no; the primary's auth service, which would
    # say yes, is not asked. THE TWO CASES HOLD THE TWO LINES AS A PAIR, neither alone:
    # were who decides for the primary not asked for (its row's auth service asked
    # instead), W13's action would be refused all the same, by the second reading, and W13
    # tells the two apart by the words of its refusal alone; that the second reading is
    # there is W12's, where nothing else refuses
    ("W12", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, ELSEWHERE,
     ENOUGH_HELD_PRIMARY),
    ("W13", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES_HELD_PRIMARY, LIVE, ELSEWHERE,
     ENOUGH),
    # The primary's auth service is asked about an action that would be run as the primary,
    # and about no other: not the sub-account's own, by its primary or in a transaction, and
    # not where the question is all there is (so that question is answered yes for a
    # transaction that is refused when it is applied: W01)
    ("W09", IN_A_TRANSACTION, SUB, 1, 0, YES, LIVE, ELSEWHERE, NOT_ENOUGH),
    ("W10", BY_ITS_PRIMARY, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, ELSEWHERE, NOT_ENOUGH),
    ("W11", ASKED_FIRST, SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, ELSEWHERE, NOT_ENOUGH),
    # Who decides for the sender is asked about the sender and the action that was sent: for
    # a sub-account's own action, and for one that is then run as its primary
    ("D01", IN_A_TRANSACTION, SUB, 1, 0, YES_TO_THIS),
    ("D02", IN_A_TRANSACTION, SUB, 1, ACTS_AS_PRIMARY, YES_TO_THIS),
]

# The actions as a caller packs them: the action's number, and its arguments (for
# `setSubName` and `getSub` those of the first case: the sub-account `bob+2`, or its primary,
# and the label `pit`; for `codeChanged` the account `bob+2`; for `setCodeByHash` the account
# `bob+2`, a hash of 32 bytes 11, type 0 and version 1; for `setActAs` the account `bob+2`,
# to act as its primary, the auth service `bob+2` and the number 2; for `canActAsSys`, an
# action of the auth interface, the account `bob+2` and its primary). They are stated, not
# worked out
# here: the numbering of actions and the packing of arguments are the format's, and a test
# that reads the file holds what its own packer makes to them.
CALLS = [
    ("setSubName", 0x6DC71278E9000000, "0c0000000200000000c05d5c0c000000706974"),
    ("getSub", 0x4801E13600000000, "0c0000000000000000c05d5c0c000000706974"),
    ("codeChanged", 0x34A526C000000000, "080200000000c05d5c"),
    ("setCodeByHash", 0x6DD38FD7D9000000, "2a0200000000c05d5c" + "11" * 32 + "0001"),
    ("setActAs", 0x6DBAAADA00000000,
     "190200000000c05d5c01" + "0200000000c05d5c" + "0200000000000000"),
    ("canActAsSys", 0x04845C3FEAEA0000, "100200000000c05d5c" + "0000000000c05d5c"),
]

DEFINITION = (
    "The name a primary account gives one of its sub-accounts: accounts.setSubName(child, "
    "label) writes the label, packed, into `fullName` of the sub-account's row, and keeps one "
    "row for it in the index of labels (table 4 of the service), by which accounts.getSub("
    "parent, label) finds the sub-account. The empty label takes the name away. And the "
    "number of an account's row that ends what was signed for the account before "
    "(`authSequence`): which moves of an account add one to it, which leave it, and what "
    "becomes of the byte `state` of the row with each. And accounts.setActAs(child, enabled, "
    "expectedAuth, expectedSeq), by which a primary account lets one of its sub-accounts act "
    "as it, or no more, and who of the primary's keys may send it; and what a move of the "
    "primary's own number takes from its sub-accounts. And an action sent as a sub-account: the account transact runs it as, "
    "or the words it is refused with, for a primary account under each auth service too.")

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
    "\"pit\"), of getSub(5c5dc00000000000, \"pit\"), of codeChanged(5c5dc00000000002), of "
    "setCodeByHash(5c5dc00000000002, 32 bytes 11, 0, 1), of setActAs(5c5dc00000000002, true, "
    "5c5dc00000000002, 2) and, an action of the auth interface, of canActAsSys("
    "5c5dc00000000002, 5c5dc00000000000), in hexadecimal.",
    "`moveSteps`: what each move is. `sender` sends `action`, with `with`; `number` says "
    "whether the move adds one to the account's `authSequence` (\"with the bit\": only where "
    "bit 1 of `state` changes), `actsAsPrimary` what becomes of bit 1 of `state` and `held` "
    "what becomes of bit 0. Where the number moves, the row is written once and the account "
    "is told once (the event of `accounts` that says an account's number moved, for that "
    "account alone); where it does not, the account is not told. A move that has `refused` "
    "is refused for every row, with those words. A number at its end (18446744073709551615) "
    "refuses every move that would add to it, but for the one by which the primary takes the "
    "bit back (\"actAsItself\"): bit 1 is cleared, the number is left and the account is "
    "not told (E11, E13).",
    "A case of `moves` is one move of an account whose row has `authSequence` and `state` "
    "before it, on a chain of its own; the number is written in decimal. After a move that "
    "is taken the row has `after.authSequence` and `after.state`, and the account was told "
    "`after.told` times. After a move that is `refused` nothing is changed: not the row, and "
    "not what the action was to change (the code the account runs, its auth service).",
    "A case of `familyMoves` is one move of an account that has sub-accounts, or of one of "
    "them, on a chain of its own. `rows` are the rows before it: `sub` is the low byte of the "
    "account's number (0: the primary account, which is registered; 1 to 255: a sub-account "
    "of it, whose row is put as it lies), with its `authSequence` and `state`. `account` is "
    "the low byte of the account that moves and `move` the move, as in `moveSteps`. A move "
    "that adds one to the PRIMARY's own number takes bit 1 of `state` from every sub-account "
    "of that primary that has it, in the same action: the sub-account's number moves by one "
    "with it, and the sub-account is told. A sub-account that has not the bit is not written. "
    "A sub-account that has the bit and whose number is at its end loses the bit, keeps its "
    "number and is not told, and the primary's move is taken (V14, V19 to V21): a primary is "
    "never locked by a sub-account's row. "
    "After a move that is taken, `after` has every row again, with `told`: how often the "
    "account was told that its number moved. The accounts are told in this order: the account "
    "that moved, then the sub-accounts in the order of their numbers. After a move that is "
    "`refused` nothing is changed, in any row. On every chain two more rows are put as they "
    "lie, each with the `authSequence` 9 and the bit: the account whose number is the "
    "primary's less 1 (the sub-account 255 of the number before it) and the one whose number "
    "is the primary's and 257 (the sub-account 1 of the number after it), the nearest rows of "
    "other accounts on either side. No case changes either.",
    "A case of `actsAs` is one call of setActAs, on a chain of its own. `sender` is who sends "
    "it and `child` the account it names; `enabled` is 1 to have the account act as its "
    "primary and 0 to have it act as itself; `named` says whether `expectedAuth` and "
    "`expectedSeq` are the auth service and the `authSequence` of the sub-account's row, or "
    "which of the two is another (they are held to the row only where `enabled` is 1: to "
    "clear the bit looks at neither), or that they are the row's while the bit stood before "
    "(B25): the auth service and the number the row had while an earlier bit of the "
    "primary's stood, two moves of the number ago, that bit having been taken back and the "
    "bit given again since. That is what an old word of the primary to clear names which lay "
    "unsent meanwhile (an approved proposal of a shared account, an accepted staged "
    "transaction) and is run now. It takes the later bit: what is so, and meant, since the "
    "primary takes its name back from whatever account the sub-account is now. Before the "
    "call the sub-account's row has the "
    "`authSequence` 7 and the byte `state`, and its primary's row the byte `primaryState` (1: "
    "held). `authService` is what the sub-account's auth service does when the accounts "
    "service asks it whether it takes it (canActAsSys). After a call that is taken the "
    "sub-account's row has `after.authSequence` and `after.state`, and the sub-account was "
    "told `after.told` times; nothing else of either row is changed. After a call that is "
    "`refused`, and after one that `fails` (1: the action fails in the call of the auth "
    "service, in whatever words that call failed with), nothing is changed.",
    "A case of `sends` is one action sent as `sender` (a sub-account, or a primary account "
    "where the case is of one), on a chain of its own. `way` is how it is sent, one of "
    "`ways`. `row` says whether the sender has a row (1) or none (0: nobody made the "
    "account), `state` is the byte of that row, and `authService` is what the sender's auth "
    "service does when it is asked whether the action may be sent: it says yes, it says no, "
    "it says yes having first had the accounts service add one to the sender's "
    "`authSequence` (incAuthSeq, which an account's auth service may send), or it says yes "
    "only where the account it is asked about is `sender` and the action is the one that was "
    "sent, which is what it is asked about whatever account the action is then run as, or it "
    "says yes having first had the accounts service hold the sender's primary account "
    "(freeze, which the accounts service alone sends: the code that does it holds the "
    "privilege, by which the node lets it call as any sender). The "
    "action is "
    "then run as `runsAs`; or it is `refused`, with these words, and nothing is changed; or "
    "`asked` is 1: the question is all there is, its answer is yes, and no action is run. "
    "`primary` says what the sender's primary account is: it has a row, it has a row and is "
    "held, or it has no row (the sender is then a sub-account of a name nobody registered, "
    "whose row is put as it lies). `to` is the service whose action is sent: \"another "
    "service\" is any that is neither `accounts` (`refusedByName`) nor one whose code holds "
    "the privilege: the flag of a service's code row by which the node lets it call another "
    "service as any sender. `privileged` lists the ones the cases name; `who-priv` is the code "
    "of \"another service\" under an account that was given the flag. Bit 1 of `state` is set "
    "the way it is set: "
    "by setActAs, which the sender's auth service takes. `ownWord` (where the sender is a "
    "sub-account whose primary has a row) is what who decides for the primary account answers "
    "when transact asks it whether the primary's own word is enough for the action "
    "(isAuthSys(primary, [primary], the action's service and method)), one of `ownWords`: it "
    "is enough, it is not, or it is, said after the service had the accounts service add one "
    "to the `authSequence` of the sub-account (of which it is then the auth service too) or "
    "of the primary account, or had it hold the primary account (code that holds the "
    "privilege, as above). It is asked only where the action would be run as the primary, "
    "and who is asked is who decides for the primary when the question is put: the accounts "
    "service itself where the primary came to be held while the sub-account's auth service "
    "was asked, which says no. "
    "In "
    "the words of a refusal `<sender>` stands for the sender's name as its number is written "
    "and `<action>` for the service and the action the way transact writes them. A primary "
    "account that is run as itself after its auth service moved its number has the number "
    "that was moved: nothing holds it to the number it had.",
    "A case of `byAuthService` is one action of a transaction sent as the sub-account "
    "`sender`, which acts as its primary account and whose own auth service says yes, on a "
    "chain of its own that runs the auth services of the tree. `under` is the auth service "
    "of the primary account and how the account stands with it, one of `under`: a primary "
    "under auth-sig has a key; one that is paused was paused by its owner key (auth-sig's "
    "`pause`), before the bit was set; one under auth-delg has an owner that is under auth-sig, and not paused "
    "unless `under` says that it is; one under auth-multi has two keys as its members and "
    "needs one of them. `to` and `action` "
    "are the service and the action that is sent (\"another service\": any action of a "
    "service that is no auth service, is not `accounts` and does not hold the privilege). "
    "`ownWord` is what who decides "
    "for the primary answers to the question of `sends`: stated here for each service, since "
    "what an account's own word is enough for is that service's rule. The action is then "
    "run as `runsAs`, or `refused` with these words and nothing is changed. `note` says why "
    "the service answers so, and what else would refuse the action. Three cases are of a "
    "service that holds the privilege (`staged-tx`, and `setcode` twice): each is refused "
    "whatever the answer. Where a case has `refusedBy`, the action was run as the primary "
    "and refused itself: the words are those of the service `refusedBy` names, with "
    "`<action>` for the service and the action it was to send, the way that service writes "
    "them. In that case the primary owns one more account, which is under auth-delg, and "
    "the action is auth-delg's actAs for that account, of one action of another service. "
    "The actions of auth-sig among the cases (Q03, Q04, Q18 to Q24) are every action of its "
    "own that auth-sig keeps for the owner key, eight names; one of them, setKeys, is sent "
    "for a primary under auth-delg too (Q18), where the action itself would refuse nothing. "
    "Q25 to Q31 are the actions by which ANOTHER auth service takes the record it will go by "
    "for the account (auth-sig's setKeys, auth-multi's setRecord and setDefiner, auth-dyn's "
    "set_mgmt, auth-delg's setOwner), each for a primary under an auth service that keeps a "
    "list of control actions: every such name of the two lists (`keptForControl`) has its "
    "case.",
    "A case of `inWaitBy` is one action by which an auth service takes the record it will go "
    "by for an account that is not under it, sent in a transaction by the account `sender`, "
    "which is under the auth service `under`, on a chain of its own that runs the auth "
    "services of the tree. `to` and `action` are the service and the action, and `by` is how "
    "the transaction is signed, as in `setActAsBy`: under auth-sig the account has an owner "
    "key and another key as its active key; under auth-multi it has two keys as its members, "
    "and needs one of them for a send and both for a change of control. The action is "
    "`taken` (1: it is run, and the service named has the record), or `refused` with these "
    "words, and nothing is written. `keptForControl` lists, for each of the two auth "
    "services, the actions of another auth service that it keeps for its account's control: "
    "every one is the action of two cases here, sent by the account's ordinary word, which "
    "is refused, and by its control, which is taken. In each case an action that changes "
    "nothing of who controls the account, sent the same way, is taken first. (An account "
    "that is under the service whose action it is does not come here: that service's own "
    "rule for its own actions is in `byAuthService` and `setActAsBy`.)",
    "A case of `ownRecordInWait` is one of the seven actions of auth-sig, besides setKeys, "
    "that change the sender's own record there. None of them asks that the sender is under "
    "auth-sig, and each asks an owner key of the record among the claims of its transaction. "
    "The account `sender` is under auth-multi as in `inWaitBy` and has a record in wait at "
    "auth-sig, whose owner key and active key are one key that is no member's. The action is "
    "sent with as many member keys as a send needs and no claim of that key: it is `refused` "
    "by auth-sig itself (`refusedBy`) with these words, and the record is as it was. So no "
    "other auth service's list has these seven: a record in wait is guarded by its own owner "
    "key. `withItsOwnerKey` is what the same action comes to where the transaction carries a "
    "claim of that key too: `taken` (1: the record is another), or, for proposeRecovery, "
    "`refused` by auth-sig with the words it has for a record that is not frozen, which come "
    "after the key is counted.",
    "A case of `forAnotherAccount` is one action that auth-sig keeps for the owner key "
    "(`keptForControl`), put to auth-sig about the account `asked` where that account does "
    "not send it for its own record. `asked` is under auth-sig with an owner key and another "
    "key as its active key, as in `inWaitBy`. `sender` is the account the action is sent as, "
    "`writes` the account whose record the action writes, and `road` how they stand to "
    "`asked`: `sender` is a shared account (auth-multi) whose one member is `asked`, with one "
    "approval for a send and for a change of control, and auth-multi puts the shared "
    "account's own action to the member's auth service with the key that signed; or `sender` "
    "is under auth-delg and `asked` is its owner, and auth-delg puts what is sent as the "
    "owned account to the owner's auth service; or `sender` is `asked` itself and the action "
    "is for the account `writes`, which is under auth-dyn and has `asked` as its manager. "
    "The transaction is signed as `by` says, with `asked`'s active key: the action is "
    "`refused` with these words, which are transact's for the account it is sent as, and "
    "nothing is written. `withTheOwnerKey` is what the same action comes to signed with "
    "`asked`'s owner key: `taken` (1: it is run, and the service named has the record). An "
    "action that changes nothing of who controls an account, sent as `sender` and signed "
    "with the active key, is taken first. A list goes by service and action: it reads "
    "neither whose record an action writes nor as whom the action is sent. No case: a member "
    "that is itself a shared account, a producer, a definer that sends setDefiner for "
    "another account, and a manager that is a shared account.",
    "A case of `setActAsBy` is one setActAs(`child`, true, ..) for a sub-account whose own "
    "auth service takes it (a stand-in of the test, as in `byAuthService`), sent by its "
    "primary account `sender`, which is under the auth service `under`, on a chain of its own "
    "that runs the auth services of the tree. `by` is how it is sent. Under auth-sig the "
    "primary has an owner key and another key as its active key; under auth-multi it has two "
    "keys as its members, and needs one of them for a send and both for a change of control. "
    "The action is `taken` (1: the bit is set), or `refused` with these words and nothing is "
    "changed, or `staged` (1): the proposal is taken, the staged transaction is not run, and "
    "the bit is not set. THE PROPOSAL IS THEN THERE, as it was made (staged-tx answers it by "
    "its number: the primary proposed it, it holds the one action, and it is to be run when "
    "it is accepted), and it does not run later either: staged-tx's `execute` of it, which "
    "anybody may send, is refused in the words `executeRefused`, whoever sends it, and "
    "leaves the proposal and both rows as they were. In each case an action that changes "
    "nothing of who controls the account, sent the same way, is taken (and, where it is "
    "staged, run).",
    "A case of `setActAsByOwner` is one setActAs(`child`, true, ..) for a sub-account whose "
    "own auth service does with canActAsSys what `authService` says (as in `actsAs`), sent "
    "THROUGH THE OWNER'S ENTRY of its primary account `sender`: the action of the "
    "transaction is transact's asOwner of it, sent by the primary, and the transaction "
    "carries the claim of one key and no other, the key the accounts service keeps as the "
    "primary's owner (the primary took it by claimOwner, signed by its own key and that "
    "one). The primary is under auth-sig, as in K01 and K02, with one key of its own, which "
    "does not sign. The same setActAs sent as an action of the transaction, signed the same "
    "way, is refused first, in transact's words: auth-sig does not know the owner's key. "
    "Through the entry no auth service is asked about the primary; the sub-account's auth "
    "service is asked once, by the accounts service, and the action is `taken` (1: the bit "
    "is set, with the sub-account's number), `refused` with these words, or `fails` (1) in "
    "the call of that auth service; refused or failed, nothing is changed.",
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
        if move in ("actAsPrimary", "actAsItself"):
            # The rule of the move and the rule of the action say the same
            assert answer == set_act_as(BY_PRIMARY, A_SUB, move == "actAsPrimary", THE_ROWS,
                                        auth_sequence, state, 0, TAKES)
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
    families = []
    for name, who, move, rows in FAMILY_MOVES:
        assert 0 in rows and who in rows and all(0 <= low <= 255 for low in rows)
        # (the bit is a sub-account's)
        assert rows[0][1] & ACTS_AS_PRIMARY == 0
        # (a move of the primary is one that the primary, its auth service, another account
        # or the accounts service sends; a sub-account's may be any)
        assert who or RULE[move][0] != WITH_THE_BIT and move != "setSubName"
        said = lambda family: [dict([("sub", low), ("authSequence", str(row[0])),
                                     ("state", row[1])]
                                    + ([("told", row[2])] if len(row) > 2 else []))
                               for low, row in sorted(family.items())]
        case = {"case": name, "account": who, "move": move, "rows": said(rows)}
        answer = family_moved(rows, who, move)
        if answer[0] == "refused":
            case["refused"] = answer[1]
        else:
            # A sub-account's move is the move of `moves`, and of no other row
            assert who == 0 or all(answer[1][low] == rows[low] + (0,)
                                   for low in rows if low != who)
            case["after"] = said(answer[1])
        families.append(case)
    acts = []
    for name, sender, child, enabled, named, state, primary_state, policy in ACTS:
        case = {"case": name, "sender": sender, "child": child, "enabled": enabled,
                "named": named, "state": state, "primaryState": primary_state,
                "authService": policy}
        answer = set_act_as(sender, child, enabled, named, 7, state, primary_state, policy)
        if answer[0] == "refused":
            case["refused"] = answer[1]
        elif answer[0] == "fails":
            case["fails"] = 1
        else:
            case["after"] = {"authSequence": str(answer[1]), "state": answer[2],
                             "told": answer[3]}
        acts.append(case)
    sends = []
    for name, way, sender, row, state, decider, *more in SENDS:
        primary = more[0] if more else LIVE
        to = more[1] if len(more) > 1 else ELSEWHERE
        own = more[2] if len(more) > 2 else ENOUGH
        assert len(more) <= 3 and own in OWN_WORDS
        assert way in WAYS and sender in (SUB, PRIMARY, ORPHAN)
        assert decider in (YES, NO, YES_MOVED, YES_MOVED_PRIMARY, YES_TO_THIS,
                           YES_HELD_PRIMARY)
        assert primary in (LIVE, PRIMARY_HELD, PRIMARY_NO_ROW)
        assert (primary == PRIMARY_NO_ROW) == (sender == ORPHAN)
        assert to == ELSEWHERE or (under_the_floor(to) and to != "staged-tx")
        case = {"case": name, "way": way, "sender": sender, "row": row, "state": state,
                "authService": decider, "primary": primary, "to": to}
        if "+" in sender and primary != PRIMARY_NO_ROW:
            # (a primary that has a row has an auth service; a primary account that sends
            # has no primary)
            case["ownWord"] = own
        else:
            assert own == ENOUGH
        answer = sent(way, sender, row, state, decider, primary, to, own)
        if answer[0] == "refused":
            case["refused"] = answer[1].replace("<sender>", sender)
        elif answer[0] == "asked":
            case["asked"] = 1
        else:
            case["runsAs"] = answer[1]
        sends.append(case)
    by_service = []
    for name, under, to, action, own, why, *itself in BY_AUTH_SERVICE:
        assert under in UNDER and own in (ENOUGH, NOT_ENOUGH) and len(itself) <= 1
        assert to not in BY_NAME and (to == ELSEWHERE) == (action is None)
        case = {"case": name, "sender": ITS_SUB, "under": under, "to": to}
        if action is not None:
            case["action"] = action
        case["ownWord"] = own
        answer = sent(IN_A_TRANSACTION, ITS_SUB, 1, ACTS_AS_PRIMARY, YES, LIVE, to, own)
        if answer[0] == "refused":
            # By the floor where the service is under it, and else by the primary's answer
            assert (answer[1] == NOT_FOR_ONE_THAT_ACTS) == under_the_floor(to)
            assert under_the_floor(to) or own == NOT_ENOUGH
            case["refused"] = answer[1]
        elif itself:
            # Run as the primary, and refused by the action itself
            assert answer == ("runs", THE_PRIMARY) and itself[0][0] == to
            case["refused"] = itself[0][1]
            case["refusedBy"] = itself[0][0]
        else:
            assert answer == ("runs", THE_PRIMARY)
            case["runsAs"] = answer[1]
        case["note"] = why + STAND_IN
        by_service.append(case)
    assert {case["under"] for case in by_service} == set(UNDER)
    setters = []
    for name, under, by, answer in WHO_SETS:
        assert under in UNDER
        case = {"case": name, "sender": SETTER, "child": SETTER + "+2", "under": under,
                "by": by}
        if answer == TAKEN:
            case["taken"] = 1
        elif answer == STAYS_STAGED:
            case["staged"] = 1
            case["executeRefused"] = EXECUTE_REFUSED.replace("<sender>", SETTER)
        else:
            case["refused"] = answer.replace("<sender>", SETTER)
        setters.append(case)
    by_owner = []
    for name, policy in OWNER_SETS:
        case = {"case": name, "sender": SETTER, "child": SETTER + "+2", "under": U_SIG,
                "by": BY_OWNERS_ENTRY, "authService": policy}
        # The primary's own setActAs, for a sub-account whose row has no bit and a number
        # that is not at its end, of a primary that is not held
        answer = set_act_as(BY_PRIMARY, A_SUB, True, THE_ROWS, 1, 0, 0, policy)
        if answer[0] == "refused":
            case["refused"] = answer[1]
        elif answer[0] == "fails":
            case["fails"] = 1
        else:
            assert answer == ("moved", 2, ACTS_AS_PRIMARY, 1)
            case["taken"] = 1
        by_owner.append(case)
    waits = []
    for name, under, to, action, by in IN_WAIT:
        assert under in KEPT_FOR_CONTROL and to != under.split(",")[0]
        case = {"case": name, "sender": SETTER, "under": under, "to": to, "action": action,
                "by": by}
        answer = in_wait(under, to, action, by)
        if answer[0] == "refused":
            case["refused"] = answer[1].replace("<sender>", SETTER)
        else:
            case["taken"] = 1
        waits.append(case)
    # Every name that is kept is sent both ways, and the sub-account's case is there
    for under, kept in KEPT_FOR_CONTROL.items():
        for to, action in kept:
            assert {case["by"] for case in waits
                    if (case["under"], case["to"], case["action"]) == (under, to, action)} \
                == {ORDINARY[under], BY_ITS_CONTROL[under]}
            assert any((case["under"], case["to"], case.get("action")) == (under, to, action)
                       and case["ownWord"] == NOT_ENOUGH for case in by_service)
    own_in_wait = []
    for name, action, words, with_its_key in OWN_RECORD_IN_WAIT:
        case = {"case": name, "sender": SETTER, "under": U_MULTI, "to": "auth-sig",
                "action": action, "by": BY_SEND, "refused": words, "refusedBy": "auth-sig"}
        case["withItsOwnerKey"] = ({"taken": 1} if with_its_key == TAKEN
                                   else {"refused": with_its_key, "refusedBy": "auth-sig"})
        own_in_wait.append(case)
    # These seven and setKeys are every action of its own that auth-sig keeps for the owner
    # key (the eight names of `byAuthService`): a ninth name there is said here to be of
    # the one kind or of the other
    assert {case["action"] for case in own_in_wait} | {"setKeys"} \
        == {case["action"] for case in by_service
            if (case["under"], case["to"]) == (U_SIG, "auth-sig")}
    assert not any((to, action) in KEPT_FOR_CONTROL[U_MULTI]
                   for to, action in (("auth-sig", case["action"]) for case in own_in_wait))
    for_another = []
    for name, road, sender, writes, to, action in FOR_ANOTHER:
        # The account that is asked is under auth-sig, and the answer is that of its list:
        # whoever the action is sent as, and whosever record it writes
        assert (to, action) in KEPT_FOR_CONTROL[U_SIG]
        assert (sender == SETTER) == (road == A_MANAGER)
        assert (writes != sender) == (road == A_MANAGER)
        case = {"case": name, "asked": SETTER, "under": U_SIG, "road": road, "sender": sender,
                "writes": writes, "to": to, "action": action, "by": BY_ACTIVE}
        answer = in_wait(U_SIG, to, action, BY_ACTIVE)
        assert answer[0] == "refused"
        case["refused"] = answer[1].replace("<sender>", sender)
        assert in_wait(U_SIG, to, action, BY_OWNER) == ("taken",)
        case["withTheOwnerKey"] = {"taken": 1}
        for_another.append(case)
    assert {case["road"] for case in for_another} == {A_MEMBER, AN_OWNED, A_MANAGER}
    assert len({case["case"] for case in sends} | {case["case"] for case in moves}
               | {case["case"] for case in cases} | {case["case"] for case in acts}
               | {case["case"] for case in by_service}
               | {case["case"] for case in families}
               | {case["case"] for case in setters}
               | {case["case"] for case in by_owner}
               | {case["case"] for case in waits}
               | {case["case"] for case in own_in_wait}
               | {case["case"] for case in for_another}) \
        == len(sends) + len(moves) + len(cases) + len(acts) + len(by_service) \
        + len(families) + len(setters) + len(by_owner) + len(waits) + len(own_in_wait) \
        + len(for_another)
    members = [
        ("definition", DEFINITION),
        ("note", NOTE),
        ("labelTable", index_key(0, "")[:11].hex()),
        ("texts", {"notASubAccount": NOT_A_SUB_ACCOUNT, "notALabel": NOT_A_LABEL,
                   "exhausted": EXHAUSTED, "onlySetcode": ONLY_SETCODE,
                   "emptyHash": EMPTY_HASH, "notStored": NOT_STORED,
                   "unknownAuthService": UNKNOWN_AUTH_SERVICE,
                   "authorityChanged": CHANGED,
                   "staleAuthority": STALE, "notAvailable": NOT_AVAILABLE,
                   "notSupported": NOT_SUPPORTED,
                   "notForOneThatActs": NOT_FOR_ONE_THAT_ACTS,
                   "notItsOwnWord": NOT_ITS_OWN_WORD}),
        ("calls", [{"action": name, "method": number(method), "arguments": arguments}
                   for name, method, arguments in CALLS]),
        ("labels", cases),
        ("moveSteps", steps),
        ("moves", moves),
        ("familyMoves", families),
        ("links", links),
        ("actsAs", acts),
        ("ways", WAYS),
        ("refusedByName", BY_NAME),
        ("privileged", PRIVILEGED),
        ("ownWords", OWN_WORDS),
        ("sends", sends),
        ("under", UNDER),
        ("byAuthService", by_service),
        ("setActAsBy", setters),
        ("setActAsByOwner", by_owner),
        ("keptForControl", [{"under": under, "to": to, "action": action}
                            for under, kept in KEPT_FOR_CONTROL.items()
                            for to, action in kept]),
        ("inWaitBy", waits),
        ("ownRecordInWait", own_in_wait),
        ("forAnotherAccount", for_another),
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
