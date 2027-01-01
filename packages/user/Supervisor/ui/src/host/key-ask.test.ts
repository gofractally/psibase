// @vitest-environment node
// THE ASK ON THE HOST'S SIDE (key-ask.ts; host.ts `key_ask`, `key_answer`, `key_answer_open`): who may ask, what the
// host reads and makes itself, Remove's hold, when an answer is made, and how often the vault is asked. The vault's
// own side is packages/user/Vault/ui/src/ask.test.ts and app-keys-ops.test.ts.
import { describe, expect, it } from "vitest";

import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import { BytesMap } from "./tables";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps } from "./host";
import { ASKS_AN_HOUR, ASKS_AN_HOUR_OF_ONE, ASK_EVERY_MS, AskBounds, type KeyAskRequest, firstContactOf, keyAskAnswer, keyAskRequest } from "./key-ask";
import { markBytes, markKey, MARKS_TABLE, removedMark } from "./publications";
import { HOST_OWN_APP } from "./storage-keys";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));
const FIRST = "03" + "55".repeat(64);
const OTHER_FIRST = "02" + "66".repeat(64);
const NONCE = "5a".repeat(16);
const ASK = NONCE + "02" + "11".repeat(32);
const PLAIN = "02" + "44".repeat(32);
const EXTENDED = "03" + "77".repeat(64);
/** An answer as long as a plain key's (66 bytes) or an extended key's (98), naming `nonce`. */
const answerOf = (kind: 1 | 2, nonce = NONCE, fill = "ee") => nonce + fill.repeat(kind === 1 ? 50 : 82);
/** Another ask: other random bytes. */
const other = (n: number) => n.toString(16).padStart(2, "0").repeat(16) + "02" + "11".repeat(32);
/** The bytes a hex text stands for (what the vault's frame is asked with, and what it answers), and the hex of bytes. */
const b = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (byte) => parseInt(byte, 16));
const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

