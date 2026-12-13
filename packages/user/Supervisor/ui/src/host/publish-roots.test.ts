// @vitest-environment node
// An account's key roots are published on the person's press (publish-roots.ts): who may ask, that nothing is sent
// without the press or when a page starts, what is sent, and that nothing a page or a plugin asks for can carry the
// same action (consent.ts).
import { readFileSync } from "node:fs";

import { sha256 } from "@noble/hashes/sha256";
import { describe, expect, it } from "vitest";

import type { AppKeySaid } from "./app-keys";
import { denied } from "./consent";
import { type KeyRow, OTHER_FOR_MS, type Roots, type RootsDoors, ensureRoots, keyRowsAsked, packRemove, packRemoveAccount, packSet, rootsAsked, rootsState, rootsWhose } from "./publish-roots";
import { accountNumber, actionsOf, claimsOf, methodNumber, signedOf } from "./transaction";

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const MINE: Roots = { enc: "02" + "11".repeat(64), sig: "03" + "22".repeat(64) };
const OTHER: Roots = { enc: "02" + "33".repeat(64), sig: "03" + "44".repeat(64) };
const DER = "3059301306072a8648ce3d020106082a8648ce3d030107034200" + "ab".repeat(32);
const SIGNATURE = "cd".repeat(64);

const made = (o: { vault?: Roots | AppKeySaid; chain?: Roots | null | Error; signs?: AppKeySaid; push?: Error; rows?: KeyRow[] | Error; others?: string[]; accountRow?: boolean; mine?: boolean | "untold" } = {}) => {
    let rows: KeyRow[] | Error = o.rows ?? [];
    const asked: string[] = [];
    const pushed: Uint8Array[] = [];
    const kept = new Map<string, string>();
    const held = new Set<string>();
    const others = new Set<string>(o.others ?? []);
    let accountRow = o.accountRow ?? false;
    let now = 1_000_000;
    let row: Roots | null | Error = o.chain === undefined ? null : o.chain;
    const doors: RootsDoors = {
        chain: "c0ffee",
        vault: async (request) => {
            asked.push(request.op === "ks/sign" ? `sign ${request.publicKey} ${request.digest}` : `roots ${request.account}`);
            if (request.op === "ks/sign") return o.signs ?? { ok: true, value: { signature: SIGNATURE } };
            const said = o.vault ?? MINE;
            return "ok" in said ? said : { ok: true, value: said };
        },
        rows: async (account) => {
            asked.push(`rows ${account}`);
            if (rows instanceof Error) throw rows;
            return rows.map((row) => ({ ...row }));
        },
        published: async (account) => {
            asked.push(`row ${account}`);
            if (row instanceof Error) throw row;
            return row;
        },
        activeKey: async () => ({ verifier: "verify-sig", der: DER }),
        head: async () => ({ refBlockIndex: 7, refBlockSuffix: 3141592653, time: "2027-01-15T08:00:00.750000Z" }),
        push: async (signed) => {
            if (o.push) throw o.push;
            pushed.push(signed);
            // (What the chain does with it: a `set` makes the roots' row; a `removeAppKey` takes that app's row away.)
            const sent = actionsOf(signedOf(signed).transaction)[0];
            if (sent.method === methodNumber("removeAccount")) accountRow = false;
            else if (sent.method === methodNumber("removeAppKey") && !(rows instanceof Error)) rows = rows.filter((r) => hex(packRemove(r.app)!) !== hex(sent.data));
            else row = MINE;
        },
        sha256: async (bytes) => sha256(bytes),
        kept: { get: (k) => kept.get(k) ?? null, set: (k, v) => void kept.set(k, v) },
        hold: async (account, app) => void (asked.push(`hold ${account} ${app}`), held.add(app)),
        release: async (account, app) => void (asked.push(`release ${account} ${app}`), held.delete(app), others.delete(app)),
        accountRow: async () => accountRow,
        others: async () => [...others],
        // (What the chain and the vault say now of a row: by default a marked row is not this device's.)
        mine: async (account, app) => (asked.push(`mine ${account} ${app}`), o.mine === "untold" ? undefined : (o.mine ?? !others.has(app))),
        held: async () => [...held],
        now: () => now,
    };
    return { doors, asked, pushed, kept, held, others, hasAccountRow: () => accountRow, later: (ms: number) => void (now += ms), setRow: (r: Roots | null) => void (row = r) };
};

