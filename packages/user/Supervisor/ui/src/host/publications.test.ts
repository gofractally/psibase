// @vitest-environment node
// PENDING PUBLICATIONS (publications.ts) as the host runs them (host.ts `submit`, `app_publish`): what is added to
// a transaction the user makes, that THE REAL CHECK (consent.ts) passes it, and every case where nothing is added
// and the user's transaction goes exactly as it was.
import { frame, unpackAnswer } from "./service-fixture";
import { describe, expect, it } from "vitest";

import { optional, record, u8, u64, variant } from "../../../../../../external/psio/js/src/types";
import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import { BytesMap } from "./tables";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type SubmitRequest } from "./host";
import { MARKS_TABLE, MARK_FOR_MS, MAX_ACTIONS, NO_VAULT, OTHER_KIND, OTHER_PASSKEY, PENDING, PUBLISHED, REMOVED, ROOTS_MARK_KEY, UNREAD_FOR_MS, appOfMarkKey, billingQuery, chainRefused, isOtherMark, isRemovedMark, markBytes, markKey, removedMark, rootsQuery, rootsRowOf, rowsOf, rowsQuery } from "./publications";
import { KEY_EXTENDED, KEY_PLAIN, accountNumber, packPublishAccount, packPublishAppKey, packSetRoots } from "./transaction";

const turns = () => new Promise((r) => setTimeout(r, 5));
const hexOf = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const bytesOf = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (b) => parseInt(b, 16));
/** A vault's keys (made up; the checks compare bytes): each depends on the passkey, and an app's on the app. */
const firstOf = (passkey: string) => "03" + hexOf(new TextEncoder().encode(`first ${passkey}`.padEnd(64, ".")));
const plainOf = (passkey: string, app: string) => "02" + hexOf(new TextEncoder().encode(`p ${passkey} ${app}`.padEnd(32, ".")));
const extendedOf = (passkey: string, app: string) => "03" + hexOf(new TextEncoder().encode(`x ${passkey} ${app}`.padEnd(64, ".")));
/** A vault's two older key roots (made up, 65 bytes each and different). */
const rootsOf = (passkey: string) => ({ enc: "02" + hexOf(new TextEncoder().encode(`enc root ${passkey}`.padEnd(64, "."))), sig: "03" + hexOf(new TextEncoder().encode(`sig root ${passkey}`.padEnd(64, "."))) });

