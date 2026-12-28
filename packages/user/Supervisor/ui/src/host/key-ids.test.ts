// THE HASHES A KEY'S CLAIM MAY CARRY, as the host reads them for a check (./key-ids.ts; gofractally/psibase#3275): the
// hashes the network's list of key checkers holds now, and the hashes the sender's own record holds beside a key. The
// list's cases are the vector file's (doc/consensus/vectors/checkers.json: read, not copied), and code with its hash
// is code-hash.json's `codes`.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { type Checker, NO_CHECKERS_HERE, readCheckers } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { recordRequest } from "../auth-record";
import { hashText, storedChecker } from "../stored-checker";
import { NO_RECORD_READ, keyClaimHashes, readCodeHash, readKeyHashes } from "./key-ids";

type Case = { name: string; packed: string; outcome: string; entries: { account: string; codeHash: string }[] };
const vectors = (name: string) => JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors", name), "utf8"));
/** The case of a list that has this name; a name the file does not hold is red here. */
const named = <T extends { name: string }>(cases: T[], name: string): T => {
    const one = cases.find((c) => c.name === name);
    if (!one) throw new Error(`the file holds no case named "${name}"`);
    return one;
};
const file = vectors("checkers.json") as { cases: Case[] };
/** Code and the hash of it, and the made-up hashes of the cases that enter code (doc/consensus/vectors/code-hash.json: read, not copied). */
const hashed = vectors("code-hash.json") as { codes: { name: string; code: string; codeHash: string }[]; entry: { cases: { name: string; codeHash: string }[] } };
const codes = hashed.codes;
const ACCEPTED = file.cases.filter((c) => c.outcome === "accepted");
const bytesOf = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** The file's list of the three default checkers: what the node answers in these tests unless one says otherwise. */
const SOME = named(file.cases, "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes");
const LISTED: Checker[] = readCheckers(bytesOf(SOME.packed));
/**
 * TWO HASHES WHOSE FIRST EIGHT BYTES ARE ZERO, each made up by its file, and not the same: each names code as any
 * other hash does, and the two are two. (The list's is verify-r1's with those bytes set to zero.)
 */
const ZERO_AT_ITS_BEGINNING = "a hash whose first eight bytes are zero (made up): it names code as any other does";
const ZERO_FIRST = named(file.cases, ZERO_AT_ITS_BEGINNING).entries.find((entry) => entry.codeHash.startsWith("00".repeat(8)))!.codeHash;
const ZERO_FIRST_TOO = named(hashed.entry.cases, ZERO_AT_ITS_BEGINNING).codeHash;
/**
 * A record's answer as the auth service gives it: the bytes of packages/system/AuthSig/test/vectors/record-pql.json
 * (read, not copied), by the account of the case. erin: an owner key stored with a checker of decimal digits only;
 * carol: owner keys that were replaced; dave: a change that waits; nobody: no record.
 */
const RECORDS = (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: { account: string; answer: string }[] }).cases;
const answerOf = (account: string) => bytesOf(RECORDS.find((c) => c.account === account)!.answer);
const hexOf = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
/**
 * HELD, NOT RED. The records of record-pql.json still answer, beside each key, a checker of the width before the
 * whole hash, and the seam (../stored-checker.ts) takes 32 bytes and nothing shorter: that a record's checker
 * reaches the set through the seam cannot be shown from that file. Each such test is SKIPPED UNDER ITS OWN NAME,
 * with this reason in its name, and with what turns it back: THE FILE MADE AGAIN BY ITS MAKER, the service's own
 * test (packages/system/AuthSig/test/src/AuthSig-pql-test.cpp), which writes it from the running service; nobody
 * writes it by hand. The test is turned back in the commit that follows the file's. What the file's records hold
 * beside their keys, written out below, follows the file then too.
 */
const HELD = "HELD: record-pql.json still holds checkers of eight bytes; turned back when its maker, AuthSig's test AuthSig-pql-test.cpp, has written the file again from the running service";
const held = (name: string, body: () => Promise<void>) => it.skip(`${name} [${HELD}]`, body);
const [P256, K1, OTHER, DIGITS] = ["98a79e4eef215b72", "93a44bbb96c75121", "191c49b64864b6ba", "1234567890123456"].map(bytesOf);