describe("the platform publishes an account's key roots", () => {
    it("an account with no row: ONE transaction of one action, key-roots::set(0, 1, the vault's two roots), sent by the account, signed over its bytes by the account's key", async () => {
        const h = made();
        expect(await ensureRoots("bob", h.doors)).toBe("published");
        expect(h.pushed.length).toBe(1);
        const { transaction, proofs } = signedOf(h.pushed[0]);
        const actions = actionsOf(transaction);
        expect(actions.length).toBe(1);
        expect(actions[0].sender).toBe(accountNumber("bob"));
        expect(actions[0].service).toBe(accountNumber("key-roots"));
        expect(actions[0].method).toBe(methodNumber("set"));
        expect(hex(actions[0].data)).toBe(hex(packSet(MINE)));
        // The roots are in the action as the vault said them, and the row is only ever created (version 0).
        expect(hex(actions[0].data)).toContain(MINE.enc);
        expect(hex(actions[0].data)).toContain(MINE.sig);
        expect(claimsOf(transaction).map((c) => [c.service, hex(c.data)])).toEqual([[accountNumber("verify-sig"), DER]]);
        expect(proofs.map(hex)).toEqual([SIGNATURE]);
        // What the vault signed is the hash of exactly the transaction that was sent.
        expect(h.asked).toEqual(["roots bob", "row bob", `sign ${DER} ${hex(sha256(transaction))}`]);
    });

    it("is idempotent and quiet: a second time nothing is asked of the vault or the chain, and nothing is sent", async () => {
        const h = made();
        await ensureRoots("bob", h.doors);
        h.asked.length = 0;
        expect(await ensureRoots("bob", h.doors)).toBe("same");
        expect(h.asked).toEqual([]);
        expect(h.pushed.length).toBe(1);
        // Another account of the same device is its own question.
        expect(await ensureRoots("carol", h.doors)).toBe("same");
        expect(h.asked).toEqual(["roots carol", "row carol"]);
    });

    it("a row with this vault's roots (another device published them): nothing is sent, and it is remembered", async () => {
        const h = made({ chain: MINE });
        expect(await ensureRoots("bob", h.doors)).toBe("same");
        expect(h.pushed).toEqual([]);
        expect(h.asked).toEqual(["roots bob", "row bob"]);
        expect([...h.kept.values()]).toEqual(["same"]);
    });

    it("a row with OTHER roots (a second passkey): nothing is sent and nothing is signed, now or later; the chain is read again after a day", async () => {
        const h = made({ chain: OTHER });
        expect(await ensureRoots("bob", h.doors)).toBe("other-passkey");
        expect(h.asked).toEqual(["roots bob", "row bob"]);
        h.asked.length = 0;
        expect(await ensureRoots("bob", h.doors)).toBe("other-passkey");
        expect(h.asked).toEqual([]);
        h.later(OTHER_FOR_MS + 1);
        expect(await ensureRoots("bob", h.doors)).toBe("other-passkey");
        expect(h.asked).toEqual(["roots bob", "row bob"]);
        expect(h.pushed).toEqual([]);
        // One differing root is enough.
        const half = made({ chain: { enc: MINE.enc, sig: OTHER.sig } });
        expect(await ensureRoots("bob", half.doors)).toBe("other-passkey");
        expect(half.pushed).toEqual([]);
    });

    it("a vault that cannot say the roots (locked, not here, kept apart, a malformed answer): the chain is not even read", async () => {
        for (const vault of [
            { ok: false, code: "locked" },
            { ok: false, code: "not-here", detail: { partition: true } },
            { ok: true, value: { enc: MINE.enc } },
            { ok: true, value: { enc: MINE.enc, sig: MINE.enc } },
            { ok: true, value: { enc: "04" + "11".repeat(64), sig: MINE.sig } },
            { ok: true, value: { enc: MINE.enc.slice(2), sig: MINE.sig } },
        ] as AppKeySaid[]) {
            const h = made({ vault });
            expect(await ensureRoots("bob", h.doors), JSON.stringify(vault).slice(0, 60)).toBe("no-vault");
            expect(h.asked).toEqual(["roots bob"]);
            expect(h.kept.size).toBe(0);
        }
    });

    it("what could not be read or was not applied decides nothing: it throws, nothing is remembered, and the next page tries again", async () => {
        const unread = made({ chain: new Error("refused: the node refused the query (404)") });
        await expect(ensureRoots("bob", unread.doors)).rejects.toThrow(/refused/);
        expect(unread.pushed).toEqual([]);
        expect(unread.kept.size).toBe(0);
        const refused = made({ push: new Error("chain: the row is not at the version this was made for") });
        await expect(ensureRoots("bob", refused.doors)).rejects.toThrow(/^chain: /);
        expect(refused.kept.size).toBe(0);
        // (The race it lost: the other device's row is there for the next page.)
        refused.setRow(MINE);
        expect(await ensureRoots("bob", refused.doors)).toBe("same");
        const unsigned = made({ signs: { ok: false, code: "no-key" } });
        expect(await ensureRoots("bob", unsigned.doors)).toBe("no-vault");
        expect(unsigned.pushed).toEqual([]);
        await expect(ensureRoots("Not An Account", made().doors)).rejects.toThrow(/not an account/);
    });

    it("no page and no plugin can have the same action signed: key-roots is on the denylist of the one check", () => {
        expect(denied("key-roots")).toBe(true);
    });
});