type Row = { kind: number; key: string };
/** What this world's resource service answers: it does not bill; figures; a refusal of everything; or the two answers as given (an object is sent as JSON, a string as it is; `"refused"`: that query is refused). */
type Fuel = { off: true } | { balance: string; least: string } | { refused: true } | { billing: unknown; resources?: unknown };
/** (`world.roots` says the same from then on: a test turns it off and on.) */
/** `roots`: this vault says the account's two older key roots (as every vault with a passkey's secret does); without it, it says the keys and no roots. */
const made = (options: { vault?: "none" | string; passkey?: string; roots?: boolean } = {}) => {
    const passkey = options.passkey ?? "this";
    /** The directory's rows for alice: the chain. */
    /** `roots`: the account's older pair as the directory has it (null: none); `rootsSaid`: what the directory answers about them instead, where a test says. */
    const chain = { firstContact: "", keys: new Map<string, Row>(), answers: true, gone: false, block: 100, roots: null as { enc: string; sig: string } | null, rootsSaid: undefined as unknown };
    const world = { now: 1_000_000, roots: options.roots ?? false, vault: options.vault as string | undefined, submitFails: undefined as string | undefined, applies: true, fuel: { off: true } as Fuel };
    const submitted: SubmitRequest[] = [];
    const answers: { id: number; method: string; value: unknown }[] = [];
    const queries: { query: string; atLeast: number }[] = [];
    const fuelAsked: string[] = [];
    const vaultAsked: { op: string; page?: Channel }[] = [];
    const logged: string[] = [];
    const rows = new BytesMap<Uint8Array>();
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        tables: {
            get: async (app: string, table: string, key: Uint8Array) => app === "key-roots" && table === MARKS_TABLE ? rows.get(key) ?? null : null,
            apply: async (app: string, writes: { table: string; key: Uint8Array; value: Uint8Array | null }[]) => {
                for (const w of writes) {
                    expect([app, w.table]).toEqual(["key-roots", MARKS_TABLE]);
                    if (w.value === null) rows.delete(w.key);
                    else rows.set(w.key, w.value);
                }
                return true;
            },
        },
        ...(options.vault === "none"
            ? {}
            : {
                  appKeys: async (request: AppKeyRequest, page?: Channel): Promise<AppKeySaid> => {
                      vaultAsked.push({ op: request.op, ...(page ? { page } : {}) });
                      if (world.vault) return { ok: false, code: world.vault };
                      if (request.op === "ks/account-keys") return { ok: true, value: { firstContact: firstOf(passkey) } };
                      if (request.op === "ks/app-pub") return { ok: true, value: { key: plainOf(passkey, request.app) } };
                      if (request.op === "ks/app-xpub") return { ok: true, value: { key: extendedOf(passkey, request.app) } };
                      if (request.op === "ks/roots" && world.roots) return { ok: true, value: rootsOf(passkey) };
                      return { ok: false, code: "invalid-input" };
                  },
              }),
        // The node: the transaction's publish actions do what the service does (create-only: nothing over a row).
        submit: async (request: SubmitRequest) => {
            submitted.push({ ...request, actions: request.actions.map((a) => ({ ...a })) });
            if (world.submitFails) throw new Error(world.submitFails);
            // `set` FROM NONE ONLY CREATES, as the service does (KeyRoots/service, whose own test holds it to that):
            // over a pair that is there it does nothing and the transaction applies.
            const set = request.actions.find((a) => a.service === "key-roots" && a.method === "set");
            chain.block += 1;
            // (The two roots are the last 130 bytes of `set`'s arguments.)
            if (set && world.applies && !chain.roots) chain.roots = { enc: hexOf(set.data.slice(-130, -65)), sig: hexOf(set.data.slice(-65)) };
            if (world.applies)
                for (const a of request.actions) {
                    if (a.service !== "key-roots") continue;
                    // (suite u8 at 4, the key after the 9-byte head; app u64 at 4, kind at 12, the key after 17.)
                    if (a.method === "publishAccount" && chain.firstContact === "") chain.firstContact = hexOf(a.data.slice(9));
                    if (a.method === "publishAppKey") {
                        const app = [...["shop", "chat", "notes"]].find((name) => hexOf(packPublishAppKey(accountNumber(name)!, KEY_PLAIN, new Uint8Array(0))).slice(8, 24) === hexOf(a.data.slice(4, 12)))!;
                        if (!chain.keys.has(app)) chain.keys.set(app, { kind: a.data[12], key: hexOf(a.data.slice(17)) });
                    }
                }
            return { id: "tx", block: chain.block };
        },
        query: async (service: string, _type: string, body: Uint8Array, atLeast?: number) => {
            const query = new TextDecoder().decode(body);
            // (The resource service's two figures, where this world has them: asked only when something would be added.)
            if (service === "vserver") {
                fuelAsked.push(query);
                const fuel = world.fuel;
                const said = (answer: unknown) => new TextEncoder().encode(typeof answer === "string" ? answer : JSON.stringify(answer));
                if ("refused" in fuel) throw new Error("refused: the node refused the query (400)");
                if (query.includes("getBillingConfig")) {
                    if ("billing" in fuel) return said(fuel.billing);
                    if ("off" in fuel) return said({ data: { getBillingConfig: { enabled: false }, newAccountFuel: null } });
                    return said({ data: { getBillingConfig: { enabled: true }, newAccountFuel: fuel.least } });
                }
                if ("resources" in fuel) {
                    if (fuel.resources === "refused") throw new Error("refused: the node refused the query (400)");
                    return said(fuel.resources);
                }
                return said({ data: { userResources: "balance" in fuel ? { balance: fuel.balance } : null } });
            }
            queries.push({ query, atLeast: atLeast ?? 0 });
            // (A network without the package: the node has no such service, and says 404.)
            if (service === "key-roots" && chain.gone) throw new Error("refused: the node refused the query (404): no such service");
            if (service !== "key-roots" || !chain.answers) throw new Error("refused: the node refused the query (400)");
            if (query.includes("roots(account:")) {
                if (chain.rootsSaid === "refused") throw new Error("refused: the node refused the query (400)");
                if (chain.rootsSaid !== undefined) return new TextEncoder().encode(JSON.stringify(chain.rootsSaid));
                const who = /account: "([^"]+)"/.exec(query)![1];
                return new TextEncoder().encode(JSON.stringify({ data: { roots: { account: who, state: chain.roots ? "roots" : "no-roots", roots: chain.roots ? { encRoot: chain.roots.enc, sigRoot: chain.roots.sig } : null } } }));
            }
            const app = /app: "([^"]+)"/.exec(query)![1];
            const row = chain.keys.get(app);
            return new TextEncoder().encode(JSON.stringify({ data: { keysOf: [{ account: "alice", state: row ? "key" : chain.firstContact ? "first-contact" : "no-account", kind: row?.kind ?? 0, key: row?.key ?? "", firstContact: chain.firstContact }] } }));
        },
        now: () => world.now,
        // (The node's head: at the block of the last transaction, so a write is not held for its floor.)
        headStamp: async () => chain.block,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: (line: string) => void logged.push(line),
    } as unknown as HostDeps);
    const inner = host as unknown as { channels: Set<Channel>; open: Map<number, { channel: Channel; id: number }>; hostCall(call: HostCall): void; answer(id: number, method: string, body: string | Uint8Array): void };
    inner.answer = (id, method, body) => void answers.push({ id, method, value: unpackAnswer(inner, id, method, body) });
    let last = 100;
    let roots = 0;
    const pages = new Map<string, Channel>();
    /** A page of `app` (its one channel here), with a call open at a root of its own. */
    const page = (app: string, change: Partial<Channel> = {}) => {
        const name = `${app} ${JSON.stringify(change)}`;
        if (!pages.has(name)) pages.set(name, { app, send: () => undefined, ...change });
        return pages.get(name)!;
    };
    const answerOf = async (id: number) => {
        await turns();
        const answer = answers.find((a) => a.id === id);
        return answer && { method: answer.method, value: answer.value };
    };
    /** `app`'s plugin submits `count` actions of its own from `app`'s page; answers what left for the key store (or the refusal). */
    const submit = async (app: string, count = 1, extra: Partial<HostCall> = {}, change: Partial<Channel> = {}) => {
        const channel = page(app, change);
        const root = ++roots;
        inner.open.set(root, { channel, id: 1 });
        const id = ++last;
        const before = submitted.length;
        const actions = Array.from({ length: count }, (_, i) => ({ service: app, method: "act", data: Uint8Array.of(1, 2, i) }));
        inner.hostCall({ id, from: app, app, origin: app, root, notification: false, confirm: false, method: "submit", ...frame("submit", { actions }), ...extra } as HostCall);
        const answer = await answerOf(id);
        const sent = submitted[before];
        return { answer, sent, methods: sent?.actions.map((a) => `${a.service}.${a.method}`) ?? [], suffix: sent?.actions.slice(count) ?? [], channel };
    };
    /** `app`'s plugin calls `app_publish(kind)`. */
    const publish = async (app: string, kind: number, origin = app) => {
        const id = ++last;
        inner.hostCall({ id, from: app, app, origin, root: 0, notification: false, confirm: false, method: "app_publish", json: JSON.stringify({ kind }) } as HostCall);
        return (await answerOf(id))?.value;
    };
    /** A page of `app` IN THE DOCK (attached to this host), and what the dock was told on its channel about publications. */
    const docked = (app: string) => {
        const told: string[] = [];
        const channel = page(app, { shell: "home", send: (payload) => void (payload.kind === "dock-unpublished" && told.push(payload.why)) });
        inner.channels.add(channel);
        return { told, submit: (count = 1, extra: Partial<HostCall> = {}) => submit(app, count, extra, { shell: "home", send: channel.send }) };
    };
    return { chain, world, submitted, queries, fuelAsked, vaultAsked, logged, rows, submit, publish, passkey, docked };
};
const rootsAction = (passkey = "this") => ({ service: "key-roots", method: "set", data: packSetRoots(bytesOf(rootsOf(passkey).enc), bytesOf(rootsOf(passkey).sig)) });
const accountAction = (passkey = "this") => ({ service: "key-roots", method: "publishAccount", data: packPublishAccount(bytesOf(firstOf(passkey))) });
const keyAction = (app: string, kind: 1 | 2 = KEY_PLAIN, passkey = "this") => ({ service: "key-roots", method: "publishAppKey", data: packPublishAppKey(accountNumber(app)!, kind, bytesOf(kind === KEY_PLAIN ? plainOf(passkey, app) : extendedOf(passkey, app))) });

