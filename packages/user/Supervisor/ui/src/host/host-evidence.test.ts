// @vitest-environment node
// EVIDENCE in the host (host.ts): the broker's host call `verifiers` is
// answered from the chain with nothing a plugin said, and a `submit` that
// carries evidence is handed on, with it, only after THE CHECK read the
// chain's list again.
import { frame, unpackAnswer } from "./service-fixture";
import { describe, expect, it } from "vitest";

import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type SubmitRequest } from "./host";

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
    const answers: { id: number; method: string; value: any }[] = [];
    const asked: { service: string; query: string }[] = [];
    const listed: { app: string; list: string[] | undefined }[] = [];
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        submit: async (request: SubmitRequest) => (submitted.push(request), { id: "tx" }),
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
        answer(id: number, method: string, body: string | Uint8Array): void;
        broker: unknown;
        process(outcome: unknown): void;
    };
    // (No broker runs here: what the host would answer it, and tell it, is recorded.)
    inner.answer = (id, method, body) => void answers.push({ id, method, value: unpackAnswer(inner, id, method, body) });
    inner.broker = { setVerifiers: (app: string, list: string[] | undefined) => (listed.push({ app, list }), "outcome") };
    inner.process = () => undefined;
    const page = (app: string, root: number) => {
        const channel: Channel = { app, send: () => undefined };
        inner.open.set(root, { channel, id: 1 });
        return channel;
    };
    let last = 100;
    const call = (method: string, from: { app: string; origin: string; root: number }, args: unknown, extra: Partial<HostCall> = {}) => {
        const id = ++last;
        inner.hostCall({ id, from: from.app, own: from.origin === from.app && from.root !== 0, notification: false, confirm: false, method, ...frame(method,args), ...from, ...extra });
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
/** What the broker was given, each list in the order of its accounts' NUMBERS (the order of a list is nobody's; the texts are what the broker and the check read). */
const given = (listed: { app: string; list: string[] | undefined }[]) =>
    listed.map(({ app, list }) => [app, list && [...list].sort((a, b) => (accountNumberFromString(a) < accountNumberFromString(b) ? -1 : 1))]);
/** The broker's `submit` for bridge's own transaction; every piece is said to be bridge's own unless `by` says otherwise. */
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
        // (The broker reads each entry as an account's text; the check before signing compares it with the piece's name, to the letter.)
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
        expect(answer?.value).toMatch(/verifiers: the host's list of verify services is not a plugin's to ask for/);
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
    it("is handed on with its evidence, the bytes read, in the plugin's order, after the check read the chain's list", async () => {
        const h = made();
        h.page("bridge", 7);
        const id = h.call("submit", OWN, deposit([{ verify_service: "bridgev", claim: "0707", proof: "090909" }, { verify_service: "bridge", claim: [4, 5], proof: [] }]));
        expect((await h.answerTo(id))?.method).toBe("ok");
        expect(h.submitted).toHaveLength(1);
        expect(h.submitted[0].evidence).toEqual([
            { verifyService: "bridgev", claim: Uint8Array.of(7, 7), proof: Uint8Array.of(9, 9, 9), by: "bridge" },
            { verifyService: "bridge", claim: Uint8Array.of(4, 5), proof: new Uint8Array(0), by: "bridge" },
        ]);
        expect(h.asked.map((a) => a.service)).toEqual(["accounts", "auth-delg", "packages", "accounts", "auth-delg", "accounts"]);
    });
    it("A PIECE THAT NAMES THE APP'S OWN VALIDATOR (`bridge+255`, gofractally/psibase#2954), WHOSE CODE CARRIES NO FLAG, is handed on under that name, for a person signed in by a readable and by a hashed name; where the validator has no code, nothing is handed on", async () => {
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
            got.push({ user, noFlag: [answer?.method, h.submitted.map((request) => request.evidence)], noCode: [refused?.method, refused?.value, not.submitted] });
        }
        expect(got).toEqual(
            USERS.map((user) => ({
                user,
                noFlag: ["ok", [[{ verifyService: "bridge+255", claim: Uint8Array.of(7, 7), proof: Uint8Array.of(9, 9, 9), by: "bridge" }]]],
                noCode: ["error", expect.stringMatching(/bridge\+255 is not a verify service of bridge's/), []],
            })),
        );
    });
    it("rejects evidence of the wrong type before a service call and refuses a corrupt broker frame", async () => {
        const valid = {verify_service: "bridge", claim: "07", proof: "09"};
        for (const args of [deposit([valid], ["bridge", 7]), deposit([valid], "bridge"), deposit([{ ...valid, verify_service: 7 }]), deposit([{ ...valid, claim: 7 }]), deposit("all of it")])
            expect(() => frame("submit", args)).toThrow();
        const h = made();
        h.page("bridge", 7);
        const answer = await h.answerTo(h.call("submit", OWN, deposit([valid]), { packed: Uint8Array.of(255) }));
        expect(answer?.method).toBe("error");
        expect(answer?.value).toMatch(/submit: unreadable arguments/);
        expect(h.submitted).toHaveLength(0);
    });
    it("who attached each piece is the broker's word (`evidence_by`), as long as the evidence: missing, shorter or not names, the evidence cannot be read and nothing is handed on", async () => {
        const evidence = [{ verify_service: "bridgev", claim: "0707", proof: "090909" }, { verify_service: "bridge", claim: [4, 5], proof: [] }];
        for (const by of [null, [], ["bridge"]]) {
            const h = made();
            h.page("bridge", 7);
            const answer = await h.answerTo(h.call("submit", OWN, deposit(evidence, by)));
            expect(answer?.method, JSON.stringify(by)).toBe("error");
            expect(answer?.value, JSON.stringify(by)).toMatch(/evidence: the broker's evidence cannot be read/);
            expect(h.submitted, JSON.stringify(by)).toHaveLength(0);
        }
        // A piece said to be ANOTHER app's is checked against THAT app's list: the chain is asked about it, not about the page's.
        const h = made();
        h.page("bridge", 7);
        const answer = await h.answerTo(h.call("submit", OWN, deposit([{ verify_service: "bridgev", claim: "07", proof: "09" }], ["shop"])));
        expect(answer?.method).toBe("error");
        expect(answer?.value).toMatch(/bridgev is not a verify service of shop's|which verify services are shop's/);
        expect(h.submitted).toHaveLength(0);
    });
    it("without evidence (none, or the broker's `null`) nothing of the list is asked and none is handed on", async () => {
        for (const evidence of [undefined, null, []]) {
            const h = made();
            h.page("bridge", 7);
            const id = h.call("submit", OWN, deposit(evidence));
            expect((await h.answerTo(id))?.method).toBe("ok");
            expect(h.submitted[0].evidence).toBeUndefined();
            expect(h.asked).toEqual([]);
        }
    });
    it("is refused, and nothing is handed on: a verify service that is not the app's, a key verifier, another owner's account, bounds, what cannot be read, a chain that cannot be asked", async () => {
        const piece = (verify_service: unknown, claim: unknown = "07", proof: unknown = "09") => ({ verify_service, claim, proof });
        const cases: [unknown, RegExp, boolean?][] = [
            [[piece("evilv")], /evilv is not a verify service of bridge's/],
            [[piece("soldv")], /soldv is not a verify service of bridge's/],
            // Its row at auth-delg still names the app's owner; its auth service is no longer auth-delg.
            [[piece("movedv")], /movedv is not a verify service of bridge's/],
            [[piece("tokens")], /tokens is not a verify service of bridge's/],
            [[piece("verify-k1")], /a key verifier checks signatures, not evidence/],
            [[piece("bridgev", "")], /a claim is 1 to 64 bytes/],
            [Array.from({ length: 9 }, () => piece("bridgev")), /at most 8 pieces/],
            [[piece("bridge")], /could not be asked which verify services are bridge's/, false],
        ];
        for (const [evidence, why, reachable] of cases) {
            const h = made(reachable ?? true);
            h.page("bridge", 7);
            const answer = await h.answerTo(h.call("submit", OWN, deposit(evidence)));
            expect(answer?.method, String(why)).toBe("error");
            expect(answer?.value).toMatch(why);
            expect(h.submitted).toEqual([]);
        }
    });
    it("is the app's own, started in its own page: refused under a standing permission, and when the user would have to be asked", async () => {
        const h = made();
        h.page("bridge", 7);
        const evidence = [{ verify_service: "bridgev", claim: "07", proof: "09" }];
        const under = await h.answerTo(h.call("submit", OWN, deposit(evidence), { under: "tokens" }));
        expect(under?.value).toMatch(/another service|not signed under a standing permission/);
        const confirm = await h.answerTo(h.call("submit", OWN, deposit(evidence), { confirm: true }));
        expect(confirm?.value).toMatch(/evidence: a transaction with evidence is the app's own/);
        expect(h.submitted).toEqual([]);
    });
});

describe("a transaction several apps' plugins built (`submit` with the broker's `joined`; gofractally/psibase#2463)", () => {
    const receive = { actions: [{ service: "bridge", method: "receive", data: "01" }, { service: "tokens", method: "transfer", data: "02" }] };
    const joined = [{ service: "tokens", how: "once" }];
    it("is handed on, with the broker's word on who joined, when each other app's plugin said the user allowed its action", async () => {
        const h = made();
        h.page("bridge", 7);
        const id = h.call("submit", OWN, receive, { joined });
        expect((await h.answerTo(id))?.method).toBe("ok");
        expect(h.submitted).toHaveLength(1);
        expect(h.submitted[0].joined).toEqual(joined);
        expect(h.submitted[0].actions.map((a) => `${a.service}.${a.method}`)).toEqual(["bridge.receive", "tokens.transfer"]);
        // `standing` as `once`: the wallet's plugin's word, from its own kept row; the host has no record to look in.
        const kept = [{ service: "tokens", how: "standing" }];
        expect((await h.answerTo(h.call("submit", OWN, receive, { joined: kept })))?.method).toBe("ok");
        expect(h.submitted.pop()?.joined).toEqual(kept);
        // And with relay's proof beside it: the piece is read from the chain's list as ever.
        const withProof = h.call("submit", OWN, { ...receive, evidence: [{ verify_service: "bridgev", claim: "07", proof: "09" }], evidence_by: ["bridge"] }, { joined });
        expect((await h.answerTo(withProof))?.method).toBe("ok");
        expect(h.submitted[1].evidence?.length).toBe(1);
    });
    it("is refused, and nothing is handed on: the same actions with nobody's word (none, the broker's `null`, an empty list), to be confirmed, a stray service, a way not known", async () => {
        const h = made();
        h.page("bridge", 7);
        for (const extra of [{}, { joined: null }, { joined: [] }])
            expect((await h.answerTo(h.call("submit", OWN, receive, extra)))?.value).toMatch(/an action of another service is not signed for a page of bridge unasked/);
        expect((await h.answerTo(h.call("submit", OWN, receive, { confirm: true })))?.value).toMatch(/this needs your confirmation/);
        expect((await h.answerTo(h.call("submit", OWN, receive, { joined, confirm: true })))?.value).toMatch(/one of them/);
        const stray = { actions: [...receive.actions, { service: "symbol", method: "buy", data: "03" }] };
        expect((await h.answerTo(h.call("submit", OWN, stray, { joined })))?.value).toMatch(/neither bridge nor one whose plugin said the user allowed it/);
        expect((await h.answerTo(h.call("submit", OWN, receive, { joined: [{ service: "tokens", how: "by-rule" }] })))?.value).toMatch(/not a way this host knows/);
        expect(h.submitted).toEqual([]);
    });
});
