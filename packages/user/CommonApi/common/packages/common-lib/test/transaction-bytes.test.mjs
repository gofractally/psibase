// THE TRANSACTION'S BYTES (src/transaction-bytes.ts), held to the three
// vector files of doc/consensus/claims.md: every case of each file, the
// refused ones too. The files are read where they are in the tree; they are
// written by doc/consensus/vectors/claim_vectors.py, which packs by itself
// and imports no node's code.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const {
    BUDGET_REACH,
    BUDGET_TOP,
    DO_NOT_BROADCAST_FLAG,
    HASH_SIGN_AHEAD_SECONDS,
    SEQUENCED_FLAG,
    SIGNATURE_CHECK_GAS,
    bindCode,
    budgetGas,
    budgetOutcome,
    budgetValue,
    claimBudgetFor,
    codeHash,
    codeId,
    codeIdHex,
    codeIdOfHex,
    namedBlock,
    packLoginData,
    packSignedTransaction,
    packTapos,
    packTransaction,
    pairInForce,
    pairMayChange,
    readSignedTransaction,
    readSigningHead,
    readTapos,
    readTransaction,
    signatureBudget,
    signedHash,
    signedPreimage,
    smallestBudget,
    transactionId,
    whatAKeySigns,
} = await import("../src/transaction-bytes.ts");

const vectors = (name) => JSON.parse(readFileSync(new URL(`../../../../../../../doc/consensus/vectors/${name}`, import.meta.url), "utf8"));
const signed = vectors("signed-transaction.json");
const gas = vectors("claim-gas.json");
const code = vectors("code-id.json");

const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const bytes = (text) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** A 64-bit number from its 8 bytes as they are packed: least significant first. */
const number = (text) => BigInt("0x" + text.match(/../g).reverse().join(""));
const taposOf = (t) => ({ expiration: BigInt(t.expiration), flags: t.flags, refBlockIndex: t.refBlockIndex, claimBudget: t.claimBudget });

// ---- signed-transaction.json: the header ----

test("the header is the file's 13 bytes, in the file's order, and is read back from them", () => {
    for (const c of signed.header) {
        const tapos = taposOf(c);
        assert.equal(hex(packTapos(tapos)), c.packed, JSON.stringify(c));
        assert.deepEqual(readTapos(bytes(c.packed)), tapos, JSON.stringify(c));
    }
});

test("bytes that are not 13, and flags with a bit the chain refuses, are no header", () => {
    const one = bytes(signed.header[0].packed);
    assert.throws(() => readTapos(one.subarray(0, 12)), /a header is 13 bytes/);
    assert.throws(() => readTapos(Uint8Array.from([...one, 0])), /a header is 13 bytes/);
    assert.throws(() => readTapos(bytes("0000000000000000" + "0400" + "00" + "0000")), /flags/);
    assert.throws(() => packTapos({ expiration: 0n, flags: 4, refBlockIndex: 0, claimBudget: 0 }), /flags/);
});

test("the two flags the chain knows are 1 (do not broadcast) and 2 (sequenced)", () => {
    assert.equal(DO_NOT_BROADCAST_FLAG, 1);
    assert.equal(SEQUENCED_FLAG, 2);
});

test("a member that does not fit its bytes is refused, not cut to them", () => {
    const tapos = { expiration: 0n, flags: 0, refBlockIndex: 0, claimBudget: 0 };
    assert.throws(() => packTapos({ ...tapos, expiration: 2n ** 63n }), /expiration/);
    assert.throws(() => packTapos({ ...tapos, refBlockIndex: 256 }), /refBlockIndex/);
    assert.throws(() => packTapos({ ...tapos, claimBudget: 65536 }), /claimBudget/);
});

// ---- signed-transaction.json: the transactions ----