describe("the account's row rides the account's next transaction of any kind", () => {
    it("an ordinary transaction carries `publishAccount` last, passes the check, and the row is there; the next carries nothing and asks nothing", async () => {
        const h = made();
        const first = await h.submit("shop", 2);
        expect(first.answer?.method).toBe("ok");
        expect(first.methods).toEqual(["shop.act", "shop.act", "key-roots.publishAccount"]);
        expect(first.suffix).toEqual([accountAction()]);
        expect(h.chain.firstContact).toBe(firstOf("this"));
        // The vault was asked through THE PAGE'S frame (the appender's read, and the check's).
        expect(h.vaultAsked.every((a) => a.page === first.channel)).toBe(true);
        // NOTHING IS READ AFTER IT APPLIED: the one read was the one before the append.
        expect(h.queries.length).toBe(1);
        // THE READ BEFORE THE NEXT APPEND finds the row, compares it with the vault's key and remembers it: nothing is added.
        const second = await h.submit("shop");
        expect(second.methods).toEqual(["shop.act"]);
        expect(h.queries.length).toBe(2);
        expect(h.logged.filter((l) => l.includes("holds this device's key for the account")).length).toBe(1);
        // (This vault says no older roots: it is asked for them once more, by the transaction after the next, and then not for a day.)
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        const [queries, asked] = [h.queries.length, h.vaultAsked.length];
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        const other = await h.submit("chat");
        expect(other.methods).toEqual(["chat.act"]);
        // A page with nothing pending loads no vault and reads no row.
        expect([h.queries.length, h.vaultAsked.length]).toEqual([queries, asked]);
    });
    it("a row that is already there is not published over: nothing is added, and it is remembered", async () => {
        const h = made();
        h.chain.firstContact = firstOf("this");
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        const queries = h.queries.length;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(h.queries.length).toBe(queries);
    });
    it("what a device learnt is believed for a day, and then the row is read again", async () => {
        const h = made();
        await h.submit("shop");
        await h.submit("shop");
        const queries = h.queries.length;
        h.world.now += MARK_FOR_MS - 1;
        await h.submit("shop");
        expect(h.queries.length).toBe(queries);
        h.world.now += 2;
        // (Removed nowhere: the read finds it, and nothing is added.)
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(h.queries.length).toBe(queries + 1);
    });
});

describe("an app's row rides the next transaction of THAT APP'S page, once its own plugin asked (`app_publish`)", () => {
    it("queued, it is `pending`; the app's next transaction carries the account's key and then the app's; afterwards it is `published`", async () => {
        const h = made();
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        // Asking sends nothing.
        expect(h.submitted).toEqual([]);
        // Another app's transaction does not carry shop's row (it carries the account's, which is anybody's to carry).
        expect((await h.submit("chat")).suffix).toEqual([accountAction()]);
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        const sent = await h.submit("shop");
        expect(sent.answer?.method).toBe("ok");
        expect(sent.suffix).toEqual([keyAction("shop")]);
        expect(h.chain.keys.get("shop")).toEqual({ kind: KEY_PLAIN, key: plainOf("this", "shop") });
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PUBLISHED);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
    });
    it("both rows in one transaction, the account's first: exactly the shape the check takes; an extended key where the app asked for one", async () => {
        const h = made();
        expect(await h.publish("shop", KEY_EXTENDED)).toBe(PENDING);
        const sent = await h.submit("shop");
        expect(sent.answer?.method).toBe("ok");
        expect(sent.suffix).toEqual([accountAction(), keyAction("shop", KEY_EXTENDED)]);
        expect(h.chain.keys.get("shop")).toEqual({ kind: KEY_EXTENDED, key: extendedOf("this", "shop") });
    });
    it("THE KIND IS THE FIRST ONE PUBLISHED: a later call with the other kind is answered `other-kind`, queues nothing and changes nothing", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        await h.submit("shop");
        expect(await h.publish("shop", KEY_EXTENDED)).toBe(OTHER_KIND);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(h.chain.keys.get("shop")).toEqual({ kind: KEY_PLAIN, key: plainOf("this", "shop") });
        // Also on a device that has learnt nothing yet (the row is read): the same answer, nothing queued.
        const fresh = made();
        fresh.chain.firstContact = firstOf("this");
        fresh.chain.keys.set("shop", { kind: KEY_PLAIN, key: plainOf("this", "shop") });
        expect(await fresh.publish("shop", KEY_EXTENDED)).toBe(OTHER_KIND);
        expect((await fresh.submit("shop")).methods).toEqual(["shop.act"]);
        expect(await fresh.publish("shop", KEY_PLAIN)).toBe(PUBLISHED);
        // While it is only QUEUED the app's last word stands (nothing is published yet).
        const queued = made();
        await queued.publish("shop", KEY_PLAIN);
        await queued.publish("shop", KEY_EXTENDED);
        expect((await queued.submit("shop")).suffix).toEqual([accountAction(), keyAction("shop", KEY_EXTENDED)]);
    });
    it("what is no kind is refused, and a host with no vault answers `no-vault` and queues nothing", async () => {
        const h = made();
        expect(String(await h.publish("shop", 3))).toMatch(/a published key is plain \(1\) or extended \(2\)/);
        const bare = made({ vault: "none" });
        expect(await bare.publish("shop", KEY_PLAIN)).toBe(NO_VAULT);
        expect((await bare.submit("shop")).methods).toEqual(["shop.act"]);
        const locked = made({ vault: "locked" });
        expect(await locked.publish("shop", KEY_PLAIN)).toBe(NO_VAULT);
    });
});

describe("WHERE NOTHING IS ADDED: the user's transaction goes exactly as it was", () => {
    it("THE VAULT DID NOT SAY THE KEYS, whatever the reason (kept apart by the browser, locked, not reached): no suffix, and the transaction succeeds", async () => {
        for (const code of ["not-here", "locked", "unavailable"]) {
            const h = made({ vault: code });
            const sent = await h.submit("shop", 2);
            expect(sent.answer?.method).toBe("ok");
            expect(sent.methods).toEqual(["shop.act", "shop.act"]);
            // Nothing is remembered of it: the next transaction asks again, and with a vault that answers it rides.
            h.world.vault = undefined;
            expect((await h.submit("shop")).suffix).toEqual([accountAction()]);
        }
        const bare = made({ vault: "none" });
        const sent = await bare.submit("shop");
        expect([sent.answer?.method, sent.methods]).toEqual(["ok", ["shop.act"]]);
        expect(bare.queries).toEqual([]);
    });
    it("AN OLDER DIRECTORY, or a node that does not answer: no suffix, the transaction succeeds, and the directory is left alone for a while", async () => {
        const h = made();
        h.chain.answers = false;
        await h.publish("shop", KEY_PLAIN);
        const sent = await h.submit("shop");
        expect([sent.answer?.method, sent.methods]).toEqual(["ok", ["shop.act"]]);
        const queries = h.queries.length;
        await h.submit("shop");
        expect(h.queries.length).toBe(queries);
        // Later it answers: what was pending rides.
        h.chain.answers = true;
        h.world.now += UNREAD_FOR_MS + 1;
        expect((await h.submit("shop")).suffix).toEqual([accountAction(), keyAction("shop")]);
    });
    it("A NETWORK WITH NO KEY DIRECTORY (the node answers 404): learnt from the one read, and the directory is never read again, however long after", async () => {
        const h = made({ roots: true });
        h.chain.gone = true;
        await h.publish("shop", KEY_PLAIN);
        const sent = await h.submit("shop");
        expect([sent.answer?.method, sent.methods]).toEqual(["ok", ["shop.act"]]);
        expect(h.queries.length).toBe(1);
        const vault = h.vaultAsked.length;
        // Past the minute an unread directory is left alone for, past a day, and from another app's page: no read, no vault, the transaction as it was.
        for (const [later, app] of [[UNREAD_FOR_MS + 1, "shop"], [MARK_FOR_MS + 1, "shop"], [1, "chat"]] as const) {
            h.world.now += later;
            const next = await h.submit(app);
            expect([next.answer?.method, next.methods]).toEqual(["ok", [`${app}.act`]]);
        }
        expect([h.queries.length, h.vaultAsked.length]).toEqual([1, vault]);
    });
    it("from the terminal page, for a transaction to be confirmed, and for key-roots' own page: nothing, and no vault is asked", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        const asked = h.vaultAsked.length;
        expect((await h.submit("shop", 1, {}, { shell: "cli" })).methods).toEqual(["shop.act"]);
        expect((await h.submit("shop", 1, {}, { shell: "home", terminal: true })).methods).toEqual(["shop.act"]);
        // (To be confirmed: refused by the check as ever, and nothing was added to it first.)
        const confirm = await h.submit("shop", 1, { confirm: true });
        expect(confirm.answer?.method).toBe("error");
        expect(confirm.sent).toBeUndefined();
        expect((await h.submit("key-roots")).methods).toEqual(["key-roots.act"]);
        expect(await h.publish("key-roots", KEY_PLAIN)).toBe(NO_VAULT);
        expect(h.vaultAsked.length).toBe(asked);
        // In the dock it is the app's page's.
        expect((await h.submit("shop", 1, {}, { shell: "home" })).suffix).toEqual([accountAction(), keyAction("shop")]);
    });
    it("AT THE MOST ACTIONS a transaction has: nothing past it; with room for one, the app's row (the account's waits)", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        const full = await h.submit("shop", MAX_ACTIONS);
        expect([full.answer?.method, full.sent.actions.length]).toEqual(["ok", MAX_ACTIONS]);
        const one = await h.submit("shop", MAX_ACTIONS - 1);
        expect(one.sent.actions.length).toBe(MAX_ACTIONS);
        expect(one.suffix).toEqual([keyAction("shop")]);
        expect((await h.submit("shop")).suffix).toEqual([accountAction()]);
    });
});

