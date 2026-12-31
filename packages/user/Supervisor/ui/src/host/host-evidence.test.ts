// @vitest-environment node
// EVIDENCE in the host (host.ts): the broker's host call `verifiers` is
// answered from the chain with nothing a plugin said, and a `submit` that
// carries evidence is handed on, with it, only after THE CHECK read the
// chain's list again.
//
// No broker runs here. A transaction is handed to the host as the broker hands one out, ONE PACKED RECORD
// (../test/handed-out.ts writes it from what a test says by name); what the host answers one that was applied is
// read from the packed `Applied`, and the list it hands the broker from the packed `Verifiers`.
import { describe, expect, it } from "vitest";

import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type SubmitRequest } from "./host";
import { type WrittenHostCall, type WrittenSend, appliedOf, handedOut, verifiersOf } from "../test/handed-out";
import { channelOf, spelt } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));
/**
 * The chain as the list's requests see it (verifiers.ts): `own` owns the app
 * `bridge` and installed a package that lists it with `bridgev` (which
 * `own` still owns), `movedv` (whose row at auth-delg still names `own`,
 * and whose auth service is now auth-sig) and `soldv` (which now has
 * another owner); `mallory` installed one that lists `bridge` with `evilv`.
 * Every other account's auth service is auth-delg. `validators`: the
 * SUB-ACCOUNTS that are accounts (no other is), each with its code row at
 * `setcode` (null: it has none).
 */
type Validators = Record<string, { codeHash: string; flags: string[] } | null>;
/** A validator's code row as `setcode` says one: code, and NO FLAG (the flag `isVerify` is the chain's own verify services'; no app's deploy sets it, and the host asks none). */
const WITH_CODE = { codeHash: "8F434346648F6B96DF89DDA901C5176B10A6D83961DD3C1AC88B59B2DC327AA4", flags: [] as string[] };
/** A code row without code: the hash of zeros. */
const WITHOUT_CODE = { codeHash: "0".repeat(64), flags: [] as string[] };
const chain = (query: string, validators: Validators = {}): unknown => {
    if (query.includes("code(account:")) return { code: validators[/code\(account: "([^"]+)"\)/.exec(query)![1]] ?? null };
    // (Sorted: bridgev, movedv, soldv; the key verifier is never asked about.)
    if (query.includes("getAccount(")) {
        const auth = (authService: string) => ({ authService });
        if (query.includes("a0:")) return { a0: auth("auth-delg"), a1: auth("auth-sig"), a2: auth("auth-delg") };
        const name = /getAccount\(accountName: "([^"]+)"\)/.exec(query)![1];
        return { getAccount: name.includes("+") && !(name in validators) ? null : auth("auth-delg") };
    }
    if (query.includes("installed("))
        return {
            installed: {
                edges: [
                    // (A package that only NAMES accounts, the app and another app's verifier among them: it counts for nothing.)
                    { node: { owner: "own", accounts: ["bridge", "bridgev", "otherv", "zzz"], services: [] } },
                    { node: { owner: "own", accounts: ["bridge", "bridgev", "movedv", "soldv", "verify-k1"], services: ["bridge", "bridgev", "movedv", "soldv", "verify-k1"] } },
                    { node: { owner: "mallory", accounts: ["bridge", "evilv"], services: ["bridge", "evilv"] } },
                ],
                pageInfo: { hasNextPage: false, endCursor: "" },
            },
        };
    if (query.includes("a0:")) return { a0: { owner: "own" }, a1: { owner: "own" }, a2: { owner: "buyer" } };
    return { owner: query.includes('"bridge"') ? { owner: "own" } : null };
};
const made = (reachable = true, user = "alice", validators: Validators = {}) => {
    const submitted: SubmitRequest[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    const asked: { service: string; query: string }[] = [];
    const listed: { app: string; list: string[] | undefined }[] = [];
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        submit: async (request: SubmitRequest) => (submitted.push(request), {}),
        query: async (service: string, _type: string, body: Uint8Array) => {
            const query = new TextDecoder().decode(body);
            asked.push({ service, query });
            if (!reachable) throw new Error("refused: the node refused the query (503)");
            return new TextEncoder().encode(JSON.stringify({ data: chain(query, validators) }));
        },
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        applied(id: number, packed: Uint8Array): void;
        broker: unknown;
        process(outcome: unknown): void;
    };
    // (No broker runs here: what the host would answer it, and tell it, is recorded.)
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    // (A transaction that was applied is answered by one packed `Applied`, and by nothing written as JSON: noted as `applied`.)
    inner.applied = (id, packed) => void answers.push({ id, method: "applied", json: JSON.stringify(appliedOf(packed)) });
    // (The list is handed over packed, each account by its number: read strictly, and noted by the text of each number. Not read: no list.)
    inner.broker = { setVerifiers: (app: string, packed: Uint8Array) => (listed.push({ app, list: verifiersOf(packed)?.map((number) => accountName(number)) }), "outcome") };
    inner.process = () => undefined;
    const page = (app: string, root: number) => {
        const channel: Channel = channelOf({ app, send: () => undefined });
        inner.open.set(root, { channel, id: 1 });
        return channel;
    };
    let last = 100;
    const call = (method: string, from: { app: string; origin: string; root: number }, args: unknown, extra: Partial<WrittenHostCall> = {}) => {
        const id = ++last;
        // (A transaction is what the test wrote of it by name, packed; every other call is its arguments as JSON text.)
        const body = method === "submit" ? { json: "", send: args as WrittenSend } : { json: JSON.stringify(args) };
        inner.hostCall(handedOut({ id, from: from.app, own: from.origin === from.app && from.root !== 0, notification: false, confirm: false, method, ...body, ...from, ...extra }));
        return id;
    };
    const answerTo = async (id: number) => {
        await turns();
        return answers.find((a) => a.id === id);
    };
    return { submitted, asked, listed, page, call, answerTo };
};
const OWN = { app: "bridge", origin: "bridge", root: 7 };
/** A person signed in by a name their number gives back, and by one that is hashed. */
const USERS = ["alice", "carol-whose-name-is-long"];
/** What the broker was given, each list in the order of its accounts' NUMBERS (the order of a list is nobody's; each is read here by the text of its number). */
const given = (listed: { app: string; list: string[] | undefined }[]) =>
    listed.map(({ app, list }) => [app, list && [...list].sort((a, b) => (accountNumberFromString(a) < accountNumberFromString(b) ? -1 : 1))]);