const made = (options: { user?: string; door?: boolean } = {}) => {
    const world = { now: 1_000_000, first: FIRST as string | undefined, queryFails: false, tablesFail: false, vault: undefined as string | undefined, opened: true };
    const asked: KeyAskRequest[] = [];
    const queries: string[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    const rows = new BytesMap<Uint8Array>();
    const host = new ClientHost({
        user: options.user ?? "alice",
        chain: "c0ffee",
        tables: {
            get: async (app: string, table: string, key: Uint8Array) => {
                if (world.tablesFail) throw new Error("no tables");
                return app === HOST_OWN_APP && table === MARKS_TABLE ? rows.get(key) ?? null : null;
            },
            apply: async () => true,
        },
        ...(options.door === false
            ? {}
            : {
                  appKeys: async (request: AppKeyRequest): Promise<AppKeySaid> => {
                      // (As the vault's frame answers: its bytes as bytes.)
                      if (request.op !== "ks/key-ask" && request.op !== "ks/key-answer" && request.op !== "ks/key-answer-open") return { ok: true, value: { key: b(request.op === "ks/app-pub" ? PLAIN : EXTENDED), firstContact: b(FIRST) } };
                      asked.push(request);
                      if (world.vault) return { ok: false, code: world.vault };
                      if (request.op === "ks/key-ask") return { ok: true, value: { ask: b(hex(request.nonce) + "02" + "11".repeat(32)), master: "ff".repeat(32) } };
                      if (request.op === "ks/key-answer") return { ok: true, value: { answer: b(answerOf(request.kind, hex(request.ask.subarray(0, 16)))) } };
                      return { ok: true, value: world.opened ? { opened: true, kind: request.answer.length === 66 ? 1 : 2, key: b(request.answer.length === 66 ? PLAIN : EXTENDED) } : { opened: false } };
                  },
              }),
        query: async (service: string, _type: string, body: Uint8Array) => {
            const query = new TextDecoder().decode(body);
            queries.push(`${service}: ${query}`);
            if (world.queryFails || service !== "key-roots") throw new Error("refused: the node refused the query (400)");
            const account = /account\(account: "([^"]+)"\)/.exec(query)?.[1];
            return new TextEncoder().encode(JSON.stringify({ data: { account: world.first ? { account, state: "first-contact", firstContact: world.first } : { account, state: "no-keys", firstContact: "" } } }));
        },
        now: () => world.now,
        headStamp: async () => 1,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as { open: Map<number, { channel: Channel; id: number }>; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    let last = 100;
    let roots = 0;
    /**
     * `from`'s plugin asks. `page`: the app whose page began the chain of calls (none: a subscription's update, a
     * timer: root 0).
     */
    const ask = async (method: string, args: object, page?: string, from = "key-roots", notification = false) => {
        const id = ++last;
        let root = 0;
        if (page) inner.open.set((root = ++roots), { channel: channelOf({ app: page, send: () => undefined }), id: 1 });
        inner.hostCall({ id, from, app: from, origin: page ?? from, root, notification, method, json: JSON.stringify(args) } as unknown as HostCall);
        await turns();
        const answer = answers.find((a) => a.id === id);
        return answer && { method: answer.method, value: JSON.parse(answer.json) };
    };
    const hold = (app: string) => rows.set(markKey(app), removedMark(world.now));
    /** This device's mark that `app`'s key of `kind` is published (as publications.ts keeps it). */
    const published = (app: string, kind: number) => rows.set(markKey(app), markBytes({ what: "same", kind, at: world.now }));
    /** `app`'s plugin declares the kind of key it publishes (`app_publish`). */
    const declare = (app: string, kind: number) => ask("app_publish", { kind }, undefined, app);
    return { world, asked, queries, ask, hold, declare, published };
};

describe("`key_ask`: the user's vault makes an ask for another account", () => {
    it("THE HOST READS THE OTHER ACCOUNT'S KEY FROM THE CHAIN AND MAKES THE 16 BYTES ITSELF: an argument that is either is not read", async () => {
        const h = made();
        const said = await h.ask("key_ask", { to: "bob", app: "chat", first_contact: OTHER_FIRST, firstContact: OTHER_FIRST, nonce: "00".repeat(16), account: "carol" });
        expect(said?.method).toBe("ok");
        expect(h.queries).toEqual(['key-roots: query { account(account: "bob") { account state firstContact } }']);
        expect(h.asked).toHaveLength(1);
        const request = h.asked[0] as Extract<KeyAskRequest, { op: "ks/key-ask" }>;
        expect(Object.keys(request).sort()).toEqual(["app", "firstContact", "nonce", "op", "to"]);
        expect(request).toMatchObject({ op: "ks/key-ask", to: "bob", app: "chat" });
        // THE FAULT: the chain's key or the host's random bytes leave this host as text (their hex).
        expect(request.firstContact).toEqual(b(FIRST));
        expect([request.firstContact instanceof Uint8Array, request.nonce instanceof Uint8Array, request.nonce.length]).toEqual([true, true, 16]);
        expect(hex(request.nonce)).not.toBe("00".repeat(16));
        // The plugin is told the ask and the key it was made for, as hex, and nothing else of the vault's answer.
        expect(said?.value).toEqual({ ask: hex(request.nonce) + "02" + "11".repeat(32), first_contact: FIRST });
        // A second ask has other random bytes.
        await h.ask("key_ask", { to: "bob", app: "chat" });
        expect(hex((h.asked[1] as typeof request).nonce)).not.toBe(hex(request.nonce));
    });

    it("an account that has published no key, or a directory that does not answer: no ask, and the vault is not asked", async () => {
        const h = made();
        h.world.first = undefined;
        expect((await h.ask("key_ask", { to: "bob", app: "chat" }))?.value).toMatch(/^host: key_ask: bob has published no key$/);
        h.world.first = FIRST;
        h.world.queryFails = true;
        expect((await h.ask("key_ask", { to: "bob", app: "chat" }))?.method).toBe("error");
        expect(h.asked).toEqual([]);
    });

    it("ONLY THE KEY DIRECTORY'S PLUGIN ASKS, for names that are names, as a signed-in user, about somebody else", async () => {
        const h = made();
        for (const method of ["key_ask", "key_answer", "key_answer_open"])
            expect((await h.ask(method, { to: "bob", from: "bob", app: "chat", ask: ASK, answer: answerOf(1) }, "chat", "chat"))?.value, method).toMatch(/only the key directory's plugin asks this$/);
        for (const args of [{ to: "Bob", app: "chat" }, { to: "bob", app: "a b" }, { to: "bob" }, { app: "chat" }, { to: 7, app: "chat" }])
            expect((await h.ask("key_ask", args))?.value, JSON.stringify(args)).toMatch(/^host: key_ask: the (other account|app) is not named$/);
        expect((await h.ask("key_ask", { to: "alice", app: "chat" }))?.value).toMatch(/nobody asks themselves$/);
        expect((await made({ user: "" }).ask("key_ask", { to: "bob", app: "chat" }))?.value).toMatch(/^not-signed-in: /);
        expect((await made({ door: false }).ask("key_ask", { to: "bob", app: "chat" }))?.method).toBe("error");
        // A notification has nobody to answer: nothing is asked.
        expect(await h.ask("key_ask", { to: "bob", app: "chat" }, undefined, "key-roots", true)).toBeUndefined();
        expect(h.asked).toEqual([]);
        expect(h.queries).toEqual([]);
    });
});

describe("`key_answer`: the user's vault answers an ask", () => {
    it("with the kind the app declared on this device; the plugin does not choose it", async () => {
        const h = made();
        await h.declare("chat", 1);
        expect(await h.ask("key_answer", { from: "bob", app: "chat", ask: ASK, kind: 2 }, "chat")).toEqual({ method: "ok", value: answerOf(1) });
        expect(h.asked).toEqual([{ op: "ks/key-answer", app: "chat", kind: 1, ask: b(ASK) }]);
        await h.declare("rooms", 2);
        expect(await h.ask("key_answer", { from: "bob", app: "rooms", ask: ASK }, "rooms")).toEqual({ method: "ok", value: answerOf(2) });
        expect(h.asked[1]).toEqual({ op: "ks/key-answer", app: "rooms", kind: 2, ask: b(ASK) });
        // (The chain is not read for an answer: nothing of the asker is checked.)
        expect(h.queries.filter((q) => q.includes("account(account"))).toEqual([]);
    });

    it("A KIND IS NEVER GUESSED: an app that has not declared one since this host started is not answered, unless this device knows the kind it published", async () => {
        // A NEW HOST (a browser restart), and the person replies before the app's plugin has said its kind. The app
        // publishes the EXTENDED kind: answered as plain, the peer would open another key than the one it uses and be
        // told the key changed. No answer rides instead, and the peer is told nothing.
        const h = made();
        expect((await h.ask("key_answer", { from: "bob", app: "rooms", ask: ASK }, "rooms"))?.value).toMatch(/^host: key_answer: this device does not know which kind of key rooms publishes/);
        expect(h.asked).toEqual([]);
        // Once the app has said it: answered, with that kind.
        await h.declare("rooms", 2);
        expect(await h.ask("key_answer", { from: "bob", app: "rooms", ask: ASK }, "rooms")).toEqual({ method: "ok", value: answerOf(2) });
        expect(h.asked).toEqual([{ op: "ks/key-answer", app: "rooms", kind: 2, ask: b(ASK) }]);
        // ANOTHER NEW HOST, where this device's mark says the app's extended key is published: that kind, before any
        // declaration. And a plain one's.
        const again = made();
        again.published("rooms", 2);
        again.published("chat", 1);
        expect(await again.ask("key_answer", { from: "bob", app: "rooms", ask: ASK }, "rooms")).toEqual({ method: "ok", value: answerOf(2) });
        expect(await again.ask("key_answer", { from: "bob", app: "chat", ask: ASK }, "chat")).toEqual({ method: "ok", value: answerOf(1) });
        // What the app declares in this life comes before the mark.
        await again.declare("mail", 1);
        expect(again.asked.map((r) => (r as { kind?: number }).kind)).toEqual([2, 1]);
    });

    it("REMOVE HOLDS: no answer for an app whose key the person removed and holds, and none where the device cannot tell; the vault is not asked", async () => {
        const h = made();
        await h.declare("chat", 1);
        await h.declare("notes", 1);
        h.hold("chat");
        expect((await h.ask("key_answer", { from: "bob", app: "chat", ask: ASK }, "chat"))?.value).toMatch(/^key-held: key_answer: you removed your key in chat/);
        // Another app of the same person is answered.
        expect((await h.ask("key_answer", { from: "bob", app: "notes", ask: ASK }, "notes"))?.method).toBe("ok");
        expect(h.asked.map((r) => r.app)).toEqual(["notes"]);
        h.world.tablesFail = true;
        expect((await h.ask("key_answer", { from: "carol", app: "notes", ask: ASK.replace("5a", "5b") }, "notes"))?.value).toMatch(/does not know which kind of key notes publishes .* or whether you removed it/);
        expect(h.asked).toHaveLength(1);
    });

    it("an answer made before is NOT said again from memory once the person holds the app's key", async () => {
        const h = made();
        await h.declare("chat", 1);
        expect((await h.ask("key_answer", { from: "bob", app: "chat", ask: ASK }, "chat"))?.method).toBe("ok");
        h.hold("chat");
        expect((await h.ask("key_answer", { from: "bob", app: "chat", ask: ASK }, "chat"))?.value).toMatch(/^key-held: /);
    });

    it("ONLY WHEN THE PERSON IS DOING SOMETHING IN A PAGE OF THAT APP: never in a chain no page began (a message arriving), nor one another app's page began", async () => {
        const h = made();
        await h.declare("chat", 1);
        expect((await h.ask("key_answer", { from: "bob", app: "chat", ask: ASK }))?.value).toMatch(/an answer is made when the person does something in a page of chat, not when a message arrives$/);
        expect((await h.ask("key_answer", { from: "bob", app: "chat", ask: ASK }, "shop"))?.value).toMatch(/in a page of chat/);
        expect(h.asked).toEqual([]);
    });

    it("THE VAULT IS ASKED AT MOST ONCE A (SENDER, APP) A MINUTE; the same ask again is answered from memory", async () => {
        const h = made();
        await h.declare("chat", 1);
        await h.declare("notes", 1);
        expect((await h.ask("key_answer", { from: "bob", app: "chat", ask: ASK }, "chat"))?.method).toBe("ok");
        // The same ask, any number of times: the same bytes, and no vault message.
        for (let i = 0; i < 5; i++) expect(await h.ask("key_answer", { from: "bob", app: "chat", ask: ASK }, "chat")).toEqual({ method: "ok", value: answerOf(1) });
        expect(h.asked).toHaveLength(1);
        // Another ask of the same sender in the same app within the minute: refused, and the vault is not asked.
        expect((await h.ask("key_answer", { from: "bob", app: "chat", ask: other(1) }, "chat"))?.value).toMatch(/asked too often: later$/);
        expect(h.asked).toHaveLength(1);
        // Another sender, or another app: asked.
        expect((await h.ask("key_answer", { from: "carol", app: "chat", ask: other(1) }, "chat"))?.method).toBe("ok");
        expect((await h.ask("key_answer", { from: "bob", app: "notes", ask: other(1) }, "notes"))?.method).toBe("ok");
        // After the minute: asked.
        h.world.now += ASK_EVERY_MS;
        expect((await h.ask("key_answer", { from: "bob", app: "chat", ask: other(2) }, "chat"))?.method).toBe("ok");
        expect(h.asked).toHaveLength(4);
    });

    it("AN HOUR: 6 a (sender, app), so that one sender does not spend the app's hour; 60 AN APP, so that one app does not spend another's", async () => {
        // ONE SENDER, a new ask every minute: six are answered, the seventh within the hour is not; another sender is.
        const one = made();
        await one.declare("chat", 1);
        for (let i = 0; i < ASKS_AN_HOUR_OF_ONE; i++) {
            expect((await one.ask("key_answer", { from: "bob", app: "chat", ask: other(i) }, "chat"))?.method, String(i)).toBe("ok");
            one.world.now += ASK_EVERY_MS;
        }
        expect((await one.ask("key_answer", { from: "bob", app: "chat", ask: other(50) }, "chat"))?.value).toMatch(/asked too often/);
        expect((await one.ask("key_answer", { from: "carol", app: "chat", ask: other(50) }, "chat"))?.method).toBe("ok");
        expect(one.asked).toHaveLength(ASKS_AN_HOUR_OF_ONE + 1);
        // An hour after his first, he is answered again.
        one.world.now += 3_600_000;
        expect((await one.ask("key_answer", { from: "bob", app: "chat", ask: other(51) }, "chat"))?.method).toBe("ok");
        // ONE APP, naming a new sender each time: sixty in the hour, the sixty-first is refused; ANOTHER APP IS STILL
        // ANSWERED, and so is the opening of an answer in the first (each kind of question has its own count).
        const many = made();
        await many.declare("chat", 1);
        await many.declare("mail", 1);
        for (let i = 0; i < ASKS_AN_HOUR; i++) expect((await many.ask("key_answer", { from: `s${i}`, app: "chat", ask: other(i) }, "chat"))?.method, String(i)).toBe("ok");
        expect((await many.ask("key_answer", { from: "late", app: "chat", ask: other(99) }, "chat"))?.value).toMatch(/asked too often/);
        expect(many.asked).toHaveLength(ASKS_AN_HOUR);
        expect((await many.ask("key_answer", { from: "late", app: "mail", ask: other(99) }, "mail"))?.method).toBe("ok");
        expect((await many.ask("key_answer_open", { from: "late", app: "chat", ask: ASK, answer: answerOf(1) }))?.method).toBe("ok");
        many.world.now += 3_600_000;
        expect((await many.ask("key_answer", { from: "late", app: "chat", ask: other(99) }, "chat"))?.method).toBe("ok");
        // THE OPENINGS, the same two counts: junk "answers" from one sender spend six of an hour and no more.
        const opens = made();
        opens.world.opened = false;
        for (let i = 0; i < ASKS_AN_HOUR_OF_ONE; i++) {
            expect((await opens.ask("key_answer_open", { from: "bob", app: "chat", ask: ASK, answer: answerOf(1, NONCE, i.toString(16).padStart(2, "0")) }))?.method, String(i)).toBe("ok");
            opens.world.now += ASK_EVERY_MS;
        }
        expect((await opens.ask("key_answer_open", { from: "bob", app: "chat", ask: ASK, answer: answerOf(1, NONCE, "77") }))?.value).toMatch(/asked too often/);
        opens.world.opened = true;
        expect((await opens.ask("key_answer_open", { from: "carol", app: "chat", ask: ASK, answer: answerOf(1) }))?.value).toMatchObject({ opened: true });
    });

    it("what is not an ask never reaches the vault; a locked vault is said as that", async () => {
        const h = made();
        await h.declare("chat", 1);
        for (const ask of [undefined, "", ASK.slice(2), ASK + "00", "zz".repeat(49), 7])
            expect((await h.ask("key_answer", { from: "bob", app: "chat", ask }, "chat"))?.value, String(ask)).toMatch(/^host: key_answer: an ask is 49 bytes$/);
        expect(h.asked).toEqual([]);
        h.world.vault = "locked";
        expect((await h.ask("key_answer", { from: "bob", app: "chat", ask: ASK }, "chat"))?.value).toMatch(/^vault-locked: /);
    });
});

describe("`key_answer_open`: the user's vault opens another account's answer", () => {
    it("under that account's key AS THE HOST READS IT, and only an answer that names the ask this device made", async () => {
        const h = made();
        const said = await h.ask("key_answer_open", { from: "bob", app: "chat", ask: ASK, answer: answerOf(1), first_contact: OTHER_FIRST });
        expect(said).toEqual({ method: "ok", value: { opened: true, kind: 1, key: PLAIN, first_contact: FIRST } });
        expect(h.asked).toEqual([{ op: "ks/key-answer-open", from: "bob", firstContact: b(FIRST), app: "chat", answer: b(answerOf(1)) }]);
        // An extended key's answer (another sender: the minute's bound is per sender).
        expect((await h.ask("key_answer_open", { from: "carol", app: "chat", ask: ASK, answer: answerOf(2) }))?.value).toEqual({ opened: true, kind: 2, key: EXTENDED, first_contact: FIRST });
        // AN ANSWER TO ANOTHER ASK (other first 16 bytes): not taken to the vault.
        expect((await h.ask("key_answer_open", { from: "dave", app: "chat", ask: ASK, answer: answerOf(1, "5b".repeat(16)) }))?.value).toMatch(/not an answer to that ask$/);
        for (const answer of [undefined, "", answerOf(1) + "00", answerOf(1).slice(2)])
            expect((await h.ask("key_answer_open", { from: "dave", app: "chat", ask: ASK, answer }))?.value).toMatch(/an answer is 66 or 98 bytes$/);
        expect((await h.ask("key_answer_open", { from: "dave", app: "chat", ask: "", answer: answerOf(1) }))?.value).toMatch(/an ask is 49 bytes$/);
        expect(h.asked).toHaveLength(2);
    });

    it("an answer that does not open is said as that, with no key; the same bytes again cost no vault message; another within the minute is refused", async () => {
        const h = made();
        h.world.opened = false;
        const unopened = { method: "ok", value: { opened: false, kind: 0, key: "", first_contact: "" } };
        expect(await h.ask("key_answer_open", { from: "bob", app: "chat", ask: ASK, answer: answerOf(1) })).toEqual(unopened);
        expect(await h.ask("key_answer_open", { from: "bob", app: "chat", ask: ASK, answer: answerOf(1) })).toEqual(unopened);
        expect(h.asked).toHaveLength(1);
        expect((await h.ask("key_answer_open", { from: "bob", app: "chat", ask: ASK, answer: answerOf(1, NONCE, "dd") }))?.value).toMatch(/asked too often/);
        expect(h.asked).toHaveLength(1);
        // (An answer remembered for one published key is not said for another: the key is in what is remembered.)
        h.world.first = OTHER_FIRST;
        h.world.now += ASK_EVERY_MS;
        await h.ask("key_answer_open", { from: "bob", app: "chat", ask: ASK, answer: answerOf(1) });
        expect(h.asked).toHaveLength(2);
        expect((h.asked[1] as { firstContact?: Uint8Array }).firstContact).toEqual(b(OTHER_FIRST));
    });
});

describe("the pure parts", () => {
    it("the vault's answer is passed on, AS HEX OF ITS BYTES, only where it is exactly what the operation makes; text in its place (the hex of the very bytes) is not understood", () => {
        const ask: KeyAskRequest = { op: "ks/key-ask", to: "bob", firstContact: b(FIRST), app: "chat", nonce: b(NONCE) };
        expect(keyAskAnswer(ask, { ok: true, value: { ask: b(ASK) } })).toEqual({ ask: ASK, first_contact: FIRST });
        // (An ask with other random bytes than the host's, or of another size, is not one; neither is TEXT.)
        for (const value of [{}, { ask: b(ASK.replace("5a", "5b")) }, { ask: b(ASK + "00") }, { ask: 7 }, { ask: ASK }, { ask: b(ASK).buffer }]) expect(() => keyAskAnswer(ask, { ok: true, value })).toThrow(/not understood/);
        const answer: KeyAskRequest = { op: "ks/key-answer", app: "chat", kind: 1, ask: b(ASK) };
        expect(keyAskAnswer(answer, { ok: true, value: { answer: b(answerOf(1)) } })).toBe(answerOf(1));
        // (Of the kind asked for, naming the ask.)
        for (const value of [{ answer: b(answerOf(2)) }, { answer: b(answerOf(1, "5b".repeat(16))) }, {}, { answer: answerOf(1) }]) expect(() => keyAskAnswer(answer, { ok: true, value })).toThrow(/not understood/);
        const open: KeyAskRequest = { op: "ks/key-answer-open", from: "bob", firstContact: b(FIRST), app: "chat", answer: b(answerOf(1)) };
        expect(keyAskAnswer(open, { ok: true, value: { opened: true, kind: 1, key: b(PLAIN), secret: "x" } })).toEqual({ opened: true, kind: 1, key: PLAIN, first_contact: FIRST });
        // (The kind is the answer's length's, and the key that kind's size.)
        for (const value of [{ opened: true, kind: 2, key: b(EXTENDED) }, { opened: true, kind: 1, key: b(EXTENDED) }, { opened: true, kind: 1 }, { opened: "yes" }, {}, { opened: true, kind: 1, key: PLAIN }]) expect(() => keyAskAnswer(open, { ok: true, value })).toThrow(/not understood/);
        for (const code of ["locked", "not-here"]) expect(() => keyAskAnswer(ask, { ok: false, code })).toThrow(/^vault-locked: /);
        expect(() => keyAskAnswer(ask, { ok: false, code: "invalid-input" })).toThrow(/^host: the vault refused the request as malformed$/);
    });

    it("a request is made only from what the host itself gives, as bytes: a key it read, a kind it knows, bytes it made", () => {
        expect(keyAskRequest("key_ask", { to: "bob", app: "chat" }, {})).toBe("a published first-contact key is 65 bytes");
        expect(keyAskRequest("key_ask", { to: "bob", app: "chat" }, { firstContact: b(FIRST) })).toBe("no random bytes");
        expect(keyAskRequest("key_ask", { to: "bob", app: "chat" }, { firstContact: b(FIRST), nonce: b("5a".repeat(15)) })).toBe("no random bytes");
        // (What the host gives is bytes: text of the very size is not taken.)
        expect(keyAskRequest("key_ask", { to: "bob", app: "chat" }, { firstContact: "f".repeat(65) as never, nonce: b(NONCE) })).toBe("a published first-contact key is 65 bytes");
        expect(keyAskRequest("key_ask", { to: "bob", app: "chat" }, { firstContact: b(FIRST), nonce: "f".repeat(16) as never })).toBe("no random bytes");
        expect(keyAskRequest("key_ask", { to: "bob", app: "chat" }, { firstContact: b(FIRST), nonce: b(NONCE) })).toEqual({ op: "ks/key-ask", to: "bob", firstContact: b(FIRST), app: "chat", nonce: b(NONCE) });
        expect(keyAskRequest("key_answer", { from: "bob", app: "chat", ask: ASK }, {})).toBe("no kind of key");
        expect(keyAskRequest("key_answer_open", { from: "bob", app: "chat", ask: ASK, answer: answerOf(1) }, {})).toBe("a published first-contact key is 65 bytes");
        // (A call's bytes come as hex of either case or as a list of numbers, and are made bytes at once.)
        const bytes = Array.from({ length: 49 }, (_, i) => (i < 16 ? 0x5a : i === 16 ? 2 : 0x11));
        expect(keyAskRequest("key_answer", { from: "bob", app: "chat", ask: bytes }, { kind: 1 })).toEqual({ op: "ks/key-answer", app: "chat", kind: 1, ask: b(ASK) });
        expect(keyAskRequest("key_answer", { from: "bob", app: "chat", ask: ASK.toUpperCase() }, { kind: 2 })).toEqual({ op: "ks/key-answer", app: "chat", kind: 2, ask: b(ASK) });
    });

    it("an account's published key is read only from an answer about that very account, and is made bytes where it is read", async () => {
        const says = (row: unknown) => async () => JSON.stringify({ data: { account: row } });
        const read = await firstContactOf(says({ account: "bob", state: "first-contact", firstContact: FIRST }), "bob");
        expect([read instanceof Uint8Array, read]).toEqual([true, b(FIRST)]);
        for (const row of [{ account: "carol", state: "first-contact", firstContact: FIRST }, { account: "bob", state: "no-keys", firstContact: "" }, { account: "bob", state: "first-contact", firstContact: PLAIN }, null])
            expect(await firstContactOf(says(row), "bob")).toBeUndefined();
        let asked = false;
        expect(await firstContactOf(async () => ((asked = true), "{}"), 'bob") { x } evil: account(account: "carol')).toBeUndefined();
        expect(asked).toBe(false);
    });

    it("an ask of the user's own making is not bounded; what is kept is bounded", () => {
        let now = 0;
        const bounds = new AskBounds(() => now);
        const ask: KeyAskRequest = { op: "ks/key-ask", to: "bob", firstContact: b(FIRST), app: "chat", nonce: b(NONCE) };
        for (let i = 0; i < 200; i++) expect(bounds.allow(ask, "bob")).toBe(true);
        bounds.keep(ask, { ask: ASK, first_contact: FIRST });
        expect(bounds.said(ask)).toBeUndefined();
        for (let i = 0; i < 2000; i++) {
            now += ASK_EVERY_MS;
            const request: KeyAskRequest = { op: "ks/key-answer", app: "chat", kind: 1, ask: b(i.toString(16).padStart(32, "0") + "02" + "11".repeat(32)) };
            bounds.allow(request, `s${i}`);
            bounds.keep(request, "aa");
        }
        const inner = bounds as unknown as { last: Map<string, number>; made: Map<string, unknown> };
        expect(inner.last.size).toBeLessThanOrEqual(512);
        expect(inner.made.size).toBeLessThanOrEqual(512);
    });
});