describe("the row holds ANOTHER KEY than this device's passkey makes", () => {
    it("nothing is added and nothing retried; the plugin is told `other-passkey`; it is noted once and believed for a day", async () => {
        const h = made();
        h.chain.firstContact = firstOf("another");
        h.chain.keys.set("shop", { kind: KEY_PLAIN, key: plainOf("another", "shop") });
        expect(await h.publish("shop", KEY_PLAIN)).toBe(OTHER_PASSKEY);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(h.logged.filter((line) => /does not make/.test(line))).toEqual([
            "key-roots holds a key for the account that this device's passkey does not make",
            "key-roots holds a key for shop that this device's passkey does not make",
        ]);
        const queries = h.queries.length;
        expect(await h.publish("shop", KEY_PLAIN)).toBe(OTHER_PASSKEY);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(h.queries.length).toBe(queries);
        expect(h.logged.filter((line) => /does not make/.test(line)).length).toBe(2);
    });
    it("THE RACE: another device's key landed first, so the action did nothing; the transaction succeeded, and THE READ BEFORE THE NEXT APPEND finds the other key", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        h.world.applies = false;
        const sent = await h.submit("shop");
        expect(sent.suffix).toEqual([accountAction(), keyAction("shop")]);
        // (What the other device wrote, in the same block.)
        h.chain.firstContact = firstOf("another");
        h.chain.keys.set("shop", { kind: KEY_PLAIN, key: plainOf("another", "shop") });
        h.world.now += UNREAD_FOR_MS + 1;
        expect(sent.answer?.method).toBe("ok");
        // Nothing was read after the receipt and nothing was marked: the next transaction's read finds them, and adds nothing over them.
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(h.logged.some((l) => l.includes("that this device's passkey does not make"))).toBe(true);
        expect(await h.publish("shop", KEY_PLAIN)).toBe(OTHER_PASSKEY);
    });
});

describe("the transaction that carried a publication DOES NOT APPLY", () => {
    it("THE CHAIN REFUSED IT: it stays pending, THE ONE TRANSACTION THAT FOLLOWS goes without it, and the one after carries it again", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        h.world.submitFails = "chain: out of fuel";
        const failed = await h.submit("shop");
        expect(failed.answer).toMatchObject({ method: "error" });
        expect(failed.suffix).toEqual([accountAction(), keyAction("shop")]);
        h.world.submitFails = undefined;
        const retry = await h.submit("shop");
        expect([retry.answer?.method, retry.methods]).toEqual(["ok", ["shop.act"]]);
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        // No day is waited: the next one carries both, and they are there.
        const after = await h.submit("shop");
        expect([after.answer?.method, after.suffix]).toEqual(["ok", [accountAction(), keyAction("shop")]]);
        expect(h.chain.keys.get("shop")?.key).toBe(plainOf("this", "shop"));
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PUBLISHED);
    });
    it("TWO IN A ROW: the next transaction that carries it is refused by the chain too, and it is kept off for a day (a person's transactions never fail every other time)", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        const refusedWith = async () => {
            h.world.submitFails = "chain: out of fuel";
            const sent = await h.submit("shop");
            h.world.submitFails = undefined;
            return sent.suffix;
        };
        expect(await refusedWith()).toEqual([accountAction(), keyAction("shop")]);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        // The second carrying transaction, refused too.
        expect(await refusedWith()).toEqual([accountAction(), keyAction("shop")]);
        // From here nothing is carried, transaction after transaction, for the day: each goes as it was.
        for (let i = 0; i < 4; i++) expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        h.world.now += MARK_FOR_MS + 1;
        expect((await h.submit("shop")).suffix).toEqual([accountAction(), keyAction("shop")]);
    });
    it("a refusal that is not the chain's between the two does not count, and one that applied starts the count again", async () => {
        const h = made();
        h.world.submitFails = "chain: the service aborted";
        expect((await h.submit("shop")).suffix).toEqual([accountAction()]);
        h.world.submitFails = undefined;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        // (The vault did not sign: nothing was pushed, nothing is counted, and the row rides the next one.)
        h.world.submitFails = "vault-locked: locked";
        expect((await h.submit("shop")).suffix).toEqual([accountAction()]);
        h.world.submitFails = undefined;
        expect((await h.submit("shop")).suffix).toEqual([accountAction()]);
        expect(h.chain.firstContact).toBe(firstOf("this"));
    });
    it("THE ACCOUNT'S ROW IS KEPT OFF THE APP WHOSE TRANSACTION FAILED, AND NO OTHER: another app's next transaction carries it", async () => {
        const h = made();
        h.world.submitFails = "chain: the service aborted";
        expect((await h.submit("shop")).suffix).toEqual([accountAction()]);
        h.world.submitFails = undefined;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect((await h.submit("chat")).suffix).toEqual([accountAction()]);
        expect(h.chain.firstContact).toBe(firstOf("this"));
    });
    it("NO SUPPRESSION FOR FREE: a transaction THE CHECK refuses (a hostile app's, on every load) marks nothing; the next honest transaction carries the row", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        for (let i = 0; i < 3; ++i) {
            // (An action of another service, unasked: refused by this host's own check, nothing signed, nothing pushed.)
            const refused = await h.submit("shop", 1, frame("submit", { actions: [{ service: "tokens", method: "transfer", data: Uint8Array.of(1) }] }));
            expect(refused.answer?.method).toBe("error");
            expect(refused.sent).toBeUndefined();
        }
        expect(h.submitted).toEqual([]);
        expect(h.rows.size).toBe(0);
        expect((await h.submit("shop")).suffix).toEqual([accountAction(), keyAction("shop")]);
        expect((await made().submit("chat")).suffix).toEqual([accountAction()]);
    });
    it("nor does a refusal where it is signed, before anything is pushed: the session, the vault, a question nobody could be asked", async () => {
        for (const why of ["not-signed-in: shop is not entered as alice in this browser", "vault-locked: your vault is locked on this device", "needs-user: this needs your confirmation", "host: the page that asked for this is gone", "publication: your vault could not say your keys on this device"]) {
            const h = made();
            h.world.submitFails = why;
            expect((await h.submit("shop")).suffix).toEqual([accountAction()]);
            expect(h.rows.size).toBe(0);
            h.world.submitFails = undefined;
            expect((await h.submit("shop")).suffix).toEqual([accountAction()]);
        }
        expect(chainRefused("chain: refused")).toBe(true);
        expect(chainRefused("out-of-fuel: no fuel")).toBe(true);
        expect(chainRefused("host: x")).toBe(false);
        // A NODE THAT COULD NOT BE REACHED IS NOT A REFUSAL, nor is an answer that was lost, late, or of no kind.
        for (const why of ["lost: the connection was lost", "too-slow: no answer", "reset: the node was restarted", "unavailable: no node", "refused: the node refused the request (502)", "unknown-outcome: it may have applied", "TypeError: Failed to fetch", "Failed to fetch", ""]) expect(chainRefused(why), why).toBe(false);
    });
    it("ONE transaction is sent for one request: nothing is sent a second time by the host", async () => {
        const h = made();
        h.world.submitFails = "chain: refused";
        await h.submit("shop");
        expect(h.submitted.length).toBe(1);
    });
});