/** Bridge's own send as a test writes one (../test/handed-out.ts `WrittenSend`): bytes in hex text or as a list, the evidence's members as Rust names them. Every piece is said to be bridge's own unless `by` says otherwise. */
const deposit = (evidence: unknown, by?: unknown) => ({
    actions: [{ service: "bridge", method: "deposit", data: "010203" }],
    evidence,
    evidence_by: by !== undefined ? by : Array.isArray(evidence) ? evidence.map(() => "bridge") : evidence === null ? null : undefined,
});

describe("the broker asks which verify services an app's plugin may name (`verifiers`)", () => {
    /** The broker's own call: a notification from "host", stamped with the app whose list it needs. */
    const asks = (h: ReturnType<typeof made>, app: string, args: unknown = { app }) =>
        h.call("verifiers", { app, origin: app, root: 0 }, args, { notification: true, id: 0, from: "host" });
    it("is answered from the chain: the app, and the accounts its owner's package lists with it that its owner owns NOW (auth-delg is their auth service, and its row names the owner); never a key verifier", async () => {
        const h = made();
        asks(h, "bridge");
        await turns();
        expect(h.listed).toEqual([{ app: "bridge", list: ["bridge", "bridgev"] }]);
        // The requests, of the three services that know; nothing in them is a plugin's word.
        // (The last: whether the app's own validator, `bridge+255`, is an account. It is not, and its code row is not asked for.)
        expect(h.asked.map((a) => a.service)).toEqual(["accounts", "auth-delg", "packages", "accounts", "auth-delg", "accounts"]);
        expect(h.asked[3].query).toBe(
            'query { a0: getAccount(accountName: "bridgev") { authService } a1: getAccount(accountName: "movedv") { authService } a2: getAccount(accountName: "soldv") { authService } }',
        );
        expect(h.asked[4].query).toBe('query { a0: owner(account: "bridgev") { owner } a1: owner(account: "movedv") { owner } a2: owner(account: "soldv") { owner } }');
    });
    it("an app nobody owns may name itself, and nothing is asked of the packages: only whether its own validator is an account", async () => {
        const h = made();
        asks(h, "loner");
        await turns();
        expect(h.listed).toEqual([{ app: "loner", list: ["loner"] }]);
        expect(h.asked.map((a) => a.service)).toEqual(["accounts", "auth-delg", "accounts"]);
    });
    it("THE APP'S OWN VALIDATOR (gofractally/psibase#2954): `bridge+255`, an account that has code, WHOSE CODE ROW CARRIES NO FLAG, is on the list the broker is given, by the text a plugin names it with; it is asked about last, its code row after its account, and no flag is asked", async () => {
        const h = made(true, "alice", { "bridge+255": WITH_CODE });
        asks(h, "bridge");
        await turns();
        // (The broker is handed each entry's NUMBER, the sub-account's in it: read back here, it is the text a plugin names the validator with.)
        expect(given(h.listed)).toEqual([["bridge", ["bridge", "bridge+255", "bridgev"]]]);
        expect(h.asked.map((a) => a.service)).toEqual(["accounts", "auth-delg", "packages", "accounts", "auth-delg", "accounts", "setcode"]);
        expect(h.asked.slice(-2).map((a) => a.query)).toEqual(['query { getAccount(accountName: "bridge+255") { authService } }', 'query { code(account: "bridge+255") { codeHash } }']);
        // An account whose code row is without code, and one with no code row: not on the list. (Compared together: a fault shows each row it turns.)
        const rows = [WITHOUT_CODE, null];
        const lists: unknown[] = [];
        for (const row of rows) {
            const not = made(true, "alice", { "bridge+255": row });
            asks(not, "bridge");
            await turns();
            lists.push([row, given(not.listed)]);
        }
        expect(lists).toEqual(rows.map((row) => [row, [["bridge", ["bridge", "bridgev"]]]]));
    });
    it("a chain that cannot be asked is said as that (no list)", async () => {
        const down = made(false);
        asks(down, "bridge");
        await turns();
        expect(down.listed).toEqual([{ app: "bridge", list: undefined }]);
    });
    it("WHOSE LIST is the broker's stamp on the call, never a name in its arguments", async () => {
        // Whatever the arguments say (another app; text that is no name; nothing), the list read and set is the stamped app's.
        for (const args of [{ app: "tokens" }, { app: 'bridge") { owner } evil: owner(account: "x' }, {}]) {
            const h = made();
            asks(h, "bridge", args);
            await turns();
            expect(h.listed, JSON.stringify(args)).toEqual([{ app: "bridge", list: ["bridge", "bridgev"] }]);
            expect(h.asked.every((a) => !a.query.includes("tokens") && !a.query.includes("evil"))).toBe(true);
        }
    });
    it("A PLUGIN that sends a host call of this name gets a new read of ITS OWN app's list and nothing else: not another app's, no answer as a request, one read at a time", async () => {
        // As a notification, naming another app in its arguments: the broker stamped the call with the plugin's own app.
        const h = made();
        h.call("verifiers", { app: "shop", origin: "bridge", root: 7 }, { app: "bridge" }, { notification: true, id: 0, from: "shop" });
        await turns();
        expect(h.listed).toEqual([{ app: "shop", list: ["shop"] }]);
        expect(h.asked.every((a) => !a.query.includes('"bridge"'))).toBe(true);
        // As a request: refused in words, nothing read, nothing set.
        const r = made();
        const answer = await r.answerTo(r.call("verifiers", { app: "shop", origin: "shop", root: 7 }, { app: "bridge" }, { from: "shop" }));
        expect(answer).toMatchObject({ method: "error" });
        expect(answer?.json).toMatch(/verifiers: the host's list of verify services is not a plugin's to ask for/);
        expect(r.asked).toEqual([]);
        expect(r.listed).toEqual([]);
        // Sent many times at once: ONE read is under way for an app, the others start none.
        const many = made();
        for (let i = 0; i < 50; ++i) many.call("verifiers", { app: "bridge", origin: "bridge", root: 0 }, {}, { notification: true, id: 0, from: "bridge" });
        await turns();
        expect(many.listed).toEqual([{ app: "bridge", list: ["bridge", "bridgev"] }]);
        expect(many.asked).toHaveLength(6);
        // And once it has ended, the next call reads again (the broker asks again after a list that could not be read).
        asks(many, "bridge");
        await turns();
        expect(many.listed).toHaveLength(2);
    });
});