const ALICE = number("00000000008f1709");
const TOKENS = number("00000000f46aa61f");
const CREDIT = number("000000000000483b");
const TRANSACT = number("000000b8f5f1d21f");
const LOGIN_SYS = number("000000801be8b212");
const credit = { sender: ALICE, service: TOKENS, method: CREDIT, rawData: bytes("00017f80ff") };
// A secp256k1 key, claimed for the code whose id is the empty module's (code-id.json, the first id).
const key = {
    verifier: bytes("93a44bbb96c75121"),
    rawData: bytes("3036301006072a8648ce3d020106052b8104000a03220002207bba70bc66309baa582a6ac120fd52d68026c51f6326f8ccedcbd2c1b7eb82"),
};
// What each case of the file holds beside its header, as the generator builds it (the first is the worked
// example of claims.md). A case this table does not know is red where it is packed.
const HOLDS = {
    "one action, one claim, a recent block": { actions: [credit], claims: [key] },
    "the same transaction on a fork with another block 387": { actions: [credit], claims: [key] },
    "sequenced, an old block": { actions: [credit], claims: [key] },
    "two actions, two claims": {
        actions: [credit, { ...credit, rawData: new Uint8Array(0) }],
        claims: [key, { verifier: bytes("191c49b64864b6ba"), rawData: bytes("0102") }],
    },
    "no claim": { actions: [credit], claims: [] },
    // Its one action is `loginSys` of transact, with the data of the file's first loginData case (psibase.io, nonce 0x01020304).
    "a sign-in: it names no block": { actions: [{ sender: ALICE, service: TRANSACT, method: LOGIN_SYS, rawData: bytes("080000000800000004030201707369626173652e696f") }], claims: [key] },
};
const transactionOf = (c) => ({ tapos: taposOf(c.tapos), ...HOLDS[c.name] });

test("a transaction packs to the file's bytes", () => {
    for (const c of signed.transactions) assert.equal(hex(packTransaction(transactionOf(c))), c.transaction, c.name);
});

test("a transaction is read back from the file's bytes", () => {
    for (const c of signed.transactions) assert.deepEqual(readTransaction(bytes(c.transaction)), transactionOf(c), c.name);
});

test("bytes that are not one transaction in its one form are refused", () => {
    const tx = bytes(signed.transactions[0].transaction);
    const u32 = (n) => Uint8Array.of(n & 0xff, (n >> 8) & 0xff, (n >> 16) & 0xff, n >>> 24);
    const notOne = {
        nothing: new Uint8Array(0),
        "cut inside its fixed part": tx.subarray(0, 20),
        "cut inside its action": tx.subarray(0, 40),
        // The form that left: a 15-byte header (4 bytes of the named block's id, no budget), so a fixed part of 23.
        "the form that left": Uint8Array.from([...u32(23), ...tx.subarray(4, 12), 1, 2, 3, 4, ...tx.subarray(12, 15), ...u32(23), ...u32(64), ...tx.subarray(25)]),
        // A fixed part of 25: the three members, then 4 bytes of a member this reader does not know (a record may grow at its end).
        "a member this reader does not know": Uint8Array.from([...u32(25), ...tx.subarray(4, 17), ...u32(25), ...u32(66), ...u32(0), ...tx.subarray(25)]),
        // The same members, found by the same offsets, with one byte nobody reads between the fixed part and the actions.
        "a spare byte before the actions": Uint8Array.from([...tx.subarray(0, 17), ...u32(22), ...u32(63), 0xee, ...tx.subarray(25)]),
    };
    for (const [what, packed] of Object.entries(notOne)) assert.throws(() => readTransaction(packed), /not a packed transaction/, what);
});

