// The door for another protocol's text on its way to the vault's key store (vault-door.ts `askInText`): what is
// sent, what comes back, what is refused before anything is sent, and WHAT EACH CALLER OF A DOOR IS ANSWERED THEN
// (a page's `seal` / `unseal`, a plugin's key calls): the same as for the vault's own `invalid-input`.
import { runInNewContext } from "node:vm";
import { describe, expect, it } from "vitest";

import { type PluginKeyRequest, appKeyAnswer } from "./host/app-keys";
import { type KeyAskRequest, keyAskAnswer } from "./host/key-ask";
import { sealAnswer } from "./host/seal";
import { type SealedRunAsked, sealedRunAnswer } from "./host/sealed-run";
import type { VaultAnswer } from "./vault-client";
import { type TextRequest, askInText } from "./vault-door";

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const bytes = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));
/** `size` bytes that are all different from their neighbours, from `first`. */
const run = (size: number, first = 1) => Uint8Array.from({ length: size }, (_, at) => (first + at) & 0xff);

/** A stand-in for the vault's frame: it answers `answer`, and what it was sent is written down. */
const frame = (answer: VaultAnswer = { ok: true, value: {} }) => {
    const sent: Record<string, unknown>[] = [];
    return { sent, send: async (message: Record<string, unknown>) => (sent.push(message), answer) };
};
/** What a door answers `request` where the vault's frame answers `answer`, and what the frame was sent. */
const through = async (request: TextRequest, answer?: VaultAnswer) => {
    const vault = frame(answer);
    return { said: await askInText(vault.send, request), sent: vault.sent };
};
/** What a reader throws, as text; "" where it throws nothing. */
const thrown = (read: () => unknown): string => {
    try {
        read();
    } catch (e) {
        return (e as Error).message;
    }
    return "";
};

const POINT = "02" + "11".repeat(32);
const EPH = "03" + "22".repeat(32);
const FIRST = "04" + "33".repeat(64);
const NONCE = "ab".repeat(16);
const ASK = NONCE + "cd".repeat(33);
const WHO = { account: "alice", app: "chat" };