describe("the hashes a key's claim may carry: one function for the list and the sender's record (`keyClaimHashes`)", () => {
    it("EACH LISTED HASH IS THE VECTOR'S, WHOLE: all 64 digits of the file's `codeHash`, for every list the file accepts; a hash two accounts hold is there once, and a hash whose first eight bytes are zero as any other", () => {
        for (const c of ACCEPTED) expect(keyClaimHashes(readCheckers(bytesOf(c.packed)), []), c.name).toEqual([...new Set(c.entries.map((entry) => entry.codeHash))]);
    });
    it("what the sender's record holds beside a key is added THROUGH THE SEAM (stored-checker.ts), WHOLE: two hashes that share their first eight bytes are two; what the record gave no checker for adds nothing", () => {
        const beside = [ZERO_FIRST, ZERO_FIRST_TOO].map(bytesOf);
        const seam = beside.map((one) => hashText(storedChecker(one)!));
        expect(seam).toEqual([ZERO_FIRST, ZERO_FIRST_TOO]);
        expect(keyClaimHashes(LISTED, beside)).toEqual([...keyClaimHashes(LISTED, []), ZERO_FIRST, ZERO_FIRST_TOO]);
        // (What is no 32 bytes adds nothing: a checker account's name, a hash as text, the last eight bytes of a hash, a
        // hash one byte short, one byte more; and 32 zero bytes, which name no code. The same hash twice is there once.)
        const whole = bytesOf(ZERO_FIRST_TOO);
        const nothing = [undefined, null, 7, "", "verify-k1", ZERO_FIRST_TOO, {}, whole.subarray(24), whole.subarray(1), Uint8Array.of(...whole, 9), new Uint8Array(32)];
        expect([keyClaimHashes([], nothing), keyClaimHashes([], [whole, bytesOf(ZERO_FIRST_TOO)])]).toEqual([[], [ZERO_FIRST_TOO]]);
    });
});