describe("the door: the dock's `key-roots` request", () => {
    const dock = { app: "home" };

    it("the dock's own channel, for the account its host runs as; the press is the boolean true and nothing else", () => {
        expect(rootsWhose("home", dock, "alice", { as: "alice", press: true })).toEqual({ ok: true, account: "alice", press: true });
        expect(rootsWhose("home", dock, "alice", { as: "alice", press: false })).toEqual({ ok: true, account: "alice", press: false });
        for (const press of [undefined, 1, "true", {}, null]) expect(rootsWhose("home", dock, "alice", { as: "alice", press })).toEqual({ ok: true, account: "alice", press: false });
    });

    it("REFUSED FROM ANY OTHER ORIGIN: an app's page at its own address, an app's page the dock shows, the terminal page, the sign-in pages", () => {
        for (const press of [true, false]) {
            expect(rootsWhose("chat", { app: "chat" }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
            expect(rootsWhose("key-roots", { app: "key-roots" }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
            expect(rootsWhose("supervisor", { app: "supervisor" }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
            expect(rootsWhose("home", { app: "chat", shell: "home" }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
            expect(rootsWhose("home", { app: "home", shell: "home", terminal: true }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
            expect(rootsWhose("cli", { app: "home", shell: "cli" }, "alice", { as: "alice", press })).toMatchObject({ ok: false, code: "refused" });
        }
    });

    it("only for the account the dock's host runs as", () => {
        expect(rootsWhose("home", dock, "alice", { as: "bob", press: true })).toMatchObject({ ok: false, code: "another-account" });
        expect(rootsWhose("home", dock, undefined, { as: "alice", press: true })).toMatchObject({ ok: false, code: "another-account" });
        expect(rootsWhose("home", dock, "", { as: "", press: true })).toMatchObject({ ok: false, code: "another-account" });
        expect(rootsWhose("home", dock, "alice", { as: 7, press: true })).toMatchObject({ ok: false, code: "another-account" });
    });

    it("WITHOUT A PRESS NOTHING IS SENT and the vault is not asked: only whether the row is there", async () => {
        const none = made();
        expect(await rootsAsked("bob", false, none.doors)).toBe("unpublished");
        expect(await rootsState("bob", none.doors)).toBe("unpublished");
        expect(none.pushed).toEqual([]);
        expect(none.asked).toEqual(["row bob", "row bob"]);
        expect(none.kept.size).toBe(0);
        // (Anything that is not the boolean true is no press, here too.)
        expect(await rootsAsked("bob", "true" as unknown as boolean, none.doors)).toBe("unpublished");
        expect(none.pushed).toEqual([]);
        const there = made({ chain: OTHER });
        expect(await rootsAsked("bob", false, there.doors)).toBe("published");
        expect(there.asked).toEqual(["row bob"]);
        const unread = made({ chain: new Error("refused: the node refused the query (404)") });
        await expect(rootsAsked("bob", false, unread.doors)).rejects.toThrow(/refused/);
        expect(unread.pushed).toEqual([]);
    });

    it("WITH THE PRESS: published once; then this device remembers and asks nobody", async () => {
        const h = made();
        expect(await rootsAsked("bob", true, h.doors)).toBe("published");
        expect(h.pushed.length).toBe(1);
        const before = h.asked.length;
        expect(await rootsAsked("bob", true, h.doors)).toBe("published");
        expect(await rootsAsked("bob", false, h.doors)).toBe("published");
        expect(h.pushed.length).toBe(1);
        expect(h.asked.length).toBe(before);
        // (Another passkey's roots, or a vault that cannot answer: said, and nothing sent.)
        const other = made({ chain: OTHER });
        expect(await rootsAsked("bob", true, other.doors)).toBe("other-passkey");
        expect(other.pushed).toEqual([]);
        const locked = made({ vault: { ok: false, code: "vault-locked" } });
        expect(await rootsAsked("bob", true, locked.doors)).toBe("no-vault");
        expect(locked.pushed).toEqual([]);
    });

    it("NOTHING RUNS AT START-UP: the frame calls the publisher only in its answer to `key-roots`, and its entry has no timer for it", () => {
        const source = (name: string) => readFileSync(new URL(name, import.meta.url), "utf8");
        const frame = source("./frame.ts");
        const calls = [...frame.matchAll(/legacy\.roots\??\.?\(/g)];
        expect(calls.length).toBe(1);
        const handler = frame.indexOf('if (request.action === "key-roots") {');
        const next = frame.indexOf('if (request.action === "user-preferences") {');
        expect(handler).toBeGreaterThan(0);
        expect(calls[0].index).toBeGreaterThan(handler);
        expect(calls[0].index).toBeLessThan(next);
        // (And only after the door said whose it is, with the press the door read.)
        expect(frame.slice(handler, calls[0].index)).toContain("rootsWhose(app, page.channel");
        expect(frame.slice(calls[0].index, next)).toContain("whose.press");
        const entry = source("../host-entry.ts");
        expect(entry).not.toMatch(/setTimeout|setInterval/);
        expect([...entry.matchAll(/ensureRoots|rootsAsked\(/g)].length).toBe(1);
        // (The publisher itself is reached through the one door.)
        const callers = ["./host.ts", "./remote.ts", "./worker.ts", "../supervisor.ts", "../main.ts"].filter((name) => /ensureRoots\(|rootsAsked\(|import\(?[^;]*publish-roots"/.test(source(name)));
        expect(callers).toEqual([]);
    });
});

describe("the account's own published keys, for the dock's panel (`key-rows`)", () => {
    const ROWS: KeyRow[] = [
        { app: "chat", kind: 2 },
        { app: "notes-x", kind: 1 },
    ];

    it("WITHOUT A PRESS NOTHING IS SENT, whatever app is named: the rows are read and the vault is not asked", async () => {
        const h = made({ rows: ROWS });
        expect(await keyRowsAsked("bob", undefined, false, h.doors)).toEqual(ROWS);
        expect(await keyRowsAsked("bob", "chat", false, h.doors)).toEqual(ROWS);
        expect(await keyRowsAsked("bob", "chat", "yes" as unknown as boolean, h.doors)).toEqual(ROWS);
        expect(h.pushed).toEqual([]);
        expect(h.asked).toEqual(["rows bob", "rows bob", "rows bob"]);
    });

    it("WITH THE PRESS: ONE transaction of one action, key-roots::removeAppKey(that app), sent by the account and signed over its bytes; then the rows as they are", async () => {
        const h = made({ rows: ROWS });
        // (The removed app stays listed, with no row: `kind` 0.)
        expect(await keyRowsAsked("bob", "chat", true, h.doors)).toEqual([{ app: "notes-x", kind: 1 }, { app: "chat", kind: 0 }]);
        expect(h.pushed.length).toBe(1);
        const { transaction, proofs } = signedOf(h.pushed[0]);
        const actions = actionsOf(transaction);
        expect(actions.map((a) => [a.sender, a.service, a.method, hex(a.data)])).toEqual([[accountNumber("bob"), accountNumber("key-roots"), methodNumber("removeAppKey"), hex(packRemove("chat")!)]]);
        expect(claimsOf(transaction).map((c) => [c.service, hex(c.data)])).toEqual([[accountNumber("verify-sig"), DER]]);
        expect(proofs.map(hex)).toEqual([SIGNATURE]);
        // (THE HOLD IS WRITTEN BEFORE ANYTHING IS SENT: a frame closed while the transaction is out leaves the row held.)
        expect(h.asked).toEqual(["rows bob", "hold bob chat", `sign ${DER} ${hex(sha256(transaction))}`, "rows bob"]);
        // A vault that does not sign, and a chain that refuses: nothing stays held.
        for (const o of [{ signs: { ok: false, code: "locked", message: "locked" } as AppKeySaid }, { push: new Error("chain: refused") }]) {
            const not = made({ rows: ROWS, ...o });
            await expect(keyRowsAsked("bob", "chat", true, not.doors)).rejects.toThrow();
            expect([...not.held]).toEqual([]);
            expect(not.asked.filter((a) => a.startsWith("hold") || a.startsWith("release"))).toEqual(["hold bob chat", "release bob chat"]);
        }
        // THE REMOVE HOLDS: the app is not let publish the row again from this device.
        expect([...h.held]).toEqual(["chat"]);
    });

    it("THE PRESS ON A REMOVED APP ('Publish again') lifts the hold and SENDS NOTHING; without a press nothing changes; a held app that has a row again is listed as the row", async () => {
        const h = made({ rows: ROWS });
        await keyRowsAsked("bob", "chat", true, h.doors);
        expect(await keyRowsAsked("bob", "chat", false, h.doors)).toEqual([{ app: "notes-x", kind: 1 }, { app: "chat", kind: 0 }]);
        expect([...h.held]).toEqual(["chat"]);
        expect(await keyRowsAsked("bob", "chat", true, h.doors)).toEqual([{ app: "notes-x", kind: 1 }]);
        expect([...h.held]).toEqual([]);
        expect(h.pushed.length).toBe(1);
        expect(h.asked.slice(-3)).toEqual(["rows bob", "release bob chat", "rows bob"]);
        // (Another device published it again while this one holds: what the chain has is what is listed.)
        const again = made({ rows: ROWS });
        again.held.add("chat");
        expect(await keyRowsAsked("bob", undefined, false, again.doors)).toEqual(ROWS);
    });

    it("A ROW THAT HOLDS ANOTHER PASSKEY'S KEY is listed as such; its Remove sends removeAppKey and DOES NOT HOLD: the mark goes and the app may publish this device's key", async () => {
        const h = made({ rows: ROWS, others: ["chat"] });
        expect(await keyRowsAsked("bob", undefined, false, h.doors)).toEqual([{ app: "chat", kind: 2, other: true }, { app: "notes-x", kind: 1 }]);
        expect(h.pushed).toEqual([]);
        expect(await keyRowsAsked("bob", "chat", true, h.doors)).toEqual([{ app: "notes-x", kind: 1 }]);
        expect(h.pushed.length).toBe(1);
        expect(actionsOf(signedOf(h.pushed[0]).transaction).map((a) => [a.method, hex(a.data)])).toEqual([[methodNumber("removeAppKey"), hex(packRemove("chat")!)]]);
        expect(h.asked.filter((a) => a.startsWith("hold") || a.startsWith("release"))).toEqual(["release bob chat"]);
        expect([...h.held]).toEqual([]);
        expect([...h.others]).toEqual([]);
        // A STALE MARK (the wrong key was removed elsewhere and this device's published since): what the chain and
        // the vault say NOW decides. The row is this device's own, so ITS REMOVE HOLDS, as any own key's does.
        for (const mine of [true, "untold"] as const) {
            const stale = made({ rows: ROWS, others: ["chat"], mine });
            expect(await keyRowsAsked("bob", "chat", true, stale.doors)).toEqual([{ app: "notes-x", kind: 1 }, { app: "chat", kind: 0 }]);
            expect(stale.pushed.length).toBe(1);
            expect([...stale.held]).toEqual(["chat"]);
        }
        // (A mark of a row that is gone lists nothing.)
        const gone = made({ rows: [{ app: "notes-x", kind: 1 }], others: ["chat"] });
        expect(await keyRowsAsked("bob", undefined, false, gone.doors)).toEqual([{ app: "notes-x", kind: 1 }]);
    });

    it("THE ACCOUNT'S OWN ROW is listed only where it holds another passkey's key; its Remove is ONE removeAccount, with no hold", async () => {
        // This device's key (no mark), or no row: not listed, and a press on it sends nothing.
        for (const o of [{ accountRow: true }, { accountRow: false, others: [""] }, {}]) {
            const h = made({ rows: ROWS, ...o });
            expect(await keyRowsAsked("bob", "", true, h.doors)).toEqual(ROWS);
            expect(h.pushed).toEqual([]);
        }
        const h = made({ rows: ROWS, accountRow: true, others: [""] });
        expect(await keyRowsAsked("bob", undefined, false, h.doors)).toEqual([{ app: "", kind: 3, other: true }, ...ROWS]);
        // Without a press nothing is sent.
        expect(await keyRowsAsked("bob", "", false, h.doors)).toEqual([{ app: "", kind: 3, other: true }, ...ROWS]);
        expect(h.pushed).toEqual([]);
        expect(await keyRowsAsked("bob", "", true, h.doors)).toEqual(ROWS);
        expect(h.pushed.length).toBe(1);
        const { transaction, proofs } = signedOf(h.pushed[0]);
        expect(actionsOf(transaction).map((a) => [a.sender, a.service, a.method, hex(a.data)])).toEqual([[accountNumber("bob"), accountNumber("key-roots"), methodNumber("removeAccount"), "00"]]);
        expect(hex(packRemoveAccount())).toBe("00");
        expect(proofs.map(hex)).toEqual([SIGNATURE]);
        expect(h.hasAccountRow()).toBe(false);
        expect(h.asked.filter((a) => a.startsWith("hold") || a.startsWith("release"))).toEqual(["release bob "]);
        expect([...h.held]).toEqual([]);
        // A STALE MARK on the account's row: the row holds this device's key. NOTHING IS REMOVED, and the mark goes.
        const stale = made({ rows: ROWS, accountRow: true, others: [""], mine: true });
        expect(await keyRowsAsked("bob", "", true, stale.doors)).toEqual(ROWS);
        expect(stale.pushed).toEqual([]);
        expect(stale.hasAccountRow()).toBe(true);
        expect([...stale.others]).toEqual([]);
        // Where it cannot be told whose key the row holds: nothing is removed, and the person is told.
        const untold = made({ rows: ROWS, accountRow: true, others: [""], mine: "untold" });
        await expect(keyRowsAsked("bob", "", true, untold.doors)).rejects.toThrow(/could not be told/);
        expect(untold.pushed).toEqual([]);
        expect(untold.hasAccountRow()).toBe(true);
        // A vault that does not sign: nothing is sent and the mark stays.
        const locked = made({ rows: ROWS, accountRow: true, others: [""], signs: { ok: false, code: "locked", message: "locked" } as AppKeySaid });
        await expect(keyRowsAsked("bob", "", true, locked.doors)).rejects.toThrow(/^vault-locked: /);
        expect(locked.pushed).toEqual([]);
        expect([...locked.others]).toEqual([""]);
    });

    it("a press on a row that is not there (another device removed it) sends nothing; what is not an app is refused", async () => {
        const h = made({ rows: ROWS });
        expect(await keyRowsAsked("bob", "tokens", true, h.doors)).toEqual(ROWS);
        expect(h.pushed).toEqual([]);
        await expect(keyRowsAsked("bob", "Not An App", true, h.doors)).rejects.toThrow(/^host: not an app$/);
        await expect(keyRowsAsked("", undefined, false, h.doors)).rejects.toThrow(/^host: not an account$/);
        expect(h.pushed).toEqual([]);
    });

    it("a vault that does not sign, a chain that refuses, rows that cannot be read: it throws and nothing is forgotten", async () => {
        const locked = made({ rows: ROWS, signs: { ok: false, code: "locked", message: "x" } as AppKeySaid });
        await expect(keyRowsAsked("bob", "chat", true, locked.doors)).rejects.toThrow(/^vault-locked: /);
        expect(locked.pushed).toEqual([]);
        expect([...locked.held]).toEqual([]);
        const refused = made({ rows: ROWS, push: new Error("chain: no fuel") });
        await expect(keyRowsAsked("bob", "chat", true, refused.doors)).rejects.toThrow("no fuel");
        await expect(keyRowsAsked("bob", undefined, false, made({ rows: new Error("host: the node") }).doors)).rejects.toThrow("the node");
    });

    it("the door is the dock's own channel and no other, as for the roots; and no page or plugin can have removeAppKey signed", () => {
        const dock = { app: "home" };
        expect(rootsWhose("home", dock, "bob", { as: "bob", press: true })).toEqual({ ok: true, account: "bob", press: true });
        expect(rootsWhose("chat", { app: "chat" }, "bob", { as: "bob", press: true }).ok).toBe(false);
        expect(rootsWhose("home", { app: "chat", shell: "home" }, "bob", { as: "bob", press: true }).ok).toBe(false);
        expect(rootsWhose("home", dock, "bob", { as: "alice", press: true }).ok).toBe(false);
        expect(denied("key-roots")).toBe(true);
        // The frame answers `key-rows` with that same test and calls the reader nowhere else.
        const frame = readFileSync(new URL("./frame.ts", import.meta.url), "utf8");
        expect(frame.match(/legacy\.keyRows\(/g)?.length).toBe(1);
        expect(frame).toMatch(/request\.action === "key-rows"[\s\S]{0,400}rootsWhose\(app, page\.channel/);
    });
});