describe("a transaction with evidence (`submit` with the broker's `evidence`)", () => {
    it("is handed on with its evidence, the bytes read, in the plugin's order, EACH VERIFY SERVICE AND WHO ATTACHED EACH PIECE BY THE RECORD'S NUMBER, after the check read the chain's list", async () => {
        const h = made();
        h.page("bridge", 7);
        const id = h.call("submit", OWN, deposit([{ verify_service: "bridgev", claim: "0707", proof: "090909" }, { verify_service: "bridge", claim: [4, 5], proof: [] }]));
        expect((await h.answerTo(id))?.method).toBe("applied");
        expect(h.submitted).toHaveLength(1);
        expect(h.submitted[0].evidence).toEqual([
            { verifyService: accountNumberFromString("bridgev"), claim: Uint8Array.of(7, 7), proof: Uint8Array.of(9, 9, 9), by: accountNumberFromString("bridge") },
            { verifyService: accountNumberFromString("bridge"), claim: Uint8Array.of(4, 5), proof: new Uint8Array(0), by: accountNumberFromString("bridge") },
        ]);
        expect(h.asked.map((a) => a.service)).toEqual(["accounts", "auth-delg", "packages", "accounts", "auth-delg", "accounts"]);
    });
    it("A PIECE THAT NAMES THE APP'S OWN VALIDATOR (`bridge+255`, gofractally/psibase#2954), WHOSE CODE CARRIES NO FLAG, is handed on by that account's number, for a person signed in by a readable and by a hashed name; where the validator has no code, nothing is handed on", async () => {
        const evidence = [{ verify_service: "bridge+255", claim: "0707", proof: "090909" }];
        // (Both people compared together: a fault shows each it turns.)
        const got: unknown[] = [];
        for (const user of USERS) {
            const h = made(true, user, { "bridge+255": WITH_CODE });
            h.page("bridge", 7);
            const answer = await h.answerTo(h.call("submit", OWN, deposit(evidence)));
            // The same piece where the validator's code row is without code: refused by the list, and nothing is handed on.
            const not = made(true, user, { "bridge+255": WITHOUT_CODE });
            not.page("bridge", 7);
            const refused = await not.answerTo(not.call("submit", OWN, deposit(evidence)));
            got.push({ user, noFlag: [answer?.method, h.submitted.map((request) => request.evidence)], noCode: [refused?.method, refused?.json, not.submitted] });
        }
        expect(got).toEqual(
            USERS.map((user) => ({
                user,
                noFlag: ["applied", [[{ verifyService: accountNumberFromString("bridge+255"), claim: Uint8Array.of(7, 7), proof: Uint8Array.of(9, 9, 9), by: accountNumberFromString("bridge") }]]],
                noCode: ["error", expect.stringMatching(/bridge\+255 is not a verify service of bridge's/), []],
            })),
        );
    });
    // THE FAULT: the check takes for an app only a number that spells an app's name, and not the page's own app's
    // number: an app numbered by a hash is then no app to it, and its own evidence is refused.
    it("AN APP NUMBERED BY A HASH keeps its own evidence: pieces its own plugin attached, naming it and its own validator, pass the check, which names the page's own app by the page's name, and are handed on by their numbers", async () => {
        const LONG = "an-app-with-a-long-name";
        // (Its number spells no name: the number's own text is another text than the name.)
        expect(accountName(accountNumberFromString(LONG))).toMatch(/^#/);
        const h = made(true, "alice", { [`${LONG}+255`]: WITH_CODE });
        h.page(LONG, 7);
        const send = {
            actions: [{ service: LONG, method: "deposit", data: "01" }],
            evidence: [{ verify_service: LONG, claim: "07", proof: "09" }, { verify_service: `${LONG}+255`, claim: "08", proof: "" }],
            evidence_by: [LONG, LONG],
        };
        const answer = await h.answerTo(h.call("submit", { app: LONG, origin: LONG, root: 7 }, send));
        const [app, validator] = [accountNumberFromString(LONG), accountNumberFromString(`${LONG}+255`)];
        expect([answer?.method, h.submitted.map((s) => s.evidence?.map((piece) => [piece.verifyService, piece.by]))]).toEqual(["applied", [[[app, app], [validator, app]]]]);
    });
    it("who attached each piece is the broker's word (`evidence_by`), as long as the evidence: not said, shorter, longer, or naming no account for a piece, nothing is handed on", async () => {
        const evidence = [{ verify_service: "bridgev", claim: "0707", proof: "090909" }, { verify_service: "bridge", claim: [4, 5], proof: [] }];
        // (The record's own cases: no list; a list of another length than the evidence; and, for a piece, the number 0, which is no account's.)
        const cases: [string, unknown, RegExp][] = [
            ["not said", null, /evidence: who attached each piece is not said/],
            ["of none", [], /evidence: who attached each piece is not said/],
            ["shorter", ["bridge"], /evidence: who attached each piece is not said/],
            ["longer", ["bridge", "bridge", "bridge"], /evidence: who attached each piece is not said/],
            ["no account for a piece", ["bridge", 0n], /evidence: who attached a piece is not said/],
        ];
        for (const [what, by, why] of cases) {
            const h = made();
            h.page("bridge", 7);
            const answer = await h.answerTo(h.call("submit", OWN, deposit(evidence, by)));
            expect(answer?.method, what).toBe("error");
            expect(answer?.json, what).toMatch(why);
            expect(h.submitted, what).toHaveLength(0);
        }
        // A piece said to be ANOTHER app's is checked against THAT app's list: the chain is asked about it, not about the page's.
        const h = made();
        h.page("bridge", 7);
        const answer = await h.answerTo(h.call("submit", OWN, deposit([{ verify_service: "bridgev", claim: "07", proof: "09" }], ["shop"])));
        expect(answer?.method).toBe("error");
        expect(answer?.json).toMatch(/bridgev is not a verify service of shop's|which verify services are shop's/);
        expect(h.submitted).toHaveLength(0);
    });
    it("without evidence (none, or the broker's `null`) nothing of the list is asked and none is handed on", async () => {
        for (const evidence of [undefined, null, []]) {
            const h = made();
            h.page("bridge", 7);
            const id = h.call("submit", OWN, deposit(evidence));
            expect((await h.answerTo(id))?.method).toBe("applied");
            expect(h.submitted[0].evidence).toBeUndefined();
            expect(h.asked).toEqual([]);
        }
    });
    it("is refused, and nothing is handed on: a verify service that is not the app's, a key verifier, another owner's account, bounds, a verify service that is no account, a chain that cannot be asked", async () => {
        const piece = (verify_service: unknown, claim: unknown = "07", proof: unknown = "09") => ({ verify_service, claim, proof });
        const cases: [unknown, RegExp, boolean?][] = [
            [[piece("evilv")], /evilv is not a verify service of bridge's/],
            [[piece("soldv")], /soldv is not a verify service of bridge's/],
            // Its row at auth-delg still names the app's owner; its auth service is no longer auth-delg.
            [[piece("movedv")], /movedv is not a verify service of bridge's/],
            [[piece("tokens")], /tokens is not a verify service of bridge's/],
            [[piece("verify-k1")], /a key verifier checks signatures, not evidence/],
            [[piece("bridgev", "")], /a claim is 1 to 64 bytes/],
            // (One byte more than a claim holds.)
            [[piece("bridgev", "07".repeat(65))], /a claim is 1 to 64 bytes/],
            [Array.from({ length: 9 }, () => piece("bridgev")), /at most 8 pieces/],
            // (The number 0 is no account's: the record can hold it, and no piece may name it.)
            [[piece(0n)], /evidence: \\?"\\?" is not what a piece of evidence may name/],
            [[piece("bridge")], /could not be asked which verify services are bridge's/, false],
        ];
        for (const [evidence, why, reachable] of cases) {
            const h = made(reachable ?? true);
            h.page("bridge", 7);
            const answer = await h.answerTo(h.call("submit", OWN, deposit(evidence)));
            expect(answer?.method, String(why)).toBe("error");
            expect(answer?.json).toMatch(why);
            expect(h.submitted).toEqual([]);
        }
    });
    it("is the app's own, started in its own page: refused under a standing permission, and when the user would have to be asked", async () => {
        const h = made();
        h.page("bridge", 7);
        const evidence = [{ verify_service: "bridgev", claim: "07", proof: "09" }];
        const under = await h.answerTo(h.call("submit", OWN, deposit(evidence), { under: "tokens" }));
        expect(under?.json).toMatch(/another service|not signed under a standing permission/);
        const confirm = await h.answerTo(h.call("submit", OWN, deposit(evidence), { confirm: true }));
        expect(confirm?.json).toMatch(/evidence: a transaction with evidence is the app's own/);
        expect(h.submitted).toEqual([]);
    });
});

describe("a transaction several apps' plugins built (`submit` with the broker's `joined`; gofractally/psibase#2463)", () => {
    const receive = { actions: [{ service: "bridge", method: "receive", data: "01" }, { service: "tokens", method: "transfer", data: "02" }] };
    // (How each was allowed is a number in the record, 1 once and 2 standing: ../test/handed-out.ts writes it from the word.)
    const joined = [{ service: "tokens", how: "once" as const }];
    it("is handed on, with the broker's word on who joined, when each other app's plugin said the user allowed its action", async () => {
        const h = made();
        h.page("bridge", 7);
        const id = h.call("submit", OWN, receive, { joined });
        expect((await h.answerTo(id))?.method).toBe("applied");
        expect(h.submitted).toHaveLength(1);
        // (Handed on as the record holds it: the service by its number, how by the library's number.)
        expect(h.submitted[0].joined).toEqual([{ service: accountNumberFromString("tokens"), how: 1 }]);
        // (Each action is its two numbers by now: read here by what they spell.)
        expect(h.submitted[0].actions.map((a) => `${spelt(a).service}.${spelt(a).method}`)).toEqual(["bridge.receive", "tokens.transfer"]);
        // `standing` as `once`: the wallet's plugin's word, from its own kept row; the host has no record to look in.
        const kept = [{ service: "tokens", how: "standing" as const }];
        expect((await h.answerTo(h.call("submit", OWN, receive, { joined: kept })))?.method).toBe("applied");
        expect(h.submitted.pop()?.joined).toEqual([{ service: accountNumberFromString("tokens"), how: 2 }]);
        // And with relay's proof beside it: the piece is read from the chain's list as ever.
        const withProof = h.call("submit", OWN, { ...receive, evidence: [{ verify_service: "bridgev", claim: "07", proof: "09" }], evidence_by: ["bridge"] }, { joined });
        expect((await h.answerTo(withProof))?.method).toBe("applied");
        expect(h.submitted[1].evidence?.length).toBe(1);
    });
    it("is refused, and nothing is handed on: the same actions with nobody's word (none, the broker's `null`, an empty list), to be confirmed, a stray service, a way not known", async () => {
        const h = made();
        h.page("bridge", 7);
        for (const extra of [{}, { joined: null }, { joined: [] }])
            expect((await h.answerTo(h.call("submit", OWN, receive, extra)))?.json).toMatch(/an action of another service is not signed for a page of bridge unasked/);
        expect((await h.answerTo(h.call("submit", OWN, receive, { confirm: true })))?.json).toMatch(/this needs your confirmation/);
        expect((await h.answerTo(h.call("submit", OWN, receive, { joined, confirm: true })))?.json).toMatch(/one of them/);
        const stray = { actions: [...receive.actions, { service: "symbol", method: "buy", data: "03" }] };
        expect((await h.answerTo(h.call("submit", OWN, stray, { joined })))?.json).toMatch(/neither bridge nor one whose plugin said the user allowed it/);
        // (A number the library has for no way: neither 1 nor 2.)
        for (const how of [0, 3, 255]) expect((await h.answerTo(h.call("submit", OWN, receive, { joined: [{ service: "tokens", how }] })))?.json, String(how)).toMatch(/not a way this host knows/);
        expect(h.submitted).toEqual([]);
    });
});