describe("read for a check: the node's list, and the sender's record of the auth service (`readKeyHashes`)", () => {
    const asked = (answer: Uint8Array | undefined, log: [string, string][] = []) => ({
        log,
        ask: async (service: string, request: Uint8Array) => {
            log.push([service, hexOf(request)]);
            return answer;
        },
    });
    const none = async (): Promise<Checker[]> => [];
    held("asks the list, then the record of THE SENDER and nobody else, and answers both readings' hashes", async () => {
        const node = asked(answerOf("erin"));
        const hashes = await readKeyHashes("erin", node.ask, async () => LISTED);
        expect(hashes).toEqual(keyClaimHashes(LISTED, [DIGITS, P256]));
        expect(hashes).toContain(hashText(DIGITS));
        expect(node.log).toEqual([["auth-sig", hexOf(recordRequest("erin"))]]);
    });
    held("EVERY KEY OF THE RECORD COUNTS: an owner key that was replaced, with a hash the list holds no more", async () => {
        // (carol's two replaced owner keys were stored each with its own checker; the list here holds neither.)
        expect(await readKeyHashes("carol", asked(answerOf("carol")).ask, none)).toEqual([P256, K1].map(hashText));
    });
    held("and the two keys of a change that waits", async () => {
        expect(await readKeyHashes("dave", asked(answerOf("dave")).ask, none)).toEqual([P256, OTHER].map(hashText));
    });
    it("an account the auth service holds no record of has no stored key: the list's hashes alone", async () => {
        expect(await readKeyHashes("nobody", asked(answerOf("nobody")).ask, async () => LISTED)).toEqual(keyClaimHashes(LISTED, []));
    });
    it("a record that could not be read is not 'no record': it is said, and nothing is answered", async () => {
        const said = (text: string) => new TextEncoder().encode(text);
        const whole = answerOf("erin");
        // (Nothing; no bytes; text; the old text form's "no record"; a refusal; a service of another form; an answer cut short.)
        for (const answer of [undefined, new Uint8Array(0), said("<html>"), said(JSON.stringify({ data: { account: null } })), Uint8Array.of(1, ...said("no")), Uint8Array.of(2), whole.subarray(0, whole.length - 1)])
            await expect(readKeyHashes("erin", asked(answer).ask, async () => LISTED), answer && hexOf(answer).slice(0, 24)).rejects.toThrow(new RegExp(`^${NO_RECORD_READ}$`));
        expect(NO_RECORD_READ).toBe("the account's record could not be read");
    });
    it("a node that could not be asked is said in the asker's own words", async () => {
        const down = async (): Promise<Uint8Array> => {
            throw new Error("the node is away");
        };
        await expect(readKeyHashes("erin", down, async () => LISTED)).rejects.toThrow(/^the node is away$/);
    });
    it("a list that could not be read is said in the reader's own words, and the record's hashes do not stand in for it", async () => {
        const failed = async (): Promise<Checker[]> => {
            throw new Error(NO_CHECKERS_HERE);
        };
        await expect(readKeyHashes("erin", asked(answerOf("erin")).ask, failed)).rejects.toThrow(new RegExp(`^${NO_CHECKERS_HERE}$`));
    });
    held("READ EACH TIME: an answer that changed is the one given, of the list and of the record", async () => {
        let listed = LISTED;
        let answer = answerOf("erin");
        const read = () => readKeyHashes("erin", async () => answer, async () => listed);
        const first = await read();
        listed = LISTED.slice(0, 1);
        const second = await read();
        answer = answerOf("dave");
        const third = await read();
        expect([first, second, third]).toEqual([keyClaimHashes(LISTED, [DIGITS, P256]), keyClaimHashes(LISTED.slice(0, 1), [DIGITS, P256]), keyClaimHashes(LISTED.slice(0, 1), [P256, OTHER])]);
    });
    it("READ EACH TIME: a list that changed is the one given, at every asking", async () => {
        let listed = LISTED;
        const read = () => readKeyHashes("nobody", async () => answerOf("nobody"), async () => listed);
        const first = await read();
        listed = LISTED.slice(0, 1);
        expect([first, await read()]).toEqual([LISTED.map((checker) => hashText(checker.codeHash)), [hashText(LISTED[0]!.codeHash)]]);
    });
});