describe("AT THE EDGE OF FUEL the publication waits: it is never what makes the person's transaction run out", () => {
    it("fuel under a fifth of a new account's and no refill riding: nothing is added and the transaction goes as it was; with fuel again, it rides", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        h.world.fuel = { balance: "19.9999", least: "100.0000" };
        const low = await h.submit("shop");
        expect([low.answer?.method, low.methods]).toEqual(["ok", ["shop.act"]]);
        expect(h.logged.some((l) => l.includes("waits (fuel-short)"))).toBe(true);
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        h.world.fuel = { balance: "20.0000", least: "100.0000" };
        expect((await h.submit("shop")).suffix).toEqual([accountAction(), keyAction("shop")]);
    });
    it("a refill rides the transaction (the broker's fuel prefix): the rows ride too, and the fuel is not asked about", async () => {
        const h = made();
        h.world.fuel = { refused: true };
        const asked = h.fuelAsked.length;
        // (The prefix itself is the fuel app's and is checked elsewhere: here only the host's count of it matters, and the check refuses this made-up one.)
        const sent = await h.submit("shop", 1, { fuel: 2 } as Partial<HostCall>);
        expect(h.fuelAsked.length).toBe(asked);
        expect(h.logged.some((l) => l.includes("publishAccount added to this transaction of shop"))).toBe(true);
        expect(sent.answer?.method).toBe("error");
    });
    it("THE SERVICE SAYS THE NETWORK DOES NOT BILL (not enabled, or no configuration at all): the rows ride, and the balance is not asked for", async () => {
        for (const billing of [{ data: { getBillingConfig: { enabled: false }, newAccountFuel: null } }, { data: { getBillingConfig: null, newAccountFuel: null } }, { data: { getBillingConfig: { enabled: false } } }]) {
            const h = made();
            h.world.fuel = { billing, resources: "refused" };
            expect((await h.submit("shop")).suffix, JSON.stringify(billing)).toEqual([accountAction()]);
            expect(h.fuelAsked).toEqual([billingQuery]);
            // (Nothing is asked where nothing would be added.)
            await h.submit("shop");
            expect(h.fuelAsked.length).toBe(1);
        }
    });
    it("ANYTHING THAT IS NOT A READ ANSWER WAITS: it does not count as enough. Each case; and with a read answer again, it rides", async () => {
        const bills = { data: { getBillingConfig: { enabled: true }, newAccountFuel: "100.0000" } };
        const enough = { data: { userResources: { balance: "50.0000" } } };
        const cases: [string, Fuel][] = [
            ["the node refuses the first query", { refused: true }],
            ["an older service that does not know the question", { billing: { data: null, errors: [{ message: 'Unknown field "getBillingConfig" on type "Query".' }] } }],
            ["an answer that is not JSON", { billing: "<html>" }],
            ["an answer of another shape", { billing: { data: { newAccountFuel: "100.0000" } } }],
            ["`enabled` that is no yes or no", { billing: { data: { getBillingConfig: { enabled: "yes" }, newAccountFuel: "100.0000" } } }],
            ["it bills, and no figure for a new account", { billing: { data: { getBillingConfig: { enabled: true } } }, resources: enough }],
            ["it bills, and a new account's fuel of nothing", { billing: { data: { getBillingConfig: { enabled: true }, newAccountFuel: "0.0000" } }, resources: enough }],
            ["it bills, and the balance is refused", { billing: bills, resources: "refused" }],
            ["it bills, and the balance's answer is an error", { billing: bills, resources: { data: null, errors: [{ message: "permission denied" }] } }],
            ["it bills, and the account has no resources", { billing: bills, resources: { data: { userResources: null } } }],
            ["it bills, and the balance is refused beside its error", { billing: bills, resources: { data: { userResources: null }, errors: [{ message: "permission denied: 'alice' must authorize your app to make this query." }] } }],
            ["it bills, and a figure comes beside an error", { billing: bills, resources: { data: { userResources: { balance: "50.0000" } }, errors: [{ message: "permission denied" }] } }],
            ["it bills, and the balance is not a figure", { billing: bills, resources: { data: { userResources: { balance: "x" } } } }],
            ["figures of two precisions", { billing: bills, resources: { data: { userResources: { balance: "50" } } } }],
        ];
        for (const [what, fuel] of cases) {
            const h = made();
            await h.publish("shop", KEY_PLAIN);
            h.world.fuel = fuel;
            const sent = await h.submit("shop");
            expect([sent.answer?.method, sent.methods], what).toEqual(["ok", ["shop.act"]]);
            expect(h.logged.some((l) => l.includes("waits (fuel-unread)")), what).toBe(true);
            // It stays pending, and rides the next transaction for which the figures are read and enough.
            expect(await h.publish("shop", KEY_PLAIN), what).toBe(PENDING);
            h.world.fuel = { balance: "50.0000", least: "100.0000" };
            expect((await h.submit("shop")).suffix, what).toEqual([accountAction(), keyAction("shop")]);
        }
    });
});

