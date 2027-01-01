// @vitest-environment node
// IN A ROLE THE VAULT GIVES A CLIENT PLUGIN NOTHING BUT ITS STATUS (./acting.ts `keysRefusal`; host.ts `keysFor`).
// A host whose plugins are TOLD a role account (`deps.told`) still holds the PERSON's vault: every host call of a
// plugin that would have it use the person's keys is refused, in the one sentence, BEFORE the vault is asked. Each
// call is a test of its own, so that one let through fails by its name.
import { describe, expect, it } from "vitest";

import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps } from "./host";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));
const H = 0x80000000;
const KEY = { seed: "bitcoin", path: [(H | 84) >>> 0, (H | 1) >>> 0, H >>> 0, 0, 5], tweak: "" };
const DIGEST = "33".repeat(32);
const CONTEXT = "aa".repeat(8);
const WORDS = "Keys are not available while acting as team";

/** A vault that answers everything, and says more than any call may pass on (the person's name, their vault's page). */
const opens = (request: AppKeyRequest): AppKeySaid => {
    const person = { account: "alice", page: "https://vault.example/?account=alice" };
    if (request.op === "ks/own") {
        const inner = request.request;
        switch (inner.op) {
            case "status":
                return { ok: true, value: { state: "unlocked", ...person } };
            case "extended-public":
                return { ok: true, value: { key: new Uint8Array(78).fill(0x55) } };
            case "sign":
                return { ok: true, value: { signatures: inner.items.map(() => new Uint8Array(64).fill(0xcd)) } };
            case "list-imported":
                return { ok: true, value: { names: ["imported/1"] } };
            default:
                return { ok: true, value: { ticket: "t1" } };
        }
    }
    if (request.op === "ks/app-pub") return { ok: true, value: { key: Uint8Array.of(2, ...new Uint8Array(32).fill(0x11)) } };
    if (request.op === "ks/app-xpub") return { ok: true, value: { key: Uint8Array.of(2, ...new Uint8Array(64).fill(0x11)) } };
    if (request.op === "ks/app-sign") return { ok: true, value: { signatures: request.items.map(() => new Uint8Array(64).fill(0xcd)) } };
    if (request.op === "ks/app-decap") return { ok: true, value: { secrets: request.items.map(() => new Uint8Array(32).fill(0xee)) } };
    return { ok: true, value: { ask: new Uint8Array(49), master: new Uint8Array(32).fill(0xff) } };
};

