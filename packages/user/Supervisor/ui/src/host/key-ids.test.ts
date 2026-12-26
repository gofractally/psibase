// THE IDS A KEY'S CLAIM MAY CARRY, as the host reads them for a check (./key-ids.ts; gofractally/psibase#3275): the
// ids the network's list of key checkers holds now, and the ids the sender's own record holds beside a key. The
// list's cases are the vector file's (doc/consensus/vectors/checkers.json: read, not copied).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { type Checker, NO_CHECKERS_HERE, readCheckers } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { storedChecker } from "../stored-checker";
import { NO_RECORD_READ, keyClaimIds, readCodeId, readKeyIds } from "./key-ids";

type Case = { name: string; packed: string; outcome: string; entries: { account: string; codeId: string }[] };
const vectors = (name: string) => JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors", name), "utf8"));
const file = vectors("checkers.json") as { cases: Case[] };
/** Code and its id (doc/consensus/vectors/code-id.json: read, not copied), and the hashes the node's rule for stored code is shown with. */
const codes = vectors("code-id.json") as { ids: { name: string; codeHash: string; codeId: string }[]; binding: { bound: unknown; put: string; outcome: string }[] };
const ACCEPTED = file.cases.filter((c) => c.outcome === "accepted");
const bytesOf = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** An id (the number a claim's 8 bytes are read as) written as those 8 bytes, in order. */
const written = (id: bigint) => {
    const out = new Uint8Array(8);
    new DataView(out.buffer).setBigUint64(0, id, true);
    return Array.from(out, (byte) => byte.toString(16).padStart(2, "0")).join("");
};
/** The file's list of the three default checkers: what the node answers in these tests unless one says otherwise. */
const SOME = ACCEPTED.find((c) => c.entries.length === 3)!;
const LISTED: Checker[] = readCheckers(bytesOf(SOME.packed));
/** A record's answer as the auth service's query gives it. */
const record = (owner: unknown, active: unknown) => JSON.stringify({ data: { account: { owner: { verifier: owner }, active: { verifier: active } } } });

describe("the ids a key's claim may carry: one function for the list and the sender's record (`keyClaimIds`)", () => {
    it("THE READER OF AN ID GIVES THE VECTOR'S BYTES: each listed id, as a claim's 8 bytes, is the file's `codeId`; an id two accounts hold is there once", () => {
        for (const c of ACCEPTED) expect(keyClaimIds(readCheckers(bytesOf(c.packed)), []).map(written), c.name).toEqual([...new Set(c.entries.map((entry) => entry.codeId))]);
    });
    it("AN ACCOUNT'S NUMBER IS NO ID: no checker account of the list is in the set", () => {
        const ids = keyClaimIds(LISTED, []);
        expect(LISTED.filter((checker) => ids.includes(checker.account))).toEqual([]);
    });
    it("what the sender's record holds beside a key is added THROUGH THE SEAM (stored-checker.ts), and what the record gave no checker for adds nothing", () => {
        const beside = ["verify-k1", "verify-r1"];
        const seam = beside.map((one) => storedChecker(one)!);
        expect(keyClaimIds(LISTED, beside)).toEqual([...keyClaimIds(LISTED, []), ...seam]);
        // (What is no checker's name adds nothing; the same id twice in the record is there once.)
        expect([keyClaimIds([], [undefined, null, 7, "", "Not A Name", {}]), keyClaimIds([], ["verify-k1", "verify-k1"])]).toEqual([[], [seam[0]]]);
    });
});

describe("read for a check: the node's list, and the sender's record of the auth service (`readKeyIds`)", () => {
    const asked = (answer: string | undefined, log: [string, string][] = []) => ({
        log,
        ask: async (service: string, query: string) => {
            log.push([service, query]);
            return answer;
        },
    });
    it("asks the list, then the record of THE SENDER and nobody else, and answers both readings' ids", async () => {
        const node = asked(record("verify-k1", "verify-r1"));
        const ids = await readKeyIds("alice", node.ask, async () => LISTED);
        expect(ids).toEqual(keyClaimIds(LISTED, ["verify-k1", "verify-r1"]));
        expect(node.log).toEqual([["auth-sig", '{ account(name: "alice") { owner { verifier } active { verifier } } }']]);
    });
    it("an account the auth service holds no record of has no stored key: the list's ids alone", async () => {
        expect(await readKeyIds("alice", asked(JSON.stringify({ data: { account: null } })).ask, async () => LISTED)).toEqual(keyClaimIds(LISTED, []));
    });
    it("a record that could not be read is not 'no record': it is said, and nothing is answered", async () => {
        for (const answer of [undefined, "", "<html>", "null", "{}", JSON.stringify({ data: null }), JSON.stringify({ data: {} }), JSON.stringify({ errors: [{ message: "no" }], data: { account: null } })])
            await expect(readKeyIds("alice", asked(answer).ask, async () => LISTED), String(answer)).rejects.toThrow(new RegExp(`^${NO_RECORD_READ}$`));
        expect(NO_RECORD_READ).toBe("the account's record could not be read");
    });
    it("a list that could not be read is said in the reader's own words, and the record's ids do not stand in for it", async () => {
        const failed = async (): Promise<Checker[]> => {
            throw new Error(NO_CHECKERS_HERE);
        };
        await expect(readKeyIds("alice", asked(record("verify-k1", "verify-k1")).ask, failed)).rejects.toThrow(new RegExp(`^${NO_CHECKERS_HERE}$`));
    });
    it("READ EACH TIME: an answer that changed is the one given, of the list and of the record", async () => {
        let listed = LISTED;
        let answer = record("verify-k1", "verify-k1");
        const read = () => readKeyIds("alice", async () => answer, async () => listed);
        const first = await read();
        listed = LISTED.slice(0, 1);
        const second = await read();
        answer = record("verify-r1", "verify-r1");
        const third = await read();
        expect([first, second, third]).toEqual([keyClaimIds(LISTED, ["verify-k1"]), keyClaimIds(LISTED.slice(0, 1), ["verify-k1"]), keyClaimIds(LISTED.slice(0, 1), ["verify-r1"])]);
    });
});

describe("the id of the code the account an app's plugin named holds now (`readCodeId`): what the host writes into a claim of evidence", () => {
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
    const ONE = codes.ids[0]!;
    /** Why no id was read, in the reader's words. */
    const refusal = (rows: Record<string, Row>, account = "bridgev") =>
        readCodeId(account, setcode(rows).ask).then(
            (id) => `read ${written(id)}`,
            (e: Error) => e.message,
        );

    it("THE READER OF AN ID GIVES THE VECTOR'S BYTES: the first 8 bytes of the code's hash as a claim's 8 bytes, whichever case the node writes the hash in", async () => {
        const read = async (codeHash: string) => written(await readCodeId("bridgev", setcode({ bridgev: { codeHash, vmType: 0 } }).ask));
        for (const code of codes.ids) expect([await read(code.codeHash), await read(code.codeHash.toUpperCase())], code.name).toEqual([code.codeId, code.codeId]);
    });
    it("NO FLAG IS ASKED, AND AN ACCOUNT WITH NO FLAG IS TAKEN: the question names the account as the plugin named it and two members, the code's hash and its kind", async () => {
        const node = setcode({ "bridge+255": { codeHash: ONE.codeHash, vmType: 0, flags: [] } });
        expect([written(await readCodeId("bridge+255", node.ask)), node.log]).toEqual([ONE.codeId, [["setcode", '{ code(account: "bridge+255") { codeHash vmType } }']]]);
    });
    it("AN ACCOUNT THAT HOLDS NO CODE A CLAIM COULD NAME IS SAID SO: no row, a row without code, a hash whose first 8 bytes are zero, code of another kind", async () => {
        // (The hash the vector's rule for stored code refuses for its id of zeros.)
        const zeroId = codes.binding.find((one) => one.outcome === "refused" && one.bound === null)!.put;
        expect([
            await refusal({ bridgev: null }),
            await refusal({ bridgev: { codeHash: "0".repeat(64), vmType: 0 } }),
            await refusal({ bridgev: { codeHash: zeroId, vmType: 0 } }),
            await refusal({ bridgev: { codeHash: ONE.codeHash, vmType: 1 } }),
        ]).toEqual(["bridgev holds no code", "bridgev holds no code", "bridgev holds no code", "the code of bridgev is of a kind (1) that checks no claim"]);
    });
    it("A ROW THAT COULD NOT BE READ IS NOT 'NO CODE': it is said, and no id is answered", async () => {
        const unread = "the code of bridgev could not be read";
        for (const answer of [undefined, "", "<html>", "null", "{}", JSON.stringify({ data: null }), JSON.stringify({ data: {} }), JSON.stringify({ errors: [{ message: "no" }], data: { code: null } })])
            await expect(readCodeId("bridgev", async () => answer), String(answer)).rejects.toThrow(new RegExp(`^${unread}$`));
        // (A row whose members are not what was asked for: a hash that is not 64 hex digits, a kind that is no number.)
        for (const row of [{ codeHash: ONE.codeHash.slice(1), vmType: 0 }, { codeHash: `${ONE.codeHash.slice(2)}zz`, vmType: 0 }, { codeHash: 7, vmType: 0 }, { codeHash: ONE.codeHash }, { codeHash: ONE.codeHash, vmType: "0" }, { codeHash: ONE.codeHash, vmType: null }])
            expect(await refusal({ bridgev: row }), JSON.stringify(row)).toBe(unread);
    });
    it("what is no account's name is put into no question: a text that would end the question's own, and the text of a number", async () => {
        const node = setcode({});
        const failed: string[] = [];
        for (const name of ['bridgev") { codeHash } other: code(account: "tokens', "#nxrm5mstz3saa"])
            failed.push(
                await readCodeId(name, node.ask).then(
                    () => "read",
                    (e: Error) => e.message,
                ),
            );
        const unread = expect.stringMatching(/ could not be read$/);
        expect([failed, node.log]).toEqual([[unread, unread], []]);
    });
    it("READ EACH TIME: the id of the code the account holds at the second asking is the second answer's", async () => {
        const rows: Record<string, Row> = { bridgev: { codeHash: codes.ids[0]!.codeHash, vmType: 0 } };
        const node = setcode(rows);
        const first = written(await readCodeId("bridgev", node.ask));
        rows.bridgev = { codeHash: codes.ids[1]!.codeHash, vmType: 0 };
        expect([first, written(await readCodeId("bridgev", node.ask)), node.log.length]).toEqual([codes.ids[0]!.codeId, codes.ids[1]!.codeId, 2]);
    });
});