describe("TWO TRANSACTIONS ASKED FOR TOGETHER: a row rides ONE of them", () => {
    it("the second carries nothing while the first is not settled (it would pay for an action that does nothing); `same` is final", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        await Promise.all([h.submit("shop"), h.submit("shop"), h.submit("chat")]);
        expect(h.submitted.length).toBe(3);
        const suffixes = h.submitted.map((sent) => sent.actions.filter((a) => a.service === "key-roots").map((a) => a.method));
        expect(suffixes.flat().sort()).toEqual(["publishAccount", "publishAppKey"]);
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PUBLISHED);
        // A later failure does not take back what this device knows is there.
        h.world.submitFails = "chain: refused";
        await h.submit("shop");
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PUBLISHED);
    });
    it("a row that rode a transaction which did not apply rides the next one (nothing is left as riding)", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        h.world.submitFails = "host: the page that asked for this is gone";
        await h.submit("shop");
        h.world.submitFails = undefined;
        expect((await h.submit("shop")).suffix).toEqual([accountAction(), keyAction("shop")]);
    });
    it("`app_publish` in a loop is answered from the list: no vault message and no query while it is pending", async () => {
        const h = made();
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        const [queries, asked] = [h.queries.length, h.vaultAsked.length];
        for (let i = 0; i < 20; ++i) expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        expect([h.queries.length, h.vaultAsked.length]).toEqual([queries, asked]);
    });
});

describe("THE PERSON'S REMOVE HOLDS (the mark the dock's door writes when their press removed the row)", () => {
    const MARK = markKey("shop");
    it("ignores a local mark with an unknown appended field", async () => {
        const h = made();
        h.chain.firstContact = firstOf("this");
        const future = variant({ same: record("ExtendedKey", { kind: u8, at: u64, extra: optional(u8) }) });
        h.rows.set(MARK, future.encodeChecked({ type: "same", value: { kind: KEY_PLAIN, at: BigInt(h.world.now), extra: 1 } }));
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
    });
    it("after it the app's `app_publish` is answered `removed`, nothing is queued and nothing rides, however long; 'Publish again' and it rides the next transaction", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        await h.submit("shop");
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PUBLISHED);
        // The person's press in their account's panel: the row is removed by a transaction of theirs, and held.
        h.chain.keys.delete("shop");
        h.rows.set(MARK, removedMark(h.world.now));
        const [queries, asked] = [h.queries.length, h.vaultAsked.length];
        expect(await h.publish("shop", KEY_PLAIN)).toBe(REMOVED);
        expect(await h.publish("shop", KEY_EXTENDED)).toBe(REMOVED);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        // (Nothing is read and no vault is asked for a held row.)
        expect([h.queries.length, h.vaultAsked.length]).toEqual([queries, asked]);
        // It does not lapse.
        h.world.now += 400 * MARK_FOR_MS;
        expect(await h.publish("shop", KEY_PLAIN)).toBe(REMOVED);
        expect((await h.submit("shop")).suffix.filter((a) => a.method === "publishAppKey")).toEqual([]);
        expect(h.chain.keys.has("shop")).toBe(false);
        // "Publish again": the hold is taken away, and nothing is sent for it.
        h.rows.delete(MARK);
        const sent = h.submitted.length;
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        expect(h.submitted.length).toBe(sent);
        expect((await h.submit("shop")).suffix).toEqual([keyAction("shop")]);
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PUBLISHED);
    });
    it("what was QUEUED before the remove is dropped by it: asked again after the hold, the app is told `removed` and its transaction carries no row", async () => {
        const h = made();
        h.chain.firstContact = firstOf("this");
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        h.rows.set(MARK, removedMark(h.world.now));
        // (Even before the app asks again: a held row does not ride.)
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(await h.publish("shop", KEY_PLAIN)).toBe(REMOVED);
        h.rows.delete(MARK);
        // The hold lifted without the app asking again: nothing is queued until it does.
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
    });
    it("the mark is told apart from every other, and names its app", () => {
        expect(isRemovedMark(removedMark(5))).toBe(true);
        expect(isRemovedMark(null)).toBe(false);
        expect(isRemovedMark(markBytes({ what: "same", kind: 1, at: 5 }))).toBe(false);
        expect(isRemovedMark(removedMark(5).subarray(1))).toBe(false);
        expect(isRemovedMark(new TextEncoder().encode("removed:5"))).toBe(false);
        expect(appOfMarkKey(markKey("shop"))).toBe("shop");
        expect(appOfMarkKey(markKey(""))).toBeUndefined();
    });
});

describe("the directory's answer", () => {
    it("is one entry for the account asked, with hex keys or none; anything else is no answer", () => {
        expect(rowsQuery("alice", "shop")).toBe('query { keysOf(accounts: ["alice"], app: "shop") { account state kind key firstContact } }');
        const entry = { account: "alice", state: "key", kind: 1, key: "02AB", firstContact: "03cd" };
        expect(rowsOf(JSON.stringify({ data: { keysOf: [entry] } }), "alice")).toEqual({ firstContact: "03cd", kind: 1, key: "02ab" });
        for (const bad of [{ data: { keysOf: [] } }, { data: { keysOf: [entry, entry] } }, { data: { keysOf: [{ ...entry, account: "bob" }] } }, { data: { keysOf: [{ ...entry, key: "zz" }] } }, { data: { keysOf: [{ ...entry, kind: "1" }] } }, { errors: [{ message: "unknown field" }] }])
            expect(rowsOf(JSON.stringify(bad), "alice")).toBeUndefined();
        expect(rowsOf("not json", "alice")).toBeUndefined();
    });
});