/** A host for `user`, its plugins told `told` (undefined: the person); the wallet's own page has its call 7 open. */
const made = (told: string | undefined) => {
    const asked: AppKeyRequest[] = [];
    const queries: string[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    const host = new ClientHost({
        user: "alice",
        ...(told ? { told } : {}),
        chain: "c0ffee",
        appKeys: async (request: AppKeyRequest) => (asked.push(request), opens(request)),
        query: async (service: string) => {
            queries.push(service);
            throw new Error("refused: no node here");
        },
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        channels: Set<Channel>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
    };
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    const channel: Channel = channelOf({ app: "btc", send: () => undefined });
    inner.channels.add(channel);
    inner.open.set(7, { channel, id: 1 });
    let last = 100;
    /** The plugin of `app` asks, in a call the wallet's own page began. */
    const ask = async (app: string, method: string, args: object = {}) => {
        const id = ++last;
        inner.hostCall({ id, notification: false, method, json: JSON.stringify(args), from: app, app, origin: "btc", root: 7, own: true } as unknown as HostCall);
        await turns();
        const answer = answers.find((a) => a.id === id);
        return answer && { method: answer.method, value: JSON.parse(answer.json) };
    };
    return { asked, queries, ask };
};

/**
 * Calls that use the person's keys WITHOUT taking the vault's door in the call itself: `app_publish` queues the
 * person's key in the app to ride their next transaction; `app_seal` and `app_open` this host does not have yet.
 */
const NO_DOOR_CALLS: [string, string, object][] = [
    ["btc", "app_publish", { kind: 1 }],
    ["btc", "app_seal", { name: "prefs", data: "00" }],
    ["btc", "app_open", { name: "prefs", sealed: "00".repeat(40) }],
];
/** Every host call of a plugin that has the vault use the person's keys: [the plugin's app, the call, its arguments]. */
const SECRET_CALLS: [string, string, object][] = [
    ["btc", "vault_xpub", { key: { ...KEY, path: KEY.path.slice(0, 3) } }],
    ["btc", "vault_sign", { items: [{ kind: 0, key: KEY, digest: DIGEST }] }],
    ["btc", "vault_names", {}],
    ["btc", "vault_ticket", { kind: 1, seed: "bitcoin" }],
    ["btc", "vault_ticket", { kind: 2, seed: "imported/2" }],
    ["btc", "app_pub", { label: "enc" }],
    ["btc", "app_xpub", { label: "room" }],
    ["btc", "app_sign", { expected: "", items: [{ digest: DIGEST, context: CONTEXT }] }],
    ["btc", "app_decap", { key: { kind: 0, label: "", child: 0 }, expected: "", items: [{ eph: "02" + "22".repeat(32), context: CONTEXT }] }],
    ["key-roots", "key_ask", { to: "bob", app: "chat" }],
    ["key-roots", "key_answer", { to: "bob", app: "btc", ask: "00".repeat(49) }],
    ["key-roots", "key_answer_open", { from: "bob", app: "chat", answer: "00".repeat(66) }],
    ...NO_DOOR_CALLS,
];

describe("a plugin that is told a role (the host's `told`) and the person's vault", () => {
    // FAULT CAUGHT, each by the name of its call: the call is let through to the vault in a role, and the app learns
    // a key (or has a signature made) that is the PERSON's, the same in and out of the role: it can match the two.
    for (const [app, method, args] of SECRET_CALLS)
        it(`${method}${"kind" in args && method === "vault_ticket" ? ` (${args.kind})` : ""} is refused in the words, and the vault is not asked`, async () => {
            const h = made("team");
            const said = await h.ask(app, method, args);
            expect(said?.method).toBe("error");
            expect(said?.value).toBe(`host: ${method}: ${WORDS}`);
            expect(h.asked).toEqual([]);
            // (Nor is anything read from the chain for it: the refusal comes first.)
            expect(h.queries).toEqual([]);
        });

    // FAULT CAUGHT: the status is refused too (a wallet in a role could not even say "no keys here"), or it passes on
    // more of the vault's answer than the state: the person's name, or the address of their vault's page.
    it("vault_status is answered: the state as a number and nothing else of what the vault said", async () => {
        const h = made("team");
        const said = await h.ask("btc", "vault_status");
        expect(said).toEqual({ method: "ok", value: 2 });
        expect(JSON.stringify(said)).not.toContain("alice");
        expect(h.asked).toEqual([{ op: "ks/own", app: "btc", request: { op: "status" } }]);
    });

    // FAULT CAUGHT: the refusal does not depend on the role (the person's own wallet stops working).
    it("as the person (no role told) the same calls reach the vault", async () => {
        const h = made(undefined);
        const reach = SECRET_CALLS.filter(([a, m]) => a === "btc" && !NO_DOOR_CALLS.some(([, n]) => n === m));
        for (const [app, method, args] of reach) {
            const said = await h.ask(app, method, args);
            expect(said?.method, `${method}: ${JSON.stringify(said?.value)}`).toBe("ok");
        }
        expect(h.asked.length).toBe(reach.length);
    });

    // FAULT CAUGHT: the role's refusal is said to everybody (a plugin written for a host that seals would no longer
    // fall back on "no such method" as the person), or `app_publish` is refused to the person.
    it("as the person app_seal and app_open are answered as a host without them is, and app_publish is not refused for a role", async () => {
        const h = made(undefined);
        expect(await h.ask("btc", "app_seal", { name: "prefs", data: "00" })).toEqual({ method: "error", value: "no such method: app_seal" });
        expect(await h.ask("btc", "app_open", { name: "prefs", sealed: "00" })).toEqual({ method: "error", value: "no such method: app_open" });
        expect(JSON.stringify(await h.ask("btc", "app_publish", { kind: 1 }))).not.toContain("Keys are not available");
    });
});
