// WHICH CODE CHECKS A KEY NOW (gofractally/psibase#3275; doc/consensus/claims.md).
//
// A claim names its checker by the hash of its CODE (transaction-bytes.ts
// `codeHash`: all 32 bytes), not by the account that holds the code. A key
// that NO AUTH SERVICE HAS STORED for an account (a new account's key
// proven for the first time, an invitation's or a credential's key, a
// recovery key) is claimed with the hash of the code that the default
// checker ACCOUNT of the key's type holds NOW. Every host answers that at
// `GET /common/checkers`, to anybody, as bytes:
//
//   Checkers = Checker, Checker, ...   40 bytes each, nothing before, between or after
//   Checker  = account (a 64-bit number), codeHash (32 bytes)
//
// one entry for each of the chain's checker accounts that holds code the
// chain runs, in the table's order. The HOST lists only what the chain
// itself counts as a key checker, so a reader asks nothing more of an
// entry; and a checker's hash is read HERE AND NOWHERE ELSE: an account's
// name alone says nothing, anybody can make an account a chain lacks. An
// account with no entry: this chain cannot check that type of key, and
// nothing is signed with one.
//
// (A key an auth service HAS stored is claimed with the checker the
// account's record holds beside that key, not with this reading.)
//
// A SIGNER READS IT WITH THE HEAD (tapos.ts `fetchHead`): after the person
// said yes, once for one signing, and builds, signs and sends for that one
// answer. NOTHING OF IT IS KEPT from one transaction to the next: the code
// an account holds may be replaced at any block, so a hash is never built
// into a program and never remembered.
//
// THE FIXED FORM IS READ BY PLACE (the head is not: the format library's
// reader reads it, signing-head.ts): through a DataView, in ONE function
// (`readCheckers`), with the length held strictly, so that there is one
// way to write a list. It is held to doc/consensus/vectors/checkers.json
// (test/checkers.test.mjs), the file the terminal's reader is held to. This
// module imports nothing: a page that wants only this takes this file.
//
// ONE REQUEST PATH (`fetchCheckersBytes`): whoever asks a host for the list
// asks through it. A page reads what comes (`fetchCheckers`); the
// supervisor's host hands the same bytes on unread to a client plugin
// (`key_checkers`), which reads them itself.

/** One entry of the list: a checker account, by its number, and the hash of the code it holds now (32 bytes, in order). */
export type Checker = { account: bigint; codeHash: Uint8Array };

/** The size of one entry: the account's number and the hash. */
const CHECKER_BYTES = 40;

/**
 * THE LIST'S FRAMING, in this one place: the bytes of the entries of a packed list. The packer writes a list of
 * records that cannot grow as the records alone, one after another, with nothing in front of them and nothing
 * after: so the entries are all of the bytes, and an empty list is no bytes at all.
 */
const entriesOf = (packed: Uint8Array): Uint8Array => packed;

/**
 * The list from its packed bytes: the entries, 40 bytes each, the
 * account's number (least significant byte first) and then the hash, and
 * nothing else. Throws on bytes whose length is no multiple of 40 (a byte
 * short, a byte more), and REFUSES THE WHOLE LIST for a hash of 32 zero
 * bytes (it names no code; a hash with any other byte names code, its
 * first bytes zero or not) and for an account that is listed twice. Two
 * accounts that hold the same code have the same hash: that is a list. No
 * bytes are the empty list: this chain has no key checker, and every
 * `checkerOf` of it refuses. An account this reader's caller does not know
 * is kept, and never looked up.
 */
export const readCheckers = (packed: Uint8Array): Checker[] => {
    const entries = entriesOf(packed);
    if (entries.length % CHECKER_BYTES !== 0) throw new Error("not a packed list of checkers: the length is no multiple of 40");
    const view = new DataView(entries.buffer, entries.byteOffset, entries.byteLength);
    const checkers: Checker[] = [];
    const listed = new Set<bigint>();
    for (let at = 0; at < entries.length; at += CHECKER_BYTES) {
        const account = view.getBigUint64(at, true);
        const codeHash = entries.slice(at + 8, at + CHECKER_BYTES);
        if (codeHash.every((byte) => byte === 0)) throw new Error("a checker whose hash is 32 zero bytes, which name no code");
        if (listed.has(account)) throw new Error("a checker account listed twice");
        listed.add(account);
        checkers.push({ account, codeHash });
    }
    return checkers;
};

