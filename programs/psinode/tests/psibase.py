'''psibase's wire types for the node tests.

Bytes and text are PSIO's: the types are declared for PSIO's Python package
(external/psio/python in the pinned checkout), which gives each its PSSZ
(psio.to_pssz) and its I-JSON (psio.from_ijson). psibase adds the two names:
an account and a method are 64-bit numbers on the wire and their names in
text.
'''

import hashlib
import json
import struct
from dataclasses import dataclass
from typing import Annotated, Any, Optional

import psio
from psio import u8, u16, u32, u64

import name

@psio.transparent
@dataclass(frozen=True)
class AccountNumber:
    value: u64

    @psio.to_text
    def __str__(self):
        return name.number_to_account(self.value)

    @psio.from_text
    @classmethod
    def parse(cls, text):
        return cls(name.account_to_number(text))

@psio.transparent
@dataclass(frozen=True)
class MethodNumber:
    value: u64

    @psio.to_text
    def __str__(self):
        return psio.number_to_method(self.value)

    @psio.from_text
    @classmethod
    def parse(cls, text):
        value = psio.method_to_number(text)
        if text and not value:
            raise ValueError(f"Invalid method name {text!r}")
        return cls(value)

def _account(value):
    return value if isinstance(value, AccountNumber) else AccountNumber.parse(value)

def _bytes(value):
    '''Bytes, given as bytes or as hex text'''
    return bytes.fromhex(value) if isinstance(value, str) else bytes(value)

@dataclass(init=False)
class Action:
    '''
    An action. The arguments are either packed (rawData: bytes or hex) or
    still to be packed with the schema of the service (data: an object keyed
    by parameter name, or the positional list); ChainPackContext packs them.
    '''
    sender: AccountNumber
    service: AccountNumber
    method: MethodNumber
    rawData: bytes

    def __init__(self, sender, service, method, dataOrRaw=None, *, data=None, rawData=None):
        self.sender = _account(sender)
        self.service = _account(service)
        self.method = method if isinstance(method, MethodNumber) else MethodNumber.parse(method)
        if dataOrRaw is not None:
            if data is not None or rawData is not None:
                raise Exception('Multiple values for data')
            if isinstance(dataOrRaw, bytes) or isinstance(dataOrRaw, str) and all(ch in '0123456789ABCDEFabcdef' for ch in dataOrRaw):
                rawData = dataOrRaw
            else:
                data = dataOrRaw
        self.data = data
        self.rawData = _bytes(rawData) if rawData is not None else None

@dataclass(init=False)
class Claim:
    '''A claim: the code that checks it, by the hash of the code as it is
    stored, all 32 bytes (doc/consensus/claims-build.md, H.2), and what
    that code is asked about (a key). 32 zero bytes name no code. An
    account's name or number is not taken where the hash goes.'''
    verifier: Annotated[bytes, psio.array(32)]
    rawData: bytes

    def __init__(self, verifier, rawData):
        self.verifier = _bytes(verifier)
        if len(self.verifier) != 32:
            raise ValueError('a claim names its checker by the 32 bytes of a hash, and was given %d' % len(self.verifier))
        self.rawData = _bytes(rawData)

@psio.record(definition_will_not_change=True)
@dataclass
class Tapos:
    '''A transaction's header: 13 bytes (doc/consensus/claims.md)'''
    expiration: psio.TimePointSec
    flags: u16
    refBlockIndex: u8
    claimBudget: u16

# What a key signs, the head a signer reads and the budget for a
# transaction's proofs (doc/consensus/claims.md). The twins of
# libraries/psibase/common/include/psibase/claims.hpp and
# rust/psibase/src/claims.rs, for the scripts that sign.

TRANSACTION_TAG = b'psibase:transaction:v1'
# In place of a block's id for a sign-in, which names no block
NO_BLOCK_ID = bytes(32)

def signed_hash(block_id, transaction_id):
    '''What a key signs for a transaction: SHA-256 of the tag, the whole id
    of the block it names and the transaction's id (86 bytes)'''
    if len(block_id) != 32 or len(transaction_id) != 32:
        raise ValueError('a block id and a transaction id are 32 bytes each')
    return hashlib.sha256(TRANSACTION_TAG + bytes(block_id) + bytes(transaction_id)).digest()

