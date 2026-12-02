// @vitest-environment node
// EVIDENCE in the host (host.ts): the broker's host call `verifiers` is
// answered from the chain with nothing a plugin said, and a `submit` that
// carries evidence is handed on, with it, only after THE CHECK read the
// chain's list again.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type SubmitRequest } from "./host";
import { memoryVouches } from "./vouches";

const turns = () => new Promise((r) => setTimeout(r, 5));
/**
 * The chain as the three kinds of request see it (verifiers.ts): `own` owns
 * the app `bridge` and installed a package that lists it with `bridgev`
 * (which `own` still owns) and `soldv` (which now has another owner);
 * `mallory` installed one that lists `bridge` with `evilv`.
 */
const chain = (query: string): unknown => {
    if (query.includes("installed("))
        return {
            installed: {
                edges: [{ node: { owner: "own", accounts: ["bridge", "bridgev", "soldv", "verify-sig"] } }, { node: { owner: "mallory", accounts: ["bridge", "evilv"] } }],
                pageInfo: { hasNextPage: false, endCursor: "" },
            },
        };
    // (Sorted: bridgev, soldv; the key verifier is never asked about.)
    if (query.includes("a0:")) return { a0: { owner: "own" }, a1: { owner: "buyer" } };
    return { owner: query.includes('"bridge"') ? { owner: "own" } : null };
};
const made = (reachable = true) => {
    const submitted: SubmitRequest[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    const asked: { service: string; query: string }[] = [];
    const listed: { app: string; list: string[] | undefined }[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        vouches: memoryVouches(),
        submit: async (request: SubmitRequest) => (submitted.push(request), { id: "tx" }),
        query: async (service: string, _type: string, body: Uint8Array) => {
            const query = new TextDecoder().decode(body);
            asked.push({ service, query });
            if (!reachable) throw new Error("refused: the node refused the query (503)");
            return new TextEncoder().encode(JSON.stringify({ data: chain(query) }));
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
        broker: unknown;
        process(outcome: unknown): void;
    };
    // (No broker runs here: what the host would answer it, and tell it, is recorded.)
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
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
        inner.hostCall({ id, from: from.app, notification: false, confirm: false, method, json: JSON.stringify(args), ...from, ...extra });
        return id;
    };
    const answerTo = async (id: number) => {
        await turns();
        return answers.find((a) => a.id === id);
    };
    return { submitted, asked, listed, page, call, answerTo };
};
const OWN = { app: "bridge", origin: "bridge", root: 7 };
/** A submit as the broker's JSON has it: bytes in hex text, the evidence's member as Rust names it. */
const deposit = (evidence: unknown) => ({ actions: [{ service: "bridge", method: "deposit", data: "010203" }], evidence });

describe("the broker asks which verify services an app's plugin may name (`verifiers`)", () => {
    it("is answered from the chain: the app, and the accounts its owner's package lists with it that its owner still owns; never a key verifier", async () => {
        const h = made();
        h.call("verifiers", { app: "bridge", origin: "bridge", root: 0 }, { app: "bridge" }, { notification: true, id: 0 });
        await turns();
        expect(h.listed).toEqual([{ app: "bridge", list: ["bridge", "bridgev"] }]);
        // Three requests, of the two services that know; nothing in them is a plugin's word.
        expect(h.asked.map((a) => a.service)).toEqual(["auth-delg", "packages", "auth-delg"]);
        expect(h.asked[2].query).toBe('query { a0: owner(account: "bridgev") { owner } a1: owner(account: "soldv") { owner } }');
    });
    it("an app nobody owns may name itself, and nothing more is asked", async () => {
        const h = made();
        h.call("verifiers", { app: "loner", origin: "loner", root: 0 }, { app: "loner" }, { notification: true, id: 0 });
        await turns();
        expect(h.listed).toEqual([{ app: "loner", list: ["loner"] }]);
        expect(h.asked).toHaveLength(1);
    });
    it("a chain that cannot be asked is said as that (no list), and a name that is no app's is not asked about", async () => {
        const down = made(false);
        down.call("verifiers", { app: "bridge", origin: "bridge", root: 0 }, { app: "bridge" }, { notification: true, id: 0 });
        await turns();
        expect(down.listed).toEqual([{ app: "bridge", list: undefined }]);
        const h = made();
        h.call("verifiers", { app: "bridge", origin: "bridge", root: 0 }, { app: 'bridge") { owner } evil: owner(account: "x' }, { notification: true, id: 0 });
        await turns();
        expect(h.listed).toHaveLength(1);
        expect(h.listed[0].list).toBeUndefined();
        expect(h.asked).toEqual([]);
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
            { verifyService: "bridgev", claim: Uint8Array.of(7, 7), proof: Uint8Array.of(9, 9, 9) },
            { verifyService: "bridge", claim: Uint8Array.of(4, 5), proof: new Uint8Array(0) },
        ]);
        expect(h.asked.map((a) => a.service)).toEqual(["auth-delg", "packages", "auth-delg"]);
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
            [[piece("tokens2")], /tokens2 is not a verify service of bridge's/],
            [[piece("verify-sig")], /a key verifier checks signatures, not evidence/],
            [[piece("bridgev", "")], /a claim is 1 to 64 bytes/],
            [Array.from({ length: 9 }, () => piece("bridgev")), /at most 8 pieces/],
            [[piece(7)], /the broker's evidence cannot be read/],
            [[piece("bridgev", 7)], /the broker's evidence cannot be read/],
            ["all of it", /the broker's evidence cannot be read/],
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
        const under = await h.answerTo(h.call("submit", OWN, deposit(evidence), { under: "tokens2" }));
        expect(under?.json).toMatch(/another service|not signed under a standing permission/);
        const confirm = await h.answerTo(h.call("submit", OWN, deposit(evidence), { confirm: true }));
        expect(confirm?.json).toMatch(/evidence: a transaction with evidence is the app's own/);
        expect(h.submitted).toEqual([]);
    });
});