describe("THE ACCOUNT'S TWO OLDER KEY ROOTS ride the account's next transaction of any kind (`set`, created only); there is no press and no transaction of its own", () => {
    const rootQueries = (h: ReturnType<typeof made>) => h.queries.filter((q) => q.query.includes("roots(account:"));
    it("unpublished: an ordinary transaction carries `set` FIRST in the suffix, with the vault's two roots, passes the real check, and the pair is there; then nothing is added and nobody is asked", async () => {
        const h = made({ roots: true });
        const first = await h.submit("shop", 2);
        expect(first.answer?.method).toBe("ok");
        expect(first.methods).toEqual(["shop.act", "shop.act", "key-roots.set", "key-roots.publishAccount"]);
        expect(first.suffix).toEqual([rootsAction(), accountAction()]);
        expect(h.chain.roots).toEqual(rootsOf("this"));
        // The row was read for THIS account, once, before the append; and nothing is read after it applied.
        expect(rootQueries(h).map((q) => q.query)).toEqual([rootsQuery("alice")]);
        // THE READ BEFORE THE NEXT APPEND finds the pair, compares it with the vault's and remembers: nothing is added.
        const second = await h.submit("chat");
        expect(second.methods).toEqual(["chat.act"]);
        expect(rootQueries(h).length).toBe(2);
        expect(h.logged.filter((l) => l.includes("holds this device's older key roots")).length).toBe(1);
        const [queries, asked] = [h.queries.length, h.vaultAsked.length];
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect((await h.submit("notes")).methods).toEqual(["notes.act"]);
        expect([h.queries.length, h.vaultAsked.length]).toEqual([queries, asked]);
    });
    it("ALREADY PUBLISHED (this vault's pair, by another device or an earlier day): `set` is NOT added, for the chain would refuse the person's transaction; it is remembered for a day", async () => {
        const h = made({ roots: true });
        h.chain.roots = rootsOf("this");
        const first = await h.submit("shop");
        expect(first.answer?.method).toBe("ok");
        expect(first.methods).toEqual(["shop.act", "key-roots.publishAccount"]);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        const queries = rootQueries(h).length;
        h.world.now += MARK_FOR_MS - 1;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(rootQueries(h).length).toBe(queries);
        h.world.now += 2;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(rootQueries(h).length).toBe(queries + 1);
    });
    it("A PAIR THIS DEVICE'S PASSKEY DOES NOT MAKE is there: nothing is added over it, now or on the next transactions; it is not listed among the app rows", async () => {
        const h = made({ roots: true });
        h.chain.roots = rootsOf("another");
        expect((await h.submit("shop")).methods).toEqual(["shop.act", "key-roots.publishAccount"]);
        expect((await h.submit("chat")).methods).toEqual(["chat.act"]);
        expect(h.chain.roots).toEqual(rootsOf("another"));
        expect(h.logged.filter((l) => l.includes("older key roots this device's passkey does not make")).length).toBe(1);
        expect(rootQueries(h).length).toBe(1);
        // (The mark is one the dock's list of other-passkey rows does not read as an app's or the account's row.)
        const kept = h.rows.get(ROOTS_MARK_KEY) ?? null;
        expect(isOtherMark(kept)).toBe(true);
        expect(appOfMarkKey(ROOTS_MARK_KEY)).toBeUndefined();
        expect(ROOTS_MARK_KEY).not.toEqual(markKey(""));
    });
    it("THE VAULT SAYS THE KEYS AND NO ROOTS, TWICE RUNNING: the directory is never asked about roots, nothing is added for them, the one transaction between goes without asking, and after the second the vault is not asked again for a day", async () => {
        const h = made();
        h.chain.firstContact = firstOf("this");
        const asks = async (app: string) => {
            const before = h.vaultAsked.length;
            expect((await h.submit(app)).methods).toEqual([`${app}.act`]);
            return h.vaultAsked.length > before;
        };
        // Asked; the one that follows: not asked; the one after: asked again, and it says none again.
        expect([await asks("shop"), await asks("shop"), await asks("shop")]).toEqual([true, false, true]);
        // TWICE RUNNING: no more for a day, from any app's page, though the vault would say them now.
        h.world.roots = true;
        const asked = h.vaultAsked.length;
        for (const app of ["shop", "chat", "shop"]) expect((await h.submit(app)).methods).toEqual([`${app}.act`]);
        expect(h.vaultAsked.length).toBe(asked);
        expect(rootQueries(h)).toEqual([]);
        h.world.now += MARK_FOR_MS + 1;
        expect((await h.submit("shop")).methods).toEqual(["shop.act", "key-roots.set"]);
    });
    it("`ks/roots` FAILS ONCE (the vault says the keys and, just then, no roots): the roots are not put off for a day; the transaction after the next asks again and carries `set`", async () => {
        const h = made({ roots: true });
        h.chain.firstContact = firstOf("this");
        h.world.roots = false;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        h.world.roots = true;
        // The one that follows goes without asking (as after a refusal); the one after carries it.
        const asked = h.vaultAsked.length;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(h.vaultAsked.length).toBe(asked);
        expect((await h.submit("shop")).methods).toEqual(["shop.act", "key-roots.set"]);
        expect(h.chain.roots).toEqual(rootsOf("this"));
        // And a failure, an answer, a failure are not two running.
        const g = made({ roots: true });
        g.chain.firstContact = firstOf("this");
        g.chain.rootsSaid = "refused";
        for (const says of [false, true, true, false, false, true, true]) {
            g.world.roots = says;
            g.world.now += UNREAD_FOR_MS + 1;
            expect((await g.submit("shop")).methods).toEqual(["shop.act"]);
        }
        g.chain.rootsSaid = undefined;
        g.world.now += UNREAD_FOR_MS + 1;
        expect((await g.submit("shop")).methods).toEqual(["shop.act", "key-roots.set"]);
    });
    it("THE ANSWER IS FOR ANOTHER ACCOUNT, is refused, or is no answer: nothing is added (never `set` on the word of a row that is not this account's), and the directory is left alone for a while", async () => {
        for (const said of [{ data: { roots: { account: "bob", state: "no-roots", roots: null } } }, { data: { roots: { account: "alice", state: "unknown", roots: null } } }, { data: { roots: null } }, { errors: [{ message: "no" }] }, "refused"]) {
            const h = made({ roots: true });
            h.chain.firstContact = firstOf("this");
            h.chain.rootsSaid = said;
            const sent = await h.submit("shop");
            expect(sent.answer?.method, JSON.stringify(said)).toBe("ok");
            expect(sent.methods, JSON.stringify(said)).toEqual(["shop.act"]);
            const queries = h.queries.length;
            expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
            expect(h.queries.length).toBe(queries);
            // With a true answer again, after the while, it rides.
            h.chain.rootsSaid = undefined;
            h.world.now += UNREAD_FOR_MS + 1;
            expect((await h.submit("shop")).methods, JSON.stringify(said)).toEqual(["shop.act", "key-roots.set"]);
        }
        expect(rootsRowOf(JSON.stringify({ data: { roots: { account: "alice", state: "no-roots", roots: null } } }), "alice")).toBeNull();
        expect(rootsRowOf(JSON.stringify({ data: { roots: { account: "alice", state: "no-roots", roots: null } } }), "bob")).toBeUndefined();
        expect(rootsRowOf(JSON.stringify({ data: { roots: { account: "alice", state: "roots", roots: { encRoot: "AB", sigRoot: "cd" } } } }), "alice")).toEqual({ enc: "ab", sig: "cd" });
        expect(rootsRowOf("not json", "alice")).toBeUndefined();
    });
    it("THE RACE: another device's pair landed between the read and the block: `set` does nothing there, THE PERSON'S TRANSACTION APPLIES, nothing is sent twice, and the read before the next append finds the pair", async () => {
        const h = made({ roots: true });
        h.chain.firstContact = firstOf("this");
        // (The directory still says none when it is read; the chain has the pair when the transaction comes.)
        h.chain.rootsSaid = { data: { roots: { account: "alice", state: "no-roots", roots: null } } };
        h.chain.roots = rootsOf("this");
        const first = await h.submit("shop");
        expect([first.answer?.method, first.methods]).toEqual(["ok", ["shop.act", "key-roots.set"]]);
        expect(h.submitted.length).toBe(1);
        expect(h.chain.roots).toEqual(rootsOf("this"));
        // The read before the next append finds the pair: nothing is added again, and it is read once.
        h.chain.rootsSaid = undefined;
        const queries = rootQueries(h).length;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect((await h.submit("chat")).methods).toEqual(["chat.act"]);
        expect(rootQueries(h).length).toBe(queries + 1);
    });
    it("THE RACE, LOST TO ANOTHER PASSKEY: the transaction applies and the pair there stays; THAT `set` APPLIED IS NOT TAKEN FOR \"mine is there\": the next read finds the other pair and remembers it", async () => {
        const h = made({ roots: true });
        h.chain.firstContact = firstOf("this");
        h.chain.rootsSaid = { data: { roots: { account: "alice", state: "no-roots", roots: null } } };
        h.chain.roots = rootsOf("another");
        const first = await h.submit("shop");
        expect([first.answer?.method, first.methods]).toEqual(["ok", ["shop.act", "key-roots.set"]]);
        expect(h.chain.roots).toEqual(rootsOf("another"));
        expect(h.rows.get(ROOTS_MARK_KEY) ?? null).toBeNull();
        h.chain.rootsSaid = undefined;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect(h.logged.filter((l) => l.includes("older key roots this device's passkey does not make")).length).toBe(1);
        expect(isOtherMark(h.rows.get(ROOTS_MARK_KEY) ?? null)).toBe(true);
        expect((await h.submit("chat")).methods).toEqual(["chat.act"]);
    });
    it("TWO IN A ROW refused by the chain with it: kept off that app's transactions for a day, and another app's still carries it", async () => {
        const h = made({ roots: true });
        h.chain.firstContact = firstOf("this");
        h.world.submitFails = "chain: the action aborted";
        expect((await h.submit("shop")).methods).toEqual(["shop.act", "key-roots.set"]);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect((await h.submit("shop")).methods).toEqual(["shop.act", "key-roots.set"]);
        h.world.submitFails = undefined;
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
        expect((await h.submit("chat")).methods).toEqual(["chat.act", "key-roots.set"]);
    });
    it("WHERE NOTHING IS ADDED: the terminal page, a transaction to be confirmed, key-roots' own page, a vault that does not say, the edge of fuel", async () => {
        const h = made({ roots: true });
        expect((await h.submit("shop", 1, {}, { shell: "cli" })).methods).toEqual(["shop.act"]);
        expect((await h.submit("shop", 1, { confirm: true })).sent).toBeUndefined();
        expect((await h.submit("key-roots")).methods).toEqual(["key-roots.act"]);
        expect(h.vaultAsked).toEqual([]);
        h.world.vault = "locked";
        const locked = await h.submit("shop");
        expect([locked.answer?.method, locked.methods]).toEqual(["ok", ["shop.act"]]);
        h.world.vault = undefined;
        h.world.fuel = { balance: "1.0000", least: "10.0000" };
        const short = await h.submit("shop");
        expect([short.answer?.method, short.methods]).toEqual(["ok", ["shop.act"]]);
        h.world.fuel = { balance: "9.0000", least: "10.0000" };
        expect((await h.submit("shop")).methods).toEqual(["shop.act", "key-roots.set", "key-roots.publishAccount"]);
    });
    it("TWO TRANSACTIONS ASKED FOR TOGETHER: the pair rides ONE of them (the second would be refused by the chain); and with room for one action more, it waits for the app's row", async () => {
        const h = made({ roots: true });
        h.chain.firstContact = firstOf("this");
        const [a, b] = await Promise.all([h.submit("shop"), h.submit("chat")]);
        expect(h.submitted.filter((sent) => sent.actions.some((x) => x.method === "set")).length).toBe(1);
        expect([a.answer?.method, b.answer?.method]).toEqual(["ok", "ok"]);
        const full = made({ roots: true });
        expect(await full.publish("shop", KEY_PLAIN)).toBe(PENDING);
        const edge = await full.submit("shop", MAX_ACTIONS - 1);
        expect(edge.suffix).toEqual([keyAction("shop")]);
        expect((await full.submit("shop", MAX_ACTIONS)).suffix).toEqual([]);
        expect((await full.submit("shop")).suffix).toEqual([rootsAction(), accountAction()]);
    });
});