FIRST_BLOCK = 2

def named_block(head, index):
    '''The number of the block a header's refBlockIndex names when the
    head is `head`, or None where the slot was never written. Under 128:
    the newest block whose number has those low 7 bits. 128 or more: the
    newest multiple of 8,192 whose number / 8,192 has those low 7 bits,
    the chain's first block standing for the multiple 0.'''
    if index < 0x80:
        back = (head - index) & 0x7f
        if back > head or head - back < FIRST_BLOCK:
            return None
        return head - back
    m = head >> 13
    back = (m - (index & 0x7f)) & 0x7f
    if back > m:
        return None
    q = m - back
    if q == 0:
        return FIRST_BLOCK if head >= FIRST_BLOCK else None
    return q << 13

@dataclass
class SigningHead:
    '''The head a signer reads (GET /common/tapos/head), member for member
    the twin of psibase::SigningHead. A record that may gain members: each
    is an optional after these, and a reader of these passes over it.'''
    headNum: u32
    # (whole seconds: 8 bytes, signed)
    headTime: psio.i64
    refBlockIndex: u8
    refBlockNum: u32
    refBlockId: Annotated[bytes, psio.array(32)]
    isFinal: bool
    claimGasLimit: u64
    claimGasSetup: u64

def unpack_signing_head(packed):
    '''The answer of GET /common/tapos/head as a dict: headNum, headTime
    (whole seconds), refBlockIndex, refBlockNum, refBlockId (bytes),
    isFinal, claimGasLimit, claimGasSetup.

    The bytes are read by the format's own reader (psio.from_pssz), not by
    place: a head that gained a member is read and the member passed over,
    and bytes that are not a packing of the record are a ValueError. The
    cases every reader of a head shares hold it to that
    (doc/consensus/vectors/signing-head.json). An answer whose index,
    number and id do not agree is a ValueError too.'''
    packed = bytes(packed)
    try:
        head = psio.from_pssz(SigningHead, packed)
    except psio.DecodeError as e:
        raise ValueError('not a packed SigningHead: %d bytes (%s)' % (len(packed), e)) from None
    # A signer does not sign for an answer that does not hold together:
    # the index names the number on a chain with that head, and a block's
    # id begins with its number
    if named_block(head.headNum, head.refBlockIndex) != head.refBlockNum:
        raise ValueError('the head %d and index %d do not name block %d'
                         % (head.headNum, head.refBlockIndex, head.refBlockNum))
    if head.refBlockId[:4] != struct.pack('>I', head.refBlockNum):
        raise ValueError('the id given for block %d does not begin with that number' % head.refBlockNum)
    return {'headNum': head.headNum, 'headTime': head.headTime, 'refBlockIndex': head.refBlockIndex,
            'refBlockNum': head.refBlockNum, 'refBlockId': bytes(head.refBlockId), 'isFinal': head.isFinal,
            'claimGasLimit': head.claimGasLimit, 'claimGasSetup': head.claimGasSetup}

CLAIM_GAS_TOP = 1048512
# PROVISIONAL, until the engines are measured: what the check of one
# signature may use beyond its setup, for every standard checker
SIGNATURE_CHECK_GAS = 50000000

def claim_gas_value(pattern):
    '''The share of CLAIM_GAS_TOP a 16-bit pattern stands for'''
    e, m = pattern >> 13, pattern & 0x1fff
    return m if e == 0 else (8192 + m) << (e - 1)

def claim_gas(limit, pattern):
    '''The gas a pattern states under the limit, rounded down'''
    return limit * claim_gas_value(pattern) // CLAIM_GAS_TOP

def claim_budget(limit, setup, needs):
    '''The smallest pattern whose gas covers the setup and the need of
    every claim; 0 for no claim; None where the whole limit does not'''
    if not needs:
        return 0
    needed = len(needs) * setup + sum(needs)
    if claim_gas(limit, 0xffff) < needed:
        return None
    lo, hi = 0, 0xffff
    while lo < hi:
        mid = (lo + hi) // 2
        if claim_gas(limit, mid) >= needed:
            hi = mid
        else:
            lo = mid + 1
    return lo