/** What is said of a host that has no such path (its 404): its own outcome, not an answer that could not be read. */
export const NO_CHECKERS_HERE = "this network does not say which code checks a key";
const NO_CHECKERS = "the network did not say which code checks a key";

/** Where every host answers the list. */
export const CHECKERS_PATH = "/common/checkers";
/** What a host answers the list as: bytes. */
const BYTES = "application/octet-stream";

/**
 * What a host ANSWERED in place of the list, as data beside the words of the error that carries it: the answer's
 * `status`; its content `type` as the host wrote it ("": it gave none); and what its body `said`, as text, where
 * the status is not 200 (of a 200 that is not bytes the body is not read). An error without them (what `fetch`
 * threw) is of a host that was not reached.
 */
export type NotTheCheckers = { status: number; type: string; said: string };

/**
 * THE ONE REQUEST FOR THE LIST, and the test of what came: `GET /common/checkers` of the host at `baseUrl` (this
 * page's own if empty), asked for as bytes, never answered from a cache, with nothing of the asker in it. Gives
 * THE BODY AS THE HOST GAVE IT, UNREAD, and only for status 200 with the content type of bytes. AN ANSWER OF NO
 * BYTES IS AN ANSWER (the empty list): what tells it from an answer that did not come is the status and the
 * content type, so both are held. Throws `NO_CHECKERS_HERE` where the host has no such path (404); that the
 * network did not say, with the status, for any other answer but 200; and the same for a 200 that is not bytes:
 * each with what the host answered (`NotTheCheckers`). Nothing is put in the place of an answer that did not come.
 */
export const fetchCheckersBytes = async (baseUrl = ""): Promise<Uint8Array> => {
    const reply = await fetch(baseUrl.replace(/\/+$/, "") + CHECKERS_PATH, { cache: "no-store", headers: { Accept: BYTES } });
    const type = reply.headers.get("Content-Type") ?? "";
    const not = (words: string, said: string) => Object.assign(new Error(words), { status: reply.status, type, said } satisfies NotTheCheckers);
    if (reply.status !== 200) {
        let said = "";
        try {
            said = await reply.text();
        } catch {
            // (A body that cannot be read said nothing.)
        }
        throw not(reply.status === 404 ? NO_CHECKERS_HERE : `${NO_CHECKERS} (${reply.status})`, said);
    }
    if (type.split(";")[0].trim().toLowerCase() !== BYTES) throw not(`${NO_CHECKERS}: its answer is not bytes`, "");
    return new Uint8Array(await reply.arrayBuffer());
};

/**
 * Asks the host at `baseUrl` (this page's own if empty) which code checks a key now: that one request
 * (`fetchCheckersBytes`), asked anew for every signing, and its bytes read as the packed list. Throws what the
 * request throws; and that the network did not say, with the reason, for bytes that are not the packed list or
 * a list that is refused. There is no other source of a checker's hash, and none is put in its place.
 */
export const fetchCheckers = async (baseUrl = ""): Promise<Checker[]> => {
    const packed = await fetchCheckersBytes(baseUrl);
    try {
        return readCheckers(packed);
    } catch (e) {
        throw new Error(`${NO_CHECKERS}: ${(e as Error).message}`);
    }
};

/** What is said where the list has no entry for a checker account: the chain holds no code that checks that type of key. */
export const NO_CHECKER = "this chain cannot check that type of key";

/**
 * The entry of `account` (a checker account's number) in a list read for THIS signing. Throws `NO_CHECKER` where
 * the list has none: nothing is signed then, and no other entry or number takes its place.
 */
export const checkerOf = (checkers: readonly Checker[], account: bigint): Checker => {
    const found = checkers.find((checker) => checker.account === account);
    if (!found) throw new Error(NO_CHECKER);
    return found;
};

/**
 * Which of two kinds a reading that failed with `e` is, for what a page tells a person. True: THIS NETWORK CANNOT
 * (it has no list, `NO_CHECKERS_HERE`, or its list has no entry for the key's type, `NO_CHECKER`), and asking again
 * does not mend it. False: the network DID NOT ANSWER as it should (no answer, another status, an answer that is not
 * the list), and asking again may be answered.
 */
export const cannotCheckHere = (e: unknown): boolean => {
    const said = e instanceof Error ? e.message : undefined;
    return said === NO_CHECKERS_HERE || said === NO_CHECKER;
};
