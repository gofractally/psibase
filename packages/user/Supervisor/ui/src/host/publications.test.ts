// @vitest-environment node
// PENDING PUBLICATIONS (publications.ts) as the host runs them (host.ts `submit`, `app_publish`): what is added to
// a transaction the user makes, that THE REAL CHECK (consent.ts) passes it, and every case where nothing is added
// and the user's transaction goes exactly as it was.
import { describe, expect, it } from "vitest";

import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import { BytesMap } from "./tables";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type SubmitRequest } from "./host";
import { MARKS_TABLE, MARK_FOR_MS, MAX_ACTIONS, NO_VAULT, OTHER_KIND, OTHER_PASSKEY, PENDING, PUBLISHED, REMOVED, ROOTS_MARK_KEY, UNREAD_FOR_MS, appOfMarkKey, chainRefused, isOtherMark, isRemovedMark, markBytes, markKey, removedMark, rootsQuery, rootsRowOf, rowsOf, rowsQuery } from "./publications";
import { HOST_OWN_APP } from "./storage-keys";
import { KEY_EXTENDED, KEY_PLAIN, accountNumber, methodNumber, packPublishAccount, packPublishAppKey, packSetRoots } from "./transaction";
import { type WrittenHostCall, appliedOf, handedOut } from "../test/handed-out";
import { byNumber, channelOf, writtenWith } from "../test/named";