describe("the hash of the code the account an app's plugin named holds now (`readCodeHash`): what the host writes into a claim of evidence", () => {
    type Row = Record<string, unknown> | null;
    /** `setcode` as a host asks it: a row for each account that has one, and of a row EXACTLY THE MEMBERS THE QUESTION NAMES. */
    const setcode = (rows: Record<string, Row>, log: [string, string][] = []) => ({
        log,
        ask: async (service: string, query: string) => {
            log.push([service, query]);
            const asked = /^\{ code\(account: "([^"]*)"\) \{ ([a-zA-Z ]+) \} \}$/.exec(query);
            if (service !== "setcode" || !asked) return undefined;
            const row = rows[asked[1]!];
            return JSON.stringify({ data: { code: row ? Object.fromEntries(asked[2]!.split(" ").map((member) => [member, row[member]])) : null } });
        },
    });
    const ONE = codes[0]!;
    /** What was read, or why nothing was, in the reader's words. */
    const refusal = (rows: Record<string, Row>, account = "bridgev") =>
        readCodeHash(account, setcode(rows).ask).then(
            (hash) => `read ${hashText(hash)}`,
            (e: Error) => e.message,
        );

    it("THE READER GIVES THE VECTOR'S HASH, WHOLE: all 32 bytes of the hash of each of the file's `codes`, in order, whichever case the node writes the digits in", async () => {
        const read = async (codeHash: string) => hashText(await readCodeHash("bridgev", setcode({ bridgev: { codeHash, vmType: 0 } }).ask));
        for (const code of codes) expect([await read(code.codeHash), await read(code.codeHash.toUpperCase())], code.name).toEqual([code.codeHash, code.codeHash]);
    });
    it("NO FLAG IS ASKED, AND AN ACCOUNT WITH NO FLAG IS TAKEN: the question names the account as the plugin named it and two members, the code's hash and its kind", async () => {
        const node = setcode({ "bridge+255": { codeHash: ONE.codeHash, vmType: 0, flags: [] } });
        expect([hashText(await readCodeHash("bridge+255", node.ask)), node.log]).toEqual([ONE.codeHash, [["setcode", '{ code(account: "bridge+255") { codeHash vmType } }']]]);
    });
    it("AN ACCOUNT THAT HOLDS NO CODE A CLAIM COULD NAME IS SAID SO: no row, a row without code (32 zero bytes), code of another kind", async () => {
        expect([await refusal({ bridgev: null }), await refusal({ bridgev: { codeHash: "0".repeat(64), vmType: 0 } }), await refusal({ bridgev: { codeHash: ONE.codeHash, vmType: 1 } })]).toEqual([
            "bridgev holds no code",
            "bridgev holds no code",
            "the code of bridgev is of a kind (1) that checks no claim",
        ]);
    });
    it("'HOLDS NO CODE' IS 32 ZERO BYTES AND NOTHING ELSE: the file's hash whose first eight bytes are zero is read as any other, and so is one whose every byte but the last is zero", async () => {
        const butTheLast = `${"00".repeat(31)}01`;
        expect([await refusal({ bridgev: { codeHash: ZERO_FIRST, vmType: 0 } }), await refusal({ bridgev: { codeHash: ZERO_FIRST_TOO, vmType: 0 } }), await refusal({ bridgev: { codeHash: butTheLast, vmType: 0 } })]).toEqual([
            `read ${ZERO_FIRST}`,
            `read ${ZERO_FIRST_TOO}`,
            `read ${butTheLast}`,
        ]);
    });
    it("A ROW THAT COULD NOT BE READ IS NOT 'NO CODE': it is said, and no hash is answered", async () => {
        const unread = "the code of bridgev could not be read";
        for (const answer of [undefined, "", "<html>", "null", "{}", JSON.stringify({ data: null }), JSON.stringify({ data: {} }), JSON.stringify({ errors: [{ message: "no" }], data: { code: null } })])
            await expect(readCodeHash("bridgev", async () => answer), String(answer)).rejects.toThrow(new RegExp(`^${unread}$`));
        // (A row whose members are not what was asked for: a hash that is not 64 hex digits, a kind that is no number.)
        for (const row of [{ codeHash: ONE.codeHash.slice(1), vmType: 0 }, { codeHash: `${ONE.codeHash.slice(2)}zz`, vmType: 0 }, { codeHash: ONE.codeHash.slice(0, 16), vmType: 0 }, { codeHash: 7, vmType: 0 }, { codeHash: ONE.codeHash }, { codeHash: ONE.codeHash, vmType: "0" }, { codeHash: ONE.codeHash, vmType: null }])
            expect(await refusal({ bridgev: row }), JSON.stringify(row)).toBe(unread);
    });
    it("what is no account's name is put into no question: a text that would end the question's own, and the text of a number", async () => {
        const node = setcode({});
        const failed: string[] = [];
        for (const name of ['bridgev") { codeHash } other: code(account: "tokens', "#nxrm5mstz3saa"])
            failed.push(
                await readCodeHash(name, node.ask).then(
                    () => "read",
                    (e: Error) => e.message,
                ),
            );
        const unread = expect.stringMatching(/ could not be read$/);
        expect([failed, node.log]).toEqual([[unread, unread], []]);
    });
    it("READ EACH TIME: the hash of the code the account holds at the second asking is the second answer's", async () => {
        const rows: Record<string, Row> = { bridgev: { codeHash: codes[0]!.codeHash, vmType: 0 } };
        const node = setcode(rows);
        const first = hashText(await readCodeHash("bridgev", node.ask));
        rows.bridgev = { codeHash: codes[1]!.codeHash, vmType: 0 };
        expect([first, hashText(await readCodeHash("bridgev", node.ask)), node.log.length]).toEqual([codes[0]!.codeHash, codes[1]!.codeHash, 2]);
    });
});