test("a claim whose verifier is not 8 bytes, and a number that is not 64 bits, are not packed", () => {
    const tx = transactionOf(signed.transactions[0]);
    assert.throws(() => packTransaction({ ...tx, claims: [{ ...key, verifier: key.verifier.subarray(0, 7) }] }), /a claim's verifier is 8 bytes/);
    assert.throws(() => packTransaction({ ...tx, actions: [{ ...credit, sender: 2n ** 64n }] }), /sender/);
});

test("the id is SHA-256 of the packed transaction", async () => {
    for (const c of signed.transactions) assert.equal(hex(await transactionId(bytes(c.transaction))), c.id, c.name);
});

test("a key signs the hash of the tag, the block's whole id and the id; a sign-in has 32 zero bytes for the block", async () => {
    for (const c of signed.transactions) {
        // A case that names no block is a sign-in: the library is given no block and puts the zero bytes there itself.
        const block = c.namedBlock === null ? null : bytes(c.blockId);
        assert.equal(hex(signedPreimage(block, bytes(c.id))), c.preimage, c.name);
        assert.equal(hex(await signedHash(block, bytes(c.id))), c.signedHash, c.name);
    }
});

test("what a key signs takes a block's id and an id of 32 bytes, and never the zero bytes as a block", () => {
    const block = bytes(signed.transactions[0].blockId);
    const id = bytes(signed.transactions[0].id);
    assert.throws(() => signedPreimage(block.subarray(0, 31), id), /a block's id is 32 bytes/);
    assert.throws(() => signedPreimage(block, id.subarray(1)), /a transaction's id is 32 bytes/);
    assert.throws(() => signedPreimage(new Uint8Array(32), id), /no block has the id of 32 zero bytes/);
});

test("what a key signs is made from the packed transaction: its id, the 86 bytes and their hash, as the file has them", async () => {
    for (const c of signed.transactions) {
        // A case that names no block is a sign-in: it is signed for no head. Every other for the head that names its block.
        const made = await whatAKeySigns(bytes(c.transaction), c.namedBlock === null ? null : { refBlockIndex: c.tapos.refBlockIndex, refBlockId: bytes(c.blockId) });
        assert.deepEqual({ id: hex(made.id), preimage: hex(made.preimage), signedHash: hex(made.signedHash) }, { id: c.id, preimage: c.preimage, signedHash: c.signedHash }, c.name);
    }
});

test("a sign-in is signed only if it carries flag 1 and names no block; bytes that are no transaction are never signed", async () => {
    const signIn = transactionOf(signed.transactions.find((c) => c.namedBlock === null));
    const signInWith = (members) => packTransaction({ ...signIn, tapos: { ...signIn.tapos, ...members } });
    await assert.rejects(whatAKeySigns(signInWith({ flags: 0 }), null), /a sign-in carries flag 1/);
    // Sequenced (flag 2) alone is not flag 1.
    await assert.rejects(whatAKeySigns(signInWith({ flags: 2 }), null), /a sign-in carries flag 1/);
    await assert.rejects(whatAKeySigns(signInWith({ refBlockIndex: 3 }), null), /a sign-in names no block/);
    const first = signed.transactions[0];
    const head = { refBlockIndex: first.tapos.refBlockIndex, refBlockId: bytes(first.blockId) };
    await assert.rejects(whatAKeySigns(bytes(first.transaction).subarray(1), head), /not a packed transaction/);
});

test("a transaction is signed only for the head its header names: a header built from one head is not signed with another's id", async () => {
    const first = signed.transactions[0];
    const other = { refBlockIndex: first.tapos.refBlockIndex + 1, refBlockId: bytes(first.blockId) };
    // (The one sentence of both libraries: the Rust library's `NOT_THE_HEADS_BLOCK`.)
    await assert.rejects(whatAKeySigns(bytes(first.transaction), other), /^Error: the transaction's header does not name the block it would be signed for$/);
});

test("a sign-in's data packs to the file's bytes: the host's text and the nonce", () => {
    for (const c of signed.loginData) assert.equal(hex(packLoginData(c.rootHost, c.nonce)), c.packed, JSON.stringify(c));
});

test("a nonce that is not a whole number of 32 bits, and a text that is not well formed, are not packed", () => {
    assert.throws(() => packLoginData("psibase.io", 0x1_0000_0000), /nonce/);
    assert.throws(() => packLoginData("psibase.io", -1), /nonce/);
    assert.throws(() => packLoginData("psibase.io", 1.5), /nonce/);
    // Half of a pair of UTF-16 units is no character: it has no bytes of its own.
    assert.throws(() => packLoginData("psibase\ud800.io", 0), /rootHost/);
});

test("the outer record is a packed transaction and its proofs, as bytes written out by hand", () => {
    // An empty transaction: the size of its fixed part (21), a header of 13 zero bytes, the offsets of its two lists (21 and 21: no action, no claim).
    const transaction = "15000000" + "00".repeat(13) + "15000000" + "15000000";
    // The record: the size of its fixed part (8: two offsets; subjectiveData, absent, is not written), the transaction at 8,
    // the proofs at 8 + 25 = 33. Then the transaction; then the proofs: one offset each from the list's start (8 and 10),
    // the two bytes of the first, and nothing for the second, which is empty.
    const written = "08000000" + "08000000" + "21000000" + transaction + "08000000" + "0a000000" + "ccdd";
    assert.equal(hex(packSignedTransaction(bytes(transaction), [bytes("ccdd"), new Uint8Array(0)])), written);
    // No proof: the list is no bytes.
    assert.equal(hex(packSignedTransaction(bytes(transaction), [])), "08000000" + "08000000" + "21000000" + transaction);
});

test("the outer record packs to the file's bytes: every case of its list (no proof, one, two, an empty one, an empty one before another)", () => {
    for (const c of signed.signedTransaction) assert.equal(hex(packSignedTransaction(bytes(c.transaction), c.proofs.map(bytes))), c.packed, c.name);
});

// ---- the outer record, read back: the twin of `packSignedTransaction`, held to the same list of the file ----

test("the outer record is read from the file's bytes: the packed transaction and the proofs of every case of its list, as bytes", () => {
    for (const c of signed.signedTransaction) {
        const read = readSignedTransaction(bytes(c.packed));
        assert.ok(read.transaction instanceof Uint8Array && read.proofs.every((proof) => proof instanceof Uint8Array), c.name);
        assert.deepEqual({ transaction: hex(read.transaction), proofs: read.proofs.map(hex) }, { transaction: c.transaction, proofs: c.proofs }, c.name);
    }
});

test("what is packed is read back and packs again to the same bytes; the record does not look inside the transaction it carries", () => {
    // Made up: bytes that are no transaction (the record does not look inside), no proof and several, empty ones first, between and last.
    const made = [
        { transaction: "", proofs: [] },
        { transaction: "ff", proofs: [""] },
        { transaction: "0102030405", proofs: ["", "", "aa"] },
        { transaction: "5a".repeat(300), proofs: ["11".repeat(64), "", "22".repeat(300), ""] },
        ...signed.signedTransaction.map((c) => ({ transaction: c.transaction, proofs: c.proofs })),
    ];
    for (const c of made) {
        const packed = packSignedTransaction(bytes(c.transaction), c.proofs.map(bytes));
        const read = readSignedTransaction(packed);
        assert.deepEqual({ transaction: hex(read.transaction), proofs: read.proofs.map(hex) }, c);
        assert.equal(hex(packSignedTransaction(read.transaction, read.proofs)), hex(packed));
    }
});

test("the outer record is read where it lies in a larger buffer, and what is read is its own bytes, not a view of what was given", () => {
    const c = signed.signedTransaction.find((one) => one.proofs.length === 2);
    const packed = bytes(c.packed);
    // The record between other bytes of one buffer.
    const within = Uint8Array.from([0xee, 0xee, 0xee, ...packed, 0xee, 0xee]).subarray(3, 3 + packed.length);
    const read = readSignedTransaction(within);
    within.fill(0);
    assert.deepEqual({ transaction: hex(read.transaction), proofs: read.proofs.map(hex) }, { transaction: c.transaction, proofs: c.proofs });
});

// What `packSignedTransaction` could not have written is no signed transaction. A record has no lengths: each member ends
// where the next begins, and the last where the bytes end. So a byte after the last proof is a byte of that proof, and
// the bytes that are too many are those that are no member's: after a record with no proof, before the transaction,
// in a list's table. One test for each, so that a reader that lets one through shows which.
const place = (n) => Uint8Array.of(n & 0xff, (n >> 8) & 0xff, (n >> 16) & 0xff, n >>> 24);
const notSigned = () => {
    const [none, one, two] = [0, 1, 2].map((proofs) => signed.signedTransaction.find((c) => c.proofs.length === proofs && c.proofs.every((proof) => proof !== "")));
    const record = (c) => bytes(c.packed);
    const transaction = (c) => bytes(c.transaction);
    /** The proofs of a case as they are packed: what follows the fixed part (12 bytes with its heading) and the transaction. */
    const list = (c) => record(c).subarray(12 + transaction(c).length);
    /** The record of a case with other places in its fixed part: the transaction's and the proofs', counted from the fixed part's start. */
    const placed = (c, transactionAt, proofsAt, between = []) => Uint8Array.from([...place(8), ...place(transactionAt), ...place(proofsAt), ...between, ...transaction(c), ...list(c)]);
    /**
     * A case with the record's third member, `subjectiveData`, as the format writes it (external/psio/docs/pssz-spec.md,
     * 5.1.1 and 5.5.2): a fixed part of 12, three places, and after the proofs one byte (1: present, 0: absent) and the member.
     */
    const withSubjective = (c, member) => {
        const proofsAt = 12 + transaction(c).length;
        return Uint8Array.from([...place(12), ...place(12), ...place(proofsAt), ...place(proofsAt + list(c).length), ...transaction(c), ...list(c), ...member]);
    };
    const proofsAt = (c) => 8 + transaction(c).length;
    return {
        nothing: new Uint8Array(0),
        "cut inside its fixed part": record(one).subarray(0, 11),
        "a heading that says another size of the fixed part than its two places": Uint8Array.from([...place(12), ...record(one).subarray(4)]),
        // `Some([[9; 8]])`: a list of one item of 8 bytes. A pushed transaction has the member absent.
        "it carries subjectiveData": withSubjective(one, [1, ...place(4), 9, 9, 9, 9, 9, 9, 9, 9]),
        "subjectiveData written out as absent (absent is not written)": withSubjective(one, [0]),
        "a spare byte before the transaction": placed(one, 9, proofsAt(one) + 1, [0xee]),
        "the proofs' place before the transaction's": placed(one, 8, 4),
        "the proofs' place beyond the end of the bytes": placed(none, 8, proofsAt(none) + 1),
        "one byte after a record with no proof": Uint8Array.from([...record(none), 0]),
        // A list of no proof is no bytes: four zero bytes are not "no place".
        "four zero bytes after a record with no proof": Uint8Array.from([...record(none), 0, 0, 0, 0]),
        // A table of 6 bytes: one place and a half.
        "a list whose table is not a whole number of places": Uint8Array.from([...record(none), ...place(6), ...place(8)]),
        "a list whose second place is before its first": Uint8Array.from([...record(two).subarray(0, 12 + transaction(two).length), ...place(8), ...place(4), ...list(two).subarray(8)]),
        "a list whose second place is beyond the end of the bytes": Uint8Array.from([
            ...record(two).subarray(0, 12 + transaction(two).length),
            ...place(8),
            ...place(list(two).length + 1),
            ...list(two).subarray(8),
        ]),
    };
};
for (const [what, packed] of Object.entries(notSigned()))
    test(`no signed transaction: ${what}`, () => assert.throws(() => readSignedTransaction(packed), /^Error: not a packed signed transaction$/));

// ---- signed-transaction.json: the head a signer reads (claims.md, section 8) ----

const headOf = (c) => ({
    headNum: c.headNum,
    headTime: BigInt(c.headTime),
    refBlockIndex: c.refBlockIndex,
    refBlockNum: c.refBlockNum,
    refBlockId: bytes(c.refBlockId),
    isFinal: c.isFinal,
    claimGasLimit: BigInt(c.claimGasLimit),
    claimGasSetup: BigInt(c.claimGasSetup),
});

test("the head a signer reads is read from the file's 67 bytes", () => {
    for (const c of signed.signingHead) assert.deepEqual(readSigningHead(bytes(c.packed)), headOf(c), c.name);
});

test("a head that gained members is read by the size it states: the known members, and the rest is passed over", () => {
    const c = signed.signingHead[0];
    // The size 70 in place of 66, and 4 bytes of members this reader does not know after the known ones.
    assert.deepEqual(readSigningHead(Uint8Array.from([70, ...bytes(c.packed).subarray(1), 9, 9, 9, 9])), headOf(c));
});

test("bytes that are not a signing head are refused", () => {
    const head = bytes(signed.signingHead[0].packed);
    const notOne = {
        nothing: new Uint8Array(0),
        "one byte short of the size it states": head.subarray(0, 66),
        "a size under the known members": Uint8Array.from([65, ...head.subarray(1)]),
        "a size beyond its bytes": Uint8Array.from([67, ...head.subarray(1)]),
        // The mark is the byte after the 32 of the id: 1 + 4 + 8 + 1 + 4 + 32 = 50.
        "a final mark that is neither 0 nor 1": Uint8Array.from([...head.subarray(0, 50), 2, ...head.subarray(51)]),
    };
    for (const [what, packed] of Object.entries(notOne)) assert.throws(() => readSigningHead(packed), /not a packed signing head/, what);
});

test("bytes beyond the size a head states are not a head: its length is exactly one byte and that size", () => {
    const head = bytes(signed.signingHead[0].packed);
    // One byte after the 67.
    assert.throws(() => readSigningHead(Uint8Array.from([...head, 0])), /not a packed signing head/);
    // A head that gained 4 bytes of members and says so (70), and one byte after them.
    assert.throws(() => readSigningHead(Uint8Array.from([70, ...head.subarray(1), 9, 9, 9, 9, 0])), /not a packed signing head/);
});

test("a head that contradicts itself is refused: an index that does not name its block, an id that is not its block's", () => {
    const head = bytes(signed.signingHead[0].packed);
    // Under the head 390 the index 4 names block 388, and the head says 387 (the index is the byte at 1 + 4 + 8 = 13).
    assert.throws(() => readSigningHead(Uint8Array.from([...head.subarray(0, 13), 4, ...head.subarray(14)])), /index does not name its block/);
    // A block's id begins with its number, most significant byte first: here 388 (00000184) where the block is 387.
    assert.throws(() => readSigningHead(Uint8Array.from([...head.subarray(0, 18), 0, 0, 1, 0x84, ...head.subarray(22)])), /id does not begin with its number/);
});

// ---- the block an index names (claims.md, section 4) ----

test("an index names the block the file says: every head and index of its list", () => {
    for (const c of signed.namedBlock) assert.equal(namedBlock(c.head, c.refBlockIndex), c.names, `head ${c.head}, index ${c.refBlockIndex}`);
});

// Which block a node names in the head it answers is the node's business (the file's list `headNamed`); a signer
// only reads the answer. What this reader holds an answer to is that its index names its block under its own head.
test("the block a node names for a head is the one its index names under that head: every case of the file's list", () => {
    for (const c of signed.headNamed) assert.equal(namedBlock(c.headNum, c.refBlockIndex), c.refBlockNum, c.name);
});

// And the RULE itself, by walking the record a node keeps as its chain grows: every block is written to the slot
// of its low 7 bits; a multiple of 8,192 also to the old slot of the low 7 bits of its number / 8,192; and the
// chain's first block (2) stands in the first old slot (index 128) until block 1,048,576 takes it.

test("an index names the block the node's record holds for it: every index, as the chain grows", () => {
    const slots = new Map();
    const stops = new Set([8191, 8192, 8193, 16383, 16384, 24576, 1048575, 1048576, 1048577, 1056768, 2097152]);
    for (let head = 2; head <= 2097152; head++) {
        slots.set(head & 0x7f, head);
        if (head % 8192 === 0) slots.set(0x80 | ((head / 8192) & 0x7f), head);
        if (head === 2) slots.set(0x80, 2);
        if (head < 400 || stops.has(head)) for (let index = 0; index < 256; index++) assert.equal(namedBlock(head, index), slots.get(index) ?? null, `head ${head}, index ${index}`);
    }
});

test("the chain's first block stands in the first old slot until block 1,048,576 takes it, and in no other", () => {
    assert.equal(namedBlock(2, 128), 2);
    assert.equal(namedBlock(1048575, 128), 2);
    assert.equal(namedBlock(1048576, 128), 1048576);
    assert.equal(namedBlock(8191, 129), null);
});

test("an index is one byte, and no chain has a head below its first block", () => {
    assert.throws(() => namedBlock(387, 256), /index/);
    assert.throws(() => namedBlock(1, 128), /the first block of a chain is 2/);
});

// ---- claim-gas.json ----

const recordOf = (c) => ({
    limit: BigInt(c.limit),
    setup: BigInt(c.setup),
    previousLimit: BigInt(c.previousLimit),
    previousSetup: BigInt(c.previousSetup),
    changeBlock: c.changeBlock,
});

test("the value of a 16-bit pattern, up to the top", () => {
    assert.equal(BUDGET_TOP, gas.top);
    for (const c of gas.value) assert.equal(budgetValue(c.pattern), c.value, `pattern ${c.pattern}`);
});

test("the gas of a pattern for a limit: that share of it, rounded down", () => {
    for (const c of gas.gas) assert.equal(String(budgetGas(BigInt(c.limit), c.pattern)), c.gas, `limit ${c.limit}, pattern ${c.pattern}`);
    assert.throws(() => budgetGas(-1n, 1), /limit/);
});

test("the smallest pattern whose gas covers a need; none where the whole limit does not", () => {
    for (const c of gas.smallest) assert.equal(smallestBudget(BigInt(c.limit), BigInt(c.needed)), c.pattern, `limit ${c.limit}, needed ${c.needed}`);
    // The last pattern is exactly the limit.
    assert.equal(smallestBudget(1_000_000_000n, 1_000_000_000n), 0xffff);
});

test("a transaction is held to the pair in force at the block it names; with no block named the answer is the current pair", () => {
    for (const c of gas.inForce)
        assert.deepEqual(pairInForce(recordOf(c), c.namedBlock), { limit: BigInt(c.limitInForce), setup: BigInt(c.setupInForce) }, `${c.record}, block ${c.namedBlock}`);
});

test("the pair may change only if it never changed or its last change is 1,048,576 blocks back", () => {
    assert.equal(BUDGET_REACH, gas.reach);
    for (const c of gas.change) assert.equal(pairMayChange(recordOf(c), c.block) ? "accepted" : "refused", c.outcome, c.name);
});

test("the sums over a transaction's claims: what is refused, and what an accepted one is billed", () => {
    for (const c of gas.budget) {
        const said = budgetOutcome(BigInt(c.limit), BigInt(c.setup), c.claimBudget, c.used.map(BigInt));
        assert.equal(String(said.gas), c.gas, c.name);
        assert.equal(said.refused === null ? "accepted" : `refused: ${said.refused}`, c.outcome, c.name);
        assert.equal(said.billed === null ? null : String(said.billed), c.billed, c.name);
    }
});

test("a signer states the smallest budget that covers a setup and the need of each claim; with no claim, 0", () => {
    const limit = 1_000_000_000n;
    const setup = 50_000n;
    assert.equal(claimBudgetFor(limit, setup, []), 0);
    // (The file's "two claims, exactly two setups" and "one claim, to the last unit".)
    assert.equal(claimBudgetFor(limit, setup, [0n, 0n]), 105);
    assert.equal(claimBudgetFor(limit, setup, [350_567n]), 420);
    assert.equal(claimBudgetFor(limit, setup, [limit]), null);
});

test("what one signature check needs is the document's provisional number, and the budget for so many signatures follows from it and the head's pair", () => {
    // doc/consensus/claims-build.md, 2.6: "what one signature check needs, for every standard checker, 50,000,000".
    assert.equal(SIGNATURE_CHECK_GAS, 50_000_000n);
    // A head's pair (the node's default pair of the same paragraph; a signer reads it from the head, never from here).
    const limit = 4_294_967_296n;
    const setup = 100_000n;
    assert.equal(signatureBudget(limit, setup, 0), 0);
    // One key: 50,100,000 of 4,294,967,296 is 12,230.7 parts of 1,048,512, so the value 12,231, which is the pattern 12231.
    assert.equal(signatureBudget(limit, setup, 1), 12231);
    // Two keys: 100,200,000 is 24,461.4 parts; values there go by twos, so 24,462 = (8192 + 4039) << 1: the pattern 0x4000 + 4039.
    assert.equal(signatureBudget(limit, setup, 2), 0x4000 + 4039);
    // A limit that covers one check and its setup, and not two: nothing is stated for two.
    assert.equal(signatureBudget(100_000_000n, setup, 2), null);
    assert.throws(() => signatureBudget(limit, setup, -1), /signatures/);
});

test("hash mode's seconds ahead of the head's time are the libraries' one number", () => {
    // The Rust library's Tapos::HASH_SIGN_AHEAD_SECONDS; the chain takes no hash-mode transaction that expires more than 10 seconds after the block that takes it.
    assert.equal(HASH_SIGN_AHEAD_SECONDS, 8);
});

// ---- code-id.json ----

test("the id of code is the first 8 bytes of the hash of its bytes, written as 16 hex digits", async () => {
    for (const c of code.ids) {
        assert.equal(hex(await codeHash(bytes(c.code))), c.codeHash, c.name);
        assert.equal(codeIdHex(codeId(bytes(c.codeHash))), c.codeId, c.name);
        assert.deepEqual([...codeIdOfHex(c.codeId)], [...bytes(c.codeHash)].slice(0, 8), c.name);
    }
});

test("an id is 8 bytes of a hash of 32, and its text is 16 hex digits", () => {
    const one = code.ids[0];
    assert.throws(() => codeId(bytes(one.codeId)), /a code hash is 32 bytes/);
    assert.throws(() => codeIdHex(bytes(one.codeHash)), /a code id is 8 bytes/);
    assert.throws(() => codeIdOfHex(one.codeHash), /a code id is 16 hex digits/);
    assert.throws(() => codeIdOfHex(one.codeId.slice(0, 15) + "g"), /a code id is 16 hex digits/);
});

test("an id is bound for good: the same code again is accepted, other code and the zero id are refused", () => {
    for (const c of code.binding) {
        const said = bindCode(c.bound === null ? null : bytes(c.bound.codeHash), bytes(c.put));
        assert.equal(said.accepted ? "accepted" : "refused", c.outcome, c.name);
        assert.equal(said.bound === null ? null : hex(said.bound), c.after === null ? null : c.after.codeHash, c.name);
    }
});