describe("a `ks/` request in another protocol's text, at the door (`askInText`)", () => {
    it("IS TURNED ONCE: the hex of each byte member into its bytes and a child's decimal into a number; names, labels and kinds cross as they are; the request handed in is not changed", async () => {
        const request = { op: "ks/app-decap", ...WHO, expected: POINT, key: { kind: "child", label: "enc", child: "18446744073709551615" }, items: [{ eph: EPH, context: "c0ffee" }, { eph: EPH, context: "00" }] };
        const before = structuredClone(request);
        const { sent } = await through(request);
        // THE FAULTS: a member left as text; the number of a child left in decimal.
        expect(sent).toEqual([{ op: "ks/app-decap", ...WHO, expected: bytes(POINT), key: { kind: "child", label: "enc", child: 18446744073709551615n }, items: [{ eph: bytes(EPH), context: bytes("c0ffee") }, { eph: bytes(EPH), context: bytes("00") }] }]);
        expect(request).toEqual(before);
    });

    it("THE ANSWER'S BYTES COME BACK AS THE HEX OF EXACTLY THOSE BYTES, member by member; what is no bytes comes as it is", async () => {
        const known = run(40);
        expect((await through({ op: "ks/seal", ...WHO, name: "notes", data: "00ff10" }, { ok: true, value: { sealed: known } })).said).toEqual({ ok: true, value: { sealed: hex(known) } });
        expect((await through({ op: "ks/open", ...WHO, name: "notes", sealed: hex(known) }, { ok: true, value: { data: run(3, 250) } })).said).toEqual({ ok: true, value: { data: "fafbfc" } });
        expect((await through({ op: "ks/app-sign", ...WHO, items: [{ digest: "44".repeat(32), context: "01" }] }, { ok: true, value: { signatures: [run(64), run(64, 100)] } })).said).toEqual({ ok: true, value: { signatures: [hex(run(64)), hex(run(64, 100))] } });
        expect((await through({ op: "ks/roots", account: "alice" }, { ok: true, value: { enc: run(65), sig: run(65, 7) } })).said).toEqual({ ok: true, value: { enc: hex(run(65)), sig: hex(run(65, 7)) } });
        expect((await through({ op: "ks/key-answer-open", ...WHO, from: "bob", firstContact: FIRST, answer: NONCE + "ee".repeat(50) }, { ok: true, value: { opened: true, kind: 1, key: run(33) } })).said).toEqual({ ok: true, value: { opened: true, kind: 1, key: hex(run(33)) } });
    });

    it("bytes cut out of a larger buffer come back as their own hex and nothing of their neighbours; bytes of another window are read by what they are", async () => {
        const larger = Uint8Array.of(0xee, 0xee, ...run(33), 0xee);
        expect((await through({ op: "ks/app-pub", ...WHO, label: "enc" }, { ok: true, value: { key: larger.subarray(2, 35) } })).said).toEqual({ ok: true, value: { key: hex(run(33)) } });
        // (An array made in another realm, as an answer is that the page above this frame heard: `instanceof` says no of it.)
        const elsewhere = runInNewContext("Uint8Array.from({ length: 33 }, (_, at) => at + 1)") as Uint8Array;
        expect(elsewhere instanceof Uint8Array).toBe(false);
        expect((await through({ op: "ks/app-pub", ...WHO, label: "enc" }, { ok: true, value: { key: elsewhere } })).said).toEqual({ ok: true, value: { key: hex(run(33)) } });
    });

    it("TEXT WHERE BYTES BELONG IN AN ANSWER IS NOT CONVERTED, and neither are bytes of another size: the member is left out, and each reader says in its own words that the answer was not understood", async () => {
        // (Hex, as a vault's page that speaks text answers.)
        for (const sealed of [hex(run(40)), "00ff"]) {
            const { said } = await through({ op: "ks/seal", ...WHO, name: "notes", data: "00" }, { ok: true, value: { sealed } });
            // THE FAULT: the door hands the answer on as it came.
            expect([said, sealAnswer("ks/seal", said)]).toEqual([{ ok: true, value: {} }, { ok: false, code: "unavailable", message: "the vault's answer was not understood" }]);
        }
        const pub: PluginKeyRequest = { op: "ks/app-pub", app: "chat", label: "enc" };
        for (const key of [POINT, run(32), run(34)]) {
            const { said } = await through({ ...pub, account: "alice" }, { ok: true, value: { key } });
            expect([said, thrown(() => appKeyAnswer(pub, said))]).toEqual([{ ok: true, value: {} }, "host: the vault's answer was not understood"]);
        }
        const ask: KeyAskRequest = { op: "ks/key-ask", to: "bob", firstContact: FIRST, app: "chat", nonce: NONCE };
        expect(thrown(() => keyAskAnswer(ask, { ok: true, value: { ask: bytes(ASK) } }))).toBe("host: the vault's answer was not understood");
        const { said } = await through({ ...ask, account: "alice" }, { ok: true, value: { ask: ASK } });
        expect([said, thrown(() => keyAskAnswer(ask, said))]).toEqual([{ ok: true, value: {} }, "host: the vault's answer was not understood"]);
        // (The same ask as bytes is read: the reader is asked what it reads.)
        expect(keyAskAnswer(ask, (await through({ ...ask, account: "alice" }, { ok: true, value: { ask: bytes(ASK) } })).said)).toEqual({ ask: ASK, first_contact: FIRST });
    });

    it("A REFUSAL OF THE VAULT'S IS HANDED ON AS IT CAME, with what goes with it", async () => {
        const refusal = { ok: false, code: "locked", message: "the vault is locked", detail: { account: "alice", partition: true } };
        expect((await through({ op: "ks/open", ...WHO, name: "notes", sealed: "00" }, refusal)).said).toBe(refusal);
    });

    it("AN APP'S OWN KEYS (`ks/own`) ARE TURNED BY THE REQUEST THEY CARRY: what is signed and a tweak cross as bytes, and the signatures come back as hex; text in the answer is left out", async () => {
        const key = { seed: "main", suite: "bip39-bip32-k1-v1", path: [1] };
        const own = (digest: unknown, tweak: unknown) => ({ op: "ks/own", ...WHO, request: { op: "sign", items: [{ kind: "schnorr", key: { ...key, tweak }, message: digest }] } });
        const { said, sent } = await through(own("44".repeat(32), "0a".repeat(32)), { ok: true, value: { signatures: [run(64)] } });
        // THE FAULT: `ks/own` crosses as it came, its digest and its tweak as text.
        expect(sent).toEqual([own(bytes("44".repeat(32)), bytes("0a".repeat(32)))]);
        expect(said).toEqual({ ok: true, value: { signatures: [hex(run(64))] } });
        expect((await through(own("44".repeat(32), "0a".repeat(32)), { ok: true, value: { signatures: [hex(run(64))] } })).said).toEqual({ ok: true, value: {} });
        const extended = { op: "ks/own", ...WHO, request: { op: "extended-public", key } };
        expect((await through(extended, { ok: true, value: { key: run(78) } })).said).toEqual({ ok: true, value: { key: hex(run(78)) } });
        // (A digest one byte short is refused here, by its place in the request: nothing is sent.)
        expect(await through(own("44".repeat(31), "0a".repeat(32)))).toEqual({ said: { ok: false, code: "invalid-input", message: "request.items[0].message: a message is hex text, two small letters a byte, of 32 bytes" }, sent: [] });
    });

    it("WHAT THE TABLE DOES NOT NAME CROSSES AS IT IS: a request with no bytes, a module's bytes", async () => {
        expect((await through({ op: "ks/held", app: "chat" })).sent).toEqual([{ op: "ks/held", app: "chat" }]);
        const module = run(12);
        const { sent } = await through({ op: "ks/sealed-run", ...WHO, hash: "77".repeat(32), module, method: "sum", records: ["00ff"], args: "" });
        expect(sent).toEqual([{ op: "ks/sealed-run", ...WHO, hash: bytes("77".repeat(32)), module, method: "sum", records: [bytes("00ff")], args: new Uint8Array(0) }]);
    });
});