# Which code checks a key's signature on a TRANSACTION, as a signer reads
# it from the node (doc/consensus/claims-build.md, 3.4 and H.2). A claim
# names its checker by the hash of its code, all 32 bytes: never by an
# account, and by no part of the hash. Nothing here turns an account's
# name or number into a hash: a signer that cannot read the hash does not
# sign. (A producer's claim is formed with the same list: psinode.py.) The
# twins of rust/psibase_checker_list/src/lib.rs and
# libraries/psibase/common/include/psibase/checker.hpp.

def unpack_checkers(packed):
    '''The answer of GET /common/checkers: the checker accounts of this
    chain's keys and the hash of the code each holds now, as a dict from
    AccountNumber to the hash (32 bytes), in the answer's order. The bytes
    are 40 for each entry and nothing else: the account's number (its
    least significant byte first), then the hash (32 bytes, in order). No
    bytes are the empty list. An account the reader does not know is kept
    as it is; two accounts may hold the same code. An answer is taken
    whole or refused whole (ValueError): a size that is no multiple of 40,
    a hash of 32 zero bytes (it names no code), an account that is there
    twice.'''
    packed = bytes(packed)
    if len(packed) % 40:
        raise ValueError('its %d bytes are no whole number of 40-byte entries' % len(packed))
    held = {}
    for at in range(0, len(packed), 40):
        account = AccountNumber(int.from_bytes(packed[at:at + 8], 'little'))
        code_hash = packed[at + 8:at + 40]
        if code_hash == bytes(32):
            raise ValueError('the hash it gives `%s` is 32 zero bytes, which name no code' % account)
        if account in held:
            raise ValueError('it lists `%s` twice' % account)
        held[account] = code_hash
    return held

def key_claim(code_hash, key):
    '''The claim for a key: the hash of the code that checks the key (32
    bytes, read from the chain) and the key. The hash's bytes stand, as
    they are, where a claim names its checker.'''
    code_hash = bytes(code_hash)
    if len(code_hash) != 32 or code_hash == bytes(32):
        raise ValueError("a code's hash is 32 bytes that are not all zero")
    return Claim(code_hash, key)

@dataclass(init=False)
class Transaction:
    tapos: Tapos
    actions: list[Action]
    claims: list[Claim]

    def __init__(self, tapos, actions, claims):
        '''tapos is a Tapos or its JSON object; a claim is a Claim or its JSON object'''
        self.tapos = tapos if isinstance(tapos, Tapos) else psio.from_ijson(Tapos, json.dumps(tapos))
        self.actions = list(actions)
        self.claims = [claim if isinstance(claim, Claim) else Claim(**claim) for claim in claims]

@dataclass
class SignedTransaction:
    # The packed transaction: its id is the SHA-256 of these bytes
    transaction: Annotated[bytes, psio.nested(Transaction, deferred=True)]
    proofs: list[bytes]
    subjectiveData: Optional[list[bytes]] = None

def _wire_text(to_number, to_name):
    '''The text of a name whose wire type is a record of one 64-bit number'''
    return psio.Handler(to_text=lambda wire: to_name(wire['value']),
                        from_text=lambda text: {'value': to_number(text)})

# The custom types of a service schema that are a name in text. Any other
# custom type is read as its wire type.
schema_handlers = {
    'AccountNumber': _wire_text(name.account_to_number, name.number_to_account),
    'MethodNumber': _wire_text(lambda text: MethodNumber.parse(text).value, psio.number_to_method),
}

@dataclass
class FunctionType:
    params: Any
    result: Any

class ServiceSchema:
    '''
    The schema of a service, from its I-JSON (GET packages/schema?service=).
    actions maps a method's number to the codecs of its argument list and of
    its result (psio.Schema types: json_to_pssz, from_pssz, ...)
    '''
    def __init__(self, document):
        self.service = document['service']
        self.types = psio.Schema.from_json(json.dumps(document['types']), handlers=schema_handlers)
        node = psio.Schema.meta().type('AnyType')
        def codec(type):
            return self.types.type(node.from_json(json.dumps(type), 'ijson'))
        self.actions = {}
        for (method, function) in document['actions'].items():
            result = function['result']
            number = MethodNumber.parse(method).value
            if not number or number in self.actions:
                raise ValueError(f"Invalid or duplicate action ID for {method!r}")
            self.actions[number] = FunctionType(
                codec(function['params']), codec(result) if result is not None else None)