/** The directory and its three methods as a transaction the host holds names them: by number. */
const KEY_ROOTS = accountNumber("key-roots")!;
const [SET, PUBLISH_ACCOUNT, PUBLISH_APP_KEY] = ["set", "publishAccount", "publishAppKey"].map(methodNumber);
/** An action of a transaction that was handed on, read by its numbers: `service.method`, the method as this file writes it. */
const written = writtenWith("publishAccount", "publishAppKey");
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
/** (`world.roots` says the same from then on: a test turns it off and on.) */
/** `roots`: this vault says the account's two older key roots (as every vault with a passkey's secret does); without it, it says the keys and no roots. */
const made = (options: { vault?: "none" | string; passkey?: string; roots?: boolean } = {}) => {
    const passkey = options.passkey ?? "this";
    /** The directory's rows for alice: the chain. */
    /** `roots`: the account's older pair as the directory has it (null: none); `rootsSaid`: what the directory answers about them instead, where a test says. */
    const chain = { firstContact: "", keys: new Map<string, Row>(), answers: true, gone: false, block: 100, roots: null as { enc: string; sig: string } | null, rootsSaid: undefined as unknown };
    const world = { now: 1_000_000, roots: options.roots ?? false, vault: options.vault as string | undefined, submitFails: undefined as string | undefined, applies: true };
    const submitted: SubmitRequest[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    const queries: { query: string; atLeast: number }[] = [];
    /** The service of every query this host made of the node, in order. */
    const asked: string[] = [];
    const vaultAsked: { op: string; page?: Channel }[] = [];
    const logged: string[] = [];
    const rows = new BytesMap<Uint8Array>();
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        // (The marks are the host's own rows: table `MARKS_TABLE` under `HOST_OWN_APP`, and under no app's name.)
        tables: {
            get: async (app: string, table: string, key: Uint8Array) => app === HOST_OWN_APP && table === MARKS_TABLE ? rows.get(key) ?? null : null,
            apply: async (app: string, writes: { table: string; key: Uint8Array; value: Uint8Array | null }[]) => {
                for (const w of writes) {
                    expect([app, w.table]).toEqual([HOST_OWN_APP, MARKS_TABLE]);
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
                      // (The vault answers BYTES; the directory's rows below are the chain's hex.)
                      if (request.op === "ks/account-keys") return { ok: true, value: { firstContact: bytesOf(firstOf(passkey)) } };
                      if (request.op === "ks/app-pub") return { ok: true, value: { key: bytesOf(plainOf(passkey, request.app)) } };
                      if (request.op === "ks/app-xpub") return { ok: true, value: { key: bytesOf(extendedOf(passkey, request.app)) } };
                      if (request.op === "ks/roots" && world.roots) return { ok: true, value: { enc: bytesOf(rootsOf(passkey).enc), sig: bytesOf(rootsOf(passkey).sig) } };
                      return { ok: false, code: "invalid-input" };
                  },
              }),
        // The node: the transaction's publish actions do what the service does (create-only: nothing over a row).
        submit: async (request: SubmitRequest) => {
            submitted.push({ ...request, actions: request.actions.map((a) => ({ ...a })) });
            if (world.submitFails) throw new Error(world.submitFails);
            // `set` FROM NONE ONLY CREATES, as the service does (KeyRoots/service, whose own test holds it to that):
            // over a pair that is there it does nothing and the transaction applies.
            const set = request.actions.find((a) => a.service === KEY_ROOTS && a.method === SET);
            chain.block += 1;
            // (The two roots are the last 130 bytes of `set`'s arguments.)
            if (set && world.applies && !chain.roots) chain.roots = { enc: hexOf(set.data.slice(-130, -65)), sig: hexOf(set.data.slice(-65)) };
            if (world.applies)
                for (const a of request.actions) {
                    if (a.service !== KEY_ROOTS) continue;
                    // (suite u8 at 4, the key after the 9-byte head; app u64 at 4, kind at 12, the key after 17.)
                    if (a.method === PUBLISH_ACCOUNT && chain.firstContact === "") chain.firstContact = hexOf(a.data.slice(9));
                    if (a.method === PUBLISH_APP_KEY) {
                        const app = [...["shop", "chat", "notes"]].find((name) => hexOf(packPublishAppKey(accountNumber(name)!, KEY_PLAIN, new Uint8Array(0))).slice(8, 24) === hexOf(a.data.slice(4, 12)))!;
                        if (!chain.keys.has(app)) chain.keys.set(app, { kind: a.data[12], key: hexOf(a.data.slice(17)) });
                    }
                }
            return { block: chain.block };
        },
        query: async (service: string, _type: string, body: Uint8Array, atLeast?: number) => {
            const query = new TextDecoder().decode(body);
            asked.push(service);
            queries.push({ query, atLeast: atLeast ?? 0 });
            // (THIS NODE HAS THE KEY DIRECTORY AND NO OTHER SERVICE: of any other it says 404, as it does of the
            // directory itself on a network without the package.)
            if (service !== "key-roots" || chain.gone) throw new Error("refused: the node refused the query (404): no such service");
            if (!chain.answers) throw new Error("refused: the node refused the query (400)");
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
    const inner = host as unknown as {
        channels: Set<Channel>;
        open: Map<number, { channel: Channel; id: number }>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        applied(id: number, packed: Uint8Array): void;
    };
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    // (A transaction that was applied is answered by one packed `Applied`, and by nothing written as JSON: noted as `applied`.)
    inner.applied = (id, packed) => void answers.push({ id, method: "applied", json: JSON.stringify(appliedOf(packed)) });
    let last = 100;
    let roots = 0;
    const pages = new Map<string, Channel>();
    /** A page of `app` (its one channel here), with a call open at a root of its own. */
    const page = (app: string, change: Partial<Channel> = {}) => {
        const name = `${app} ${JSON.stringify(change)}`;
        if (!pages.has(name)) pages.set(name, channelOf({ app, send: () => undefined, ...change }));
        return pages.get(name)!;
    };
    const answerOf = async (id: number) => {
        await turns();
        const answer = answers.find((a) => a.id === id);
        return answer && { method: answer.method, value: JSON.parse(answer.json) };
    };
    /**
     * `app`'s plugin submits `count` actions of its own from `app`'s page; answers what left for the key store (or the
     * refusal). The transaction is handed over as the broker hands one out, one packed record (../test/handed-out.ts).
     */
    const submit = async (app: string, count = 1, extra: Partial<WrittenHostCall> = {}, change: Partial<Channel> = {}) => {
        const channel = page(app, change);
        const root = ++roots;
        inner.open.set(root, { channel, id: 1 });
        const id = ++last;
        const before = submitted.length;
        const actions = Array.from({ length: count }, (_, i) => ({ service: app, method: "act", data: hexOf(Uint8Array.of(1, 2, i)) }));
        inner.hostCall(handedOut({ id, from: app, app, origin: app, root, own: true, notification: false, confirm: false, method: "submit", json: JSON.stringify({ actions }), ...extra }));
        const answer = await answerOf(id);
        const sent = submitted[before];
        return { answer, sent, methods: sent?.actions.map((a) => written(a)) ?? [], suffix: sent?.actions.slice(count) ?? [], channel };
    };
    /** `app`'s plugin calls `app_publish(kind)`. */
    const publish = async (app: string, kind: number, origin = app) => {
        const id = ++last;
        inner.hostCall({ id, from: app, app, origin, root: 0, own: false, notification: false, method: "app_publish", json: JSON.stringify({ kind }) });
        return (await answerOf(id))?.value;
    };
    /** A page of `app` IN THE DOCK (attached to this host), and what the dock was told on its channel about publications. */
    const docked = (app: string) => {
        const told: string[] = [];
        const channel = page(app, { shell: "home", send: (payload) => void (payload.kind === "dock-unpublished" && told.push(payload.why)) });
        inner.channels.add(channel);
        return { told, submit: (count = 1, extra: Partial<WrittenHostCall> = {}) => submit(app, count, extra, { shell: "home", send: channel.send }) };
    };
    return { chain, world, submitted, queries, asked, vaultAsked, logged, rows, submit, publish, passkey, docked };
};
// (Each as the host holds it: the service and the method by number.)
const rootsAction = (passkey = "this") => byNumber({ service: "key-roots", method: "set", data: packSetRoots(bytesOf(rootsOf(passkey).enc), bytesOf(rootsOf(passkey).sig)) });
const accountAction = (passkey = "this") => byNumber({ service: "key-roots", method: "publishAccount", data: packPublishAccount(bytesOf(firstOf(passkey))) });
const keyAction = (app: string, kind: 1 | 2 = KEY_PLAIN, passkey = "this") => byNumber({ service: "key-roots", method: "publishAppKey", data: packPublishAppKey(accountNumber(app)!, kind, bytesOf(kind === KEY_PLAIN ? plainOf(passkey, app) : extendedOf(passkey, app))) });

describe("the account's row rides the account's next transaction of any kind", () => {
    it("an ordinary transaction carries `publishAccount` last, passes the check, and the row is there; the next carries nothing and asks nothing", async () => {
        const h = made();
        const first = await h.submit("shop", 2);
        expect(first.answer?.method).toBe("applied");
        expect(first.methods).toEqual(["shop.act", "shop.act", "key-roots.publishAccount"]);
        expect(first.suffix).toEqual([accountAction()]);
        // THE FAULT: the line that says what was added names the method by the text of its number (small letters), or by nothing.
        expect(h.logged.filter((l) => l.includes("added to this transaction"))).toEqual(["publication: publishAccount added to this transaction of shop"]);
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
        expect(sent.answer?.method).toBe("applied");
        expect(sent.suffix).toEqual([keyAction("shop")]);
        expect(h.chain.keys.get("shop")).toEqual({ kind: KEY_PLAIN, key: plainOf("this", "shop") });
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PUBLISHED);
        expect((await h.submit("shop")).methods).toEqual(["shop.act"]);
    });
    it("both rows in one transaction, the account's first: exactly the shape the check takes; an extended key where the app asked for one", async () => {
        const h = made();
        expect(await h.publish("shop", KEY_EXTENDED)).toBe(PENDING);
        const sent = await h.submit("shop");
        expect(sent.answer?.method).toBe("applied");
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
            expect(sent.answer?.method).toBe("applied");
            expect(sent.methods).toEqual(["shop.act", "shop.act"]);
            // Nothing is remembered of it: the next transaction asks again, and with a vault that answers it rides.
            h.world.vault = undefined;
            expect((await h.submit("shop")).suffix).toEqual([accountAction()]);
        }
        const bare = made({ vault: "none" });
        const sent = await bare.submit("shop");
        expect([sent.answer?.method, sent.methods]).toEqual(["applied", ["shop.act"]]);
        expect(bare.queries).toEqual([]);
    });
    it("AN OLDER DIRECTORY, or a node that does not answer: no suffix, the transaction succeeds, and the directory is left alone for a while", async () => {
        const h = made();
        h.chain.answers = false;
        await h.publish("shop", KEY_PLAIN);
        const sent = await h.submit("shop");
        expect([sent.answer?.method, sent.methods]).toEqual(["applied", ["shop.act"]]);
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
        expect([sent.answer?.method, sent.methods]).toEqual(["applied", ["shop.act"]]);
        expect(h.queries.length).toBe(1);
        const vault = h.vaultAsked.length;
        // Past the minute an unread directory is left alone for, past a day, and from another app's page: no read, no vault, the transaction as it was.
        for (const [later, app] of [[UNREAD_FOR_MS + 1, "shop"], [MARK_FOR_MS + 1, "shop"], [1, "chat"]] as const) {
            h.world.now += later;
            const next = await h.submit(app);
            expect([next.answer?.method, next.methods]).toEqual(["applied", [`${app}.act`]]);
        }
        expect([h.queries.length, h.vaultAsked.length]).toEqual([1, vault]);
    });
    it("for a transaction to be confirmed, and for key-roots' own page: nothing, and no vault is asked", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        const asked = h.vaultAsked.length;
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
        expect([full.answer?.method, full.sent.actions.length]).toEqual(["applied", MAX_ACTIONS]);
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
        expect(sent.answer?.method).toBe("applied");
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
        expect([retry.answer?.method, retry.methods]).toEqual(["applied", ["shop.act"]]);
        expect(await h.publish("shop", KEY_PLAIN)).toBe(PENDING);
        // No day is waited: the next one carries both, and they are there.
        const after = await h.submit("shop");
        expect([after.answer?.method, after.suffix]).toEqual(["applied", [accountAction(), keyAction("shop")]]);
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
            const refused = await h.submit("shop", 1, { json: JSON.stringify({ actions: [{ service: "tokens", method: "transfer", data: "01" }] }) });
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

describe("THE PUBLICATION WAITS ON NO OTHER SERVICE: only the key directory is asked before the rows ride", () => {
    it("a node whose one service is the key directory: the rows ride the person's next transaction, and no other service was asked anything", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        const sent = await h.submit("shop");
        expect([sent.answer?.method, sent.suffix]).toEqual(["applied", [accountAction(), keyAction("shop")]]);
        expect([...new Set(h.asked)]).toEqual(["key-roots"]);
    });
});

describe("TWO TRANSACTIONS ASKED FOR TOGETHER: a row rides ONE of them", () => {
    it("the second carries nothing while the first is not settled (it would pay for an action that does nothing); `same` is final", async () => {
        const h = made();
        await h.publish("shop", KEY_PLAIN);
        await Promise.all([h.submit("shop"), h.submit("shop"), h.submit("chat")]);
        expect(h.submitted.length).toBe(3);
        const suffixes = h.submitted.map((sent) => sent.actions.filter((a) => a.service === KEY_ROOTS).map((a) => written(a)));
        expect(suffixes.flat().sort()).toEqual(["key-roots.publishAccount", "key-roots.publishAppKey"]);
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
        expect((await h.submit("shop")).suffix.filter((a) => a.method === PUBLISH_APP_KEY)).toEqual([]);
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
        // (What is no mark's bytes: a mark cut short, and the text an earlier form kept.)
        expect([removedMark(5).subarray(1), new TextEncoder().encode("removed:5")].map(isRemovedMark)).toEqual([false, false]);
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
        expect(first.answer?.method).toBe("applied");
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
        expect(first.answer?.method).toBe("applied");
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
            expect(sent.answer?.method, JSON.stringify(said)).toBe("applied");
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
        expect([first.answer?.method, first.methods]).toEqual(["applied", ["shop.act", "key-roots.set"]]);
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
        expect([first.answer?.method, first.methods]).toEqual(["applied", ["shop.act", "key-roots.set"]]);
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
    it("WHERE NOTHING IS ADDED: a transaction to be confirmed, key-roots' own page, a vault that does not say", async () => {
        const h = made({ roots: true });
        expect((await h.submit("shop", 1, { confirm: true })).sent).toBeUndefined();
        expect((await h.submit("key-roots")).methods).toEqual(["key-roots.act"]);
        expect(h.vaultAsked).toEqual([]);
        h.world.vault = "locked";
        const locked = await h.submit("shop");
        expect([locked.answer?.method, locked.methods]).toEqual(["applied", ["shop.act"]]);
        h.world.vault = undefined;
        expect((await h.submit("shop")).methods).toEqual(["shop.act", "key-roots.set", "key-roots.publishAccount"]);
    });
    it("TWO TRANSACTIONS ASKED FOR TOGETHER: the pair rides ONE of them (the second would be refused by the chain); and with room for one action more, it waits for the app's row", async () => {
        const h = made({ roots: true });
        h.chain.firstContact = firstOf("this");
        const [a, b] = await Promise.all([h.submit("shop"), h.submit("chat")]);
        expect(h.submitted.filter((sent) => sent.actions.some((x) => x.method === SET)).length).toBe(1);
        expect([a.answer?.method, b.answer?.method]).toEqual(["applied", "applied"]);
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
        expect([first.answer?.method, first.methods]).toEqual(["applied", ["shop.act"]]);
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
    it("the directory cannot be read, the transaction is full: each is said by its own word", async () => {
        const unread = made();
        const a = unread.docked("shop");
        unread.chain.answers = false;
        await a.submit();
        expect(a.told).toEqual(["directory-unread"]);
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