describe("text that is not the protocol's is refused AT THE DOOR", () => {
    const seal = (data: unknown) => ({ op: "ks/seal", ...WHO, name: "notes", data });
    const decap = (over: Record<string, unknown>) => ({ op: "ks/app-decap", ...WHO, items: [{ eph: EPH, context: "01" }], ...over });
    /** Each: a request no code behind a door makes, the member the words name, and a piece of the value the words must not hold. */
    const REFUSED: [string, TextRequest, RegExp, string][] = [
        ["capital letters", seal("00FF"), /^data: the data is hex text, two small letters a byte$/, "FF"],
        ["half a byte", { op: "ks/open", ...WHO, name: "notes", sealed: "abc" }, /^sealed: the sealed data is hex text, two small letters a byte$/, "abc"],
        ["a list of numbers", seal([1, 2, 3]), /^data: /, "1,2,3"],
        ["bytes, at a door for text", seal(run(3)), /^data: /, "1,2,3"],
        ["a key one byte short", decap({ expected: POINT.slice(2) }), /^expected: the expected key is hex text, two small letters a byte, of 33 bytes$/, "1111"],
        ["a child of 0", decap({ key: { kind: "child", label: "enc", child: "0" } }), /^key\.child: a child is a decimal number from 1 to 2\^64 - 1$/, "0\""],
        ["a child above 2^64 - 1", decap({ key: { kind: "child", label: "enc", child: "18446744073709551616" } }), /^key\.child: /, "18446744073709551616"],
        ["a child as a plain number", decap({ key: { kind: "child", label: "enc", child: 5 } }), /^key\.child: /, "5\""],
        ["the second item's one-time key in capitals", decap({ items: [{ eph: EPH, context: "01" }, { eph: "03" + "AB".repeat(32), context: "01" }] }), /^items\[1\]\.eph: a one-time key is hex text, two small letters a byte, of 33 bytes$/, "ABAB"],
        ["a digest of 31 bytes", { op: "ks/app-sign", ...WHO, items: [{ digest: "44".repeat(31), context: "01" }] }, /^items\[0\]\.digest: a digest is hex text, two small letters a byte, of 32 bytes$/, "4444"],
        ["an ask's random bytes", { op: "ks/key-ask", ...WHO, to: "bob", firstContact: FIRST, nonce: NONCE.slice(2) }, /^nonce: an ask's random bytes is hex text, two small letters a byte, of 16 bytes$/, "abab"],
        ["a module's hash", { op: "ks/sealed-run", ...WHO, hash: "77", method: "sum", records: [], args: "" }, /^hash: the module's hash is hex text, two small letters a byte, of 32 bytes$/, "77"],
        ["a record", { op: "ks/sealed-run", ...WHO, hash: "77".repeat(32), method: "sum", records: ["00", "xyz"], args: "" }, /^records\[1\]: a record is hex text, two small letters a byte$/, "xyz"],
    ];

    it.each(REFUSED)("%s: NOTHING IS SENT, and the caller is answered `invalid-input` with words that name the member and never repeat what came", async (_name, request, words, piece) => {
        const { said, sent } = await through(request);
        // THE FAULTS: the request is sent on for the vault to refuse; the door throws instead of answering; the value is in the words.
        expect(sent).toEqual([]);
        expect(said).toEqual({ ok: false, code: "invalid-input", message: expect.stringMatching(words) });
        expect(said.message).not.toContain(piece);
    });

    it("ONE MEMBER REFUSED REFUSES THE REQUEST: the members beside it that are right are not sent either", async () => {
        const { said, sent } = await through(decap({ expected: POINT, items: [{ eph: EPH, context: "01" }, { eph: EPH, context: "0G" }] }));
        expect([said.code, sent]).toEqual(["invalid-input", []]);
    });

    describe("WHAT THE DOOR'S CALLER SAYS THEN IS WHAT IT SAYS OF THE VAULT'S OWN `invalid-input`: no answer of a page's or a plugin's protocol is another", () => {
        /** As the vault's frame refuses a request it cannot read. */
        const vaults: VaultAnswer = { ok: false, code: "invalid-input", message: "a digest is text: it is sent as 32 bytes" };

        it("a page's `seal` and `unseal` (host/seal.ts): `refused`, in the page's own words; the door's words are not passed on", async () => {
            const sealed = (await through(seal("00FF"))).said;
            const opened = (await through({ op: "ks/open", ...WHO, name: "notes", sealed: "0" })).said;
            expect([sealed.code, opened.code]).toEqual(["invalid-input", "invalid-input"]);
            expect(sealAnswer("ks/seal", sealed)).toEqual({ ok: false, code: "refused", message: "the vault did not seal that" });
            expect(sealAnswer("ks/open", opened)).toEqual({ ok: false, code: "refused", message: "that was not sealed for this app, account and name, or was changed" });
            expect([sealAnswer("ks/seal", sealed), sealAnswer("ks/open", opened)]).toEqual([sealAnswer("ks/seal", vaults), sealAnswer("ks/open", vaults)]);
        });

        it("a plugin's `app_decap`, `app_sign`, `app_pub`, `app_xpub` (host/app-keys.ts): the failure `host: the vault refused the request as malformed`", async () => {
            const request: PluginKeyRequest = { op: "ks/app-sign", app: "chat", items: [{ digest: "44".repeat(31), context: "01" }] };
            const said = (await through({ ...request, account: "alice" })).said;
            expect(said.code).toBe("invalid-input");
            expect(thrown(() => appKeyAnswer(request, said))).toBe("host: the vault refused the request as malformed");
            expect(thrown(() => appKeyAnswer(request, said))).toBe(thrown(() => appKeyAnswer(request, vaults)));
        });

        it("a plugin's `key_ask`, `key_answer`, `key_answer_open` (host/key-ask.ts): the same failure", async () => {
            const request: KeyAskRequest = { op: "ks/key-answer", app: "chat", kind: 1, ask: ASK.slice(2) };
            const said = (await through({ ...request, account: "alice" })).said;
            expect(said.code).toBe("invalid-input");
            expect(thrown(() => keyAskAnswer(request, said))).toBe("host: the vault refused the request as malformed");
            expect(thrown(() => keyAskAnswer(request, said))).toBe(thrown(() => keyAskAnswer(request, vaults)));
        });

        it("a plugin's `sealed_run` (host/sealed-run.ts): the same failure, and no module is handed over for it", async () => {
            const asked: SealedRunAsked = { module: "sum", method: "sum", records: ["xyz"], args: "" };
            const said = (await through({ op: "ks/sealed-run", ...WHO, hash: "77".repeat(32), method: asked.method, records: asked.records, args: asked.args })).said;
            // (No `detail`: the door names no module or library as wanted, so the plugin's host hands none over and asks no second time.)
            expect([said.code, "detail" in said]).toEqual(["invalid-input", false]);
            expect(thrown(() => sealedRunAnswer(asked, said))).toBe("host: the vault refused the request as malformed");
            expect(thrown(() => sealedRunAnswer(asked, said))).toBe(thrown(() => sealedRunAnswer(asked, vaults)));
        });
    });
});