describe("A PUBLICATION THAT IS DUE AND CANNOT BE MADE IS SAID, never passed over: the dock is told why, once, and it is due again with the next transaction", () => {
    it("the vault does not say the keys (this browser keeps it apart): the transaction goes as it was, the dock is told `vault-not-here` ONCE, and the next transaction asks the vault again", async () => {
        const h = made({ roots: true });
        const shop = h.docked("shop");
        h.world.vault = "not-here";
        const first = await shop.submit();
        expect([first.answer?.method, first.methods]).toEqual(["ok", ["shop.act"]]);
        expect(shop.told).toEqual(["vault-not-here"]);
        // THE NEXT TRANSACTION TRIES AGAIN (nothing was marked, nothing is left alone): the vault is asked anew.
        const asked = h.vaultAsked.length;
        const second = await shop.submit();
        expect(second.methods).toEqual(["shop.act"]);
        expect(h.vaultAsked.length).toBeGreaterThan(asked);
        // ...and the same reason is not said a second time.
        expect(shop.told).toEqual(["vault-not-here"]);
        // ANOTHER REASON is said.
        h.world.vault = "locked";
        await shop.submit();
        expect(shop.told).toEqual(["vault-not-here", "vault-locked"]);
        // THE VAULT SAYS THEM: the publication rides THAT transaction, and the dock is told that it does.
        h.world.vault = undefined;
        const made_ = await shop.submit();
        expect(made_.methods).toEqual(["shop.act", "key-roots.set", "key-roots.publishAccount"]);
        expect(shop.told).toEqual(["vault-not-here", "vault-locked", ""]);
        // Nothing more is said while nothing waits.
        await shop.submit();
        expect(shop.told.length).toBe(3);
    });
    it("the directory cannot be read, the fuel is short, the transaction is full: each is said by its own word", async () => {
        const unread = made();
        const a = unread.docked("shop");
        unread.chain.answers = false;
        await a.submit();
        expect(a.told).toEqual(["directory-unread"]);
        const short = made();
        const b = short.docked("shop");
        short.world.fuel = { balance: "1.0000", least: "100.0000" };
        await b.submit();
        expect(b.told).toEqual(["fuel-short"]);
        const full = made();
        const c = full.docked("shop");
        expect((await c.submit(MAX_ACTIONS)).methods.length).toBe(MAX_ACTIONS);
        expect(c.told).toEqual(["no-room"]);
    });
    it("nothing is said where nothing was due: the rows are there, or the network has no key directory", async () => {
        const h = made({ roots: true });
        const shop = h.docked("shop");
        await shop.submit();
        await shop.submit();
        h.world.vault = "not-here";
        await shop.submit();
        expect(shop.told).toEqual([]);
        const none = made();
        const page = none.docked("shop");
        none.chain.gone = true;
        await page.submit();
        await page.submit();
        expect(page.told).toEqual([]);
    });
    it("a page that is not in the dock has nobody to tell: nothing is counted as said, and the dock is told with the first transaction made from it", async () => {
        const h = made();
        h.world.vault = "not-here";
        await h.submit("shop");
        const shop = h.docked("shop");
        await shop.submit();
        expect(shop.told).toEqual(["vault-not-here"]);
    });
});
