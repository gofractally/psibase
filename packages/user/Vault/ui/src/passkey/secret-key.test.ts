// @vitest-environment node
// A SECRET KEY TYPED IN PLACE OF A PASSKEY (secret-key.ts; passkey.ts `unlockWith`; the vault's passkey page, "Other
// options"). What is typed IS the root of the network it is typed on, and everything made from it is what a passkey
// with that root here makes. A passkey's own way is not changed by any of it.
import { readFileSync, readdirSync } from "node:fs";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber, activeSecret, bytesToHex, ownerSecret, publicKeyHex, widened } from "./account-keys";
import { toB64Url } from "./labels";
import { type PrfResult, type Unlocked, readPasskey, unlockWith } from "./passkey";
import { WORDS, type Ways, asTyped, exportedSecretKey, inPlaceOfPasskey, keyScreenWords, passkeyOrKey, secretKeyForm, secretKeyOf, standInId } from "./secret-key";

const CHAIN = new Uint8Array(32).fill(7);
const HEX = "5a".repeat(64);
const bytes = () => new Uint8Array(64).fill(0x5a);

/** The network this page is on, as `/common/chainid` says it. (Asked once for the module: session.ts.) */
beforeEach(() => {
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
});

/** What the vault answers for an account from what was unlocked: its two public keys at 0/0. */
const keysOf = (kept: Pick<Unlocked, "chainId" | "root">, account: string) => {
    const n = accountNumber(account);
    const owner = ownerSecret(kept.chainId, kept.root, n, 0n);
    return { owner: publicKeyHex(owner), active: publicKeyHex(activeSecret(kept.chainId, kept.root, n, 0n, 0n)) };
};

// What a PASSKEY'S secret W of 64 bytes of 0x5a gives on the chain whose id is 32 bytes of 7:
// worked out apart from this code (Python's hashlib and plain big-integer curve arithmetic, by the rules at the head
// of account-keys.ts and signer-rules.ts).
const GOLDEN = {
    // (sha512 of 03000000 01, the chain's id, the secret.)
    root: "c1d239b5488621e87190c7904071947aa2ea9d59f50b43ed9b5633f9db386bd8e8e7fad850efb8bc1c542565124f671f10f4177a0407d35175be996275bb1b7e",
    guest: "3036301006072a8648ce3d020106052b8104000a032200030fed597a78aab4e7b23b4e992d798d69ded865e5d393330c2c0126e9cebadf94",
    owner: "3036301006072a8648ce3d020106052b8104000a032200027d56472bba4d2192b59c9a6978a74b63a224e967c2638bcf6a65c164717514a7",
    active: "3036301006072a8648ce3d020106052b8104000a032200036f19af69dea7ee0c8ef34aff0d5271387f37951ed191cc1b45271b46b9acce05",
};
/** What stands in for a passkey's id where that key is typed. */
const GOLDEN_STAND_IN = "be8e21c730f60ca5b7ba258cfde5362b58578ae12698821bf9ebe5aff38b133a";

describe("a passkey's own way", () => {
    it("makes the root, the guest key and an account's two keys it always made, and passes on what the passkey said", async () => {
        const prf: PrfResult = { credentialId: Uint8Array.of(1, 2, 3), secret: bytes(), secretIs: "passkey", userId: new TextEncoder().encode("alice1@07"), notes: { accounts: ["alice1@07"] }, notesWritten: false };
        const unlocked = await unlockWith(prf);
        expect(bytesToHex(unlocked.root)).toBe(GOLDEN.root);
        expect(unlocked.guest.publicKey).toBe(GOLDEN.guest);
        expect(keysOf(unlocked, "alice1")).toEqual({ owner: GOLDEN.owner, active: GOLDEN.active });
        expect(bytesToHex(unlocked.chainId)).toBe(bytesToHex(CHAIN));
        expect(unlocked.credentialId).toBe("AQID");
        expect(unlocked.userId).toBe(toB64Url(new TextEncoder().encode("alice1@07")));
        expect(unlocked.notes).toEqual({ accounts: ["alice1@07"] });
        expect(unlocked.notesWritten).toBe(false);
        // (The passkey's secret is gone when the root is made.)
        expect(Array.from(prf.secret)).toEqual(new Array(64).fill(0));
    });

    it("asks the device for one answer: nothing else is added to the request unless the page gives a way to end it", async () => {
        const asked: Record<string, unknown>[] = [];
        const answer = {
            rawId: Uint8Array.of(9, 9).buffer,
            response: { userHandle: new TextEncoder().encode("alice1@07").buffer },
            getClientExtensionResults: () => ({ prf: { results: { first: new Uint8Array(32).fill(0xa1).buffer, second: new Uint8Array(32).fill(0xb2).buffer } } }),
        };
        vi.stubGlobal("navigator", {
            credentials: {
                get: async (options: Record<string, unknown>) => {
                    asked.push(options);
                    return answer;
                },
            },
        });
        const got = await readPasskey();
        expect(Object.keys(asked[0])).toEqual(["publicKey"]);
        const publicKey = asked[0].publicKey as { challenge: Uint8Array; userVerification: string; allowCredentials: unknown[]; extensions: { prf: { eval: { first: Uint8Array } }; largeBlob: unknown } };
        expect(Object.keys(publicKey).sort()).toEqual(["allowCredentials", "challenge", "extensions", "userVerification"]);
        expect(publicKey.userVerification).toBe("required");
        expect(publicKey.allowCredentials).toEqual([]);
        expect(Object.keys(publicKey.extensions.prf.eval)).toEqual(["first"]);
        expect(new TextDecoder().decode(publicKey.extensions.prf.eval.first)).toBe("psibase/prf/application-key/v1");
        expect(publicKey.extensions.largeBlob).toEqual({ read: true });
        // (The passkey's secret: the first answer, made 64 bytes. What else the device reports is not in it.)
        expect(bytesToHex(got.secret)).toBe(bytesToHex(widened(new Uint8Array(32).fill(0xa1))));
        expect(got.secretIs).toBe("passkey");
        expect(Array.from(got.credentialId)).toEqual([9, 9]);

        // The page gives the request a way to be ended (the visitor chose "Other options" while it waited).
        const stop = new AbortController();
        await readPasskey(undefined, false, undefined, stop.signal);
        expect(asked[1].signal).toBe(stop.signal);
        expect(Object.keys(asked[1].publicKey as object).sort()).toEqual(Object.keys(publicKey).sort());
    });
});

describe("the key typed in its place", () => {
    it("IS the root: the 64 bytes typed, with nothing hashed and no network put to them", async () => {
        const byKey = await unlockWith(inPlaceOfPasskey(secretKeyOf(HEX)!));
        expect(bytesToHex(byKey.root)).toBe(HEX);
        expect(bytesToHex(byKey.chainId)).toBe(bytesToHex(CHAIN));
        // (Not what a passkey whose W is those bytes has here: that is this network's hash of them.)
        const byPasskey = await unlockWith({ credentialId: Uint8Array.of(1), secret: bytes(), secretIs: "passkey" });
        expect(bytesToHex(byPasskey.root)).toBe(GOLDEN.root);
        expect(bytesToHex(byKey.root)).not.toBe(bytesToHex(byPasskey.root));
        expect(byKey.guest.publicKey).not.toBe(byPasskey.guest.publicKey);
        expect(keysOf(byKey, "alice1")).not.toEqual(keysOf(byPasskey, "alice1"));
    });

    it("makes the root and the keys of the passkey whose root here was shown as that key", async () => {
        const byPasskey = await unlockWith({ credentialId: Uint8Array.of(1), secret: bytes(), secretIs: "passkey" });
        const shown = exportedSecretKey(byPasskey.root);
        expect(shown).toBe(GOLDEN.root);
        const byKey = await unlockWith(inPlaceOfPasskey(secretKeyOf(`0x${shown.toUpperCase()}`)!));
        expect(bytesToHex(byKey.root)).toBe(GOLDEN.root);
        expect(byKey.guest.publicKey).toBe(GOLDEN.guest);
        expect(bytesToHex(byKey.guest.secret)).toBe(bytesToHex(byPasskey.guest.secret));
        expect(keysOf(byKey, "alice1")).toEqual({ owner: GOLDEN.owner, active: GOLDEN.active });
        expect(keysOf(byKey, "bob2")).toEqual(keysOf(byPasskey, "bob2"));
        expect(bytesToHex(byKey.chainId)).toBe(bytesToHex(CHAIN));
    });

    it("is wiped when the root is made of it, and wipe() takes the root and the guest key", async () => {
        const typed = secretKeyOf(HEX)!;
        const unlocked = await unlockWith(inPlaceOfPasskey(typed));
        expect(Array.from(typed)).toEqual(new Array(64).fill(0));
        // (The root is a copy of what was typed: it is there after the typed bytes are gone.)
        expect(bytesToHex(unlocked.root)).toBe(HEX);
        unlocked.wipe();
        expect(Array.from(unlocked.root)).toEqual(new Array(64).fill(0));
        expect(Array.from(unlocked.guest.secret)).toEqual(new Array(32).fill(0));
    });

    it("has a stand-in for the passkey's id: a labelled one-way hash, the same wherever the key is typed, and nothing of the key", async () => {
        const id = standInId(bytes());
        expect(bytesToHex(id)).toBe(GOLDEN_STAND_IN);
        expect(bytesToHex(id)).not.toBe(HEX);
        expect(bytesToHex(id)).not.toBe(GOLDEN.root);
        expect(bytesToHex(standInId(new Uint8Array(64).fill(0x5b)))).not.toBe(GOLDEN_STAND_IN);
        expect(() => standInId(new Uint8Array(63))).toThrow();
        expect(() => standInId(new Uint8Array(32))).toThrow();
        const unlocked = await unlockWith(inPlaceOfPasskey(bytes()));
        expect(unlocked.credentialId).toBe(toB64Url(id));
    });

    it("says of itself only what it is given: the label of the account being made, or nothing; never notes", async () => {
        const label = new TextEncoder().encode("alice1@0707070707070707");
        const made = await unlockWith(inPlaceOfPasskey(bytes(), label));
        expect(made.userId).toBe(toB64Url(label));
        const used = await unlockWith(inPlaceOfPasskey(bytes()));
        expect(used.userId).toBeUndefined();
        for (const unlocked of [made, used]) {
            expect(unlocked.notes).toBeUndefined();
            expect(unlocked.notesWritten).toBeUndefined();
        }
    });
});

describe("what is typed", () => {
    it("is taken as a key is written: spaces, line ends, 0x and capitals are put right as typed", () => {
        expect(asTyped("0x" + HEX.toUpperCase())).toBe(HEX);
        expect(asTyped("  0X5A5a 5a5A\n5a5a\t5a")).toBe("5a5a5a5a5a5a5a");
        expect(asTyped("5a:5a-5a,zz 5g")).toBe("5a5a5a5");
        // (Only a leading 0x is a prefix: a 0 inside the key stays.)
        expect(asTyped("a0b")).toBe("a0b");
        expect(asTyped("0")).toBe("0");
        expect(asTyped("0x")).toBe("");
        expect(asTyped("")).toBe("");
    });

    it("is a key at exactly 128 hex characters, and nothing at 127 or 129, or at the 64 a key once was", () => {
        const spaced = "0x " + HEX.toUpperCase().match(/.{4}/g)!.join(" ") + "\n";
        expect(Array.from(secretKeyOf(spaced)!)).toEqual(Array.from(bytes()));
        expect(bytesToHex(secretKeyOf("00".repeat(63) + "fF")!)).toBe("00".repeat(63) + "ff");
        expect(secretKeyOf("5a".repeat(32))).toBeUndefined();
        expect(secretKeyOf(HEX.slice(1))).toBeUndefined();
        expect(secretKeyOf(HEX + "5")).toBeUndefined();
        expect(secretKeyOf("")).toBeUndefined();
        expect(secretKeyOf("zz".repeat(64))).toBeUndefined();
    });
});

// ------------------------------------------------------------------ the form

type Fake = {
    tag: string;
    attributes: Record<string, string>;
    listeners: Record<string, ((event: { preventDefault(): void }) => void)[]>;
    children: Fake[];
    value: string;
    disabled: boolean;
    textContent: string;
    type?: string;
    id?: string;
    className?: string;
    htmlFor?: string;
    noValidate?: boolean;
    setAttribute(name: string, value: string): void;
    removeAttribute(name: string): void;
    addEventListener(kind: string, run: (event: { preventDefault(): void }) => void): void;
    append(...children: Fake[]): void;
    fire(kind: string): void;
};

const fakePage = () => {
    const made: Fake[] = [];
    const createElement = (tag: string): Fake => {
        const el: Fake = {
            tag,
            attributes: {},
            listeners: {},
            children: [],
            value: "",
            disabled: false,
            textContent: "",
            setAttribute: (name, value) => void (el.attributes[name] = value),
            removeAttribute: (name) => void delete el.attributes[name],
            addEventListener: (kind, run) => void (el.listeners[kind] ??= []).push(run),
            append: (...children) => void el.children.push(...children),
            fire: (kind) => (el.listeners[kind] ?? []).forEach((run) => run({ preventDefault: () => undefined })),
        };
        made.push(el);
        return el;
    };
    return { made, page: { createElement } as unknown as { createElement(tag: string): HTMLElement } };
};

const drawn = (onKey: (secret: Uint8Array) => void = () => undefined, onBack: () => void = () => undefined) => {
    const { made, page } = fakePage();
    const form = secretKeyForm({ own: true }, page, onKey, onBack) as unknown as Fake;
    const field = made.find((el) => el.tag === "input")!;
    const [go, back] = made.filter((el) => el.tag === "button");
    const type = (text: string) => {
        field.value = text;
        field.fire("input");
    };
    return { made, form, field, go, back, type };
};

describe("the form the key is typed in", () => {
    it("IS NOT MADE IN A FRAME: nothing is created and nothing is given back", () => {
        const { made, page } = fakePage();
        expect(secretKeyForm({ own: false }, page, () => undefined, () => undefined)).toBeUndefined();
        expect(made).toEqual([]);
    });

    it("is one field, one primary button and the way back, on the vault's own page", () => {
        const { made, form, field, go, back } = drawn();
        expect(made.filter((el) => el.tag === "input").length).toBe(1);
        expect(form.children).toEqual([made.find((el) => el.tag === "label"), field, go, back]);
        expect(made.filter((el) => el.className === "primary")).toEqual([go]);
        expect([go.type, go.textContent, back.type, back.textContent]).toEqual(["submit", WORDS.go, "button", WORDS.back]);
    });

    it("says of the way back what the page that draws it says it is, where that is not the way to a passkey", () => {
        const { made, page } = fakePage();
        secretKeyForm({ own: true }, page, () => undefined, () => undefined, "Back");
        expect(made.filter((el) => el.tag === "button")[1].textContent).toBe("Back");
    });

    it('WHERE THE KEY IS WHAT THE VISIT ASKS FOR FIRST, its screen and its way back say nothing of "instead"', () => {
        expect(keyScreenWords(true)).toEqual({ title: "Use your secret key", back: "Use a passkey" });
    });

    it("where the person chose the key from a screen that waited for a passkey, they read as before", () => {
        expect(keyScreenWords(false)).toEqual({ title: "Use a secret key instead", back: "Use a passkey instead" });
    });

    it("has a field a browser and a password manager leave alone: text, no name, an example, nothing completed", () => {
        const { field } = drawn();
        expect(field.attributes.type).toBe("text");
        expect("name" in field.attributes).toBe(false);
        expect(field.attributes.autocomplete).toBe("off");
        expect(field.attributes.placeholder).toBe(WORDS.example);
        expect(field.attributes["data-form-type"]).toBe("other");
        expect(field.attributes.spellcheck).toBe("false");
        // (Nothing a manager reads as a sign-in's field: common-lib quiet-field.ts.)
        for (const word of [field.attributes.id, field.attributes.placeholder]) expect(word).not.toMatch(/user|name|account|login|sign-?in|e-?mail|password|passkey/i);
    });

    it("puts what is typed right as it is typed, and enables the button at exactly a key", () => {
        const { field, go, type } = drawn();
        expect(go.disabled).toBe(true);
        type("0x" + HEX.toUpperCase().slice(0, 62));
        expect(field.value).toBe(HEX.slice(0, 62));
        expect(go.disabled).toBe(true);
        type(HEX.slice(0, 63));
        expect(go.disabled).toBe(true);
        // (64 characters, which are 32 bytes, and 127: the button stays as it is, and nothing is said.)
        type(HEX.slice(0, 64));
        expect(field.value).toBe(HEX.slice(0, 64));
        expect(go.disabled).toBe(true);
        type(HEX.slice(0, 127));
        expect(go.disabled).toBe(true);
        type(" " + HEX.toUpperCase().match(/.{8}/g)!.join(" "));
        expect(field.value).toBe(HEX);
        expect(go.disabled).toBe(false);
        type(HEX + "5");
        expect(go.disabled).toBe(true);
    });

    it("gives the 64 bytes once, empties the field as it reads them, and gives nothing for less than a key", () => {
        const given: Uint8Array[] = [];
        const { form, field, go, type } = drawn((secret) => given.push(secret));
        type(HEX.slice(2));
        form.fire("submit");
        expect(given).toEqual([]);
        type("0x" + HEX);
        form.fire("submit");
        expect(given.map((secret) => bytesToHex(secret))).toEqual([HEX]);
        expect(field.value).toBe("");
        expect(go.disabled).toBe(true);
        // (A second press, or the same text again, gives nothing more.)
        type(HEX);
        expect(go.disabled).toBe(true);
        form.fire("submit");
        expect(given.length).toBe(1);
    });

    it("goes back to the passkey with nothing given, and the field emptied", () => {
        const given: Uint8Array[] = [];
        let back = 0;
        const d = drawn((secret) => given.push(secret), () => back++);
        d.type(HEX);
        d.back.fire("click");
        expect([back, given.length, d.field.value]).toEqual([1, 0, ""]);
    });
});

// ------------------------------------------------- a passkey, or the key

/** A page as `passkeyOrKey` sees it: what it was asked to do, in order, and the means to answer. */
const fakeWays = (given: Partial<Pick<Ways, "keyFirst" | "askFirst" | "userId">> = {}) => {
    const did: string[] = [];
    const requests: { signal: AbortSignal; ask: boolean; answer(prf: PrfResult): void; refuse(e: unknown): void }[] = [];
    const keys: ((secret: Uint8Array | undefined) => void)[] = [];
    let press: (() => void) | undefined;
    const ways: Ways = {
        passkey: (signal, ask) =>
            new Promise<PrfResult>((answer, refuse) => {
                did.push(ask ? "passkey from a button" : "passkey at once");
                requests.push({ signal, ask, answer, refuse });
            }),
        offer: (onPress) => {
            did.push("link");
            press = onPress;
        },
        withdraw: () => did.push("link gone"),
        key: () =>
            new Promise<Uint8Array | undefined>((answer) => {
                did.push("key asked");
                keys.push(answer);
            }),
        keyFirst: false,
        askFirst: false,
        ...given,
    };
    return { ways, did, requests, keys, press: () => press!() };
};
const settled = () => new Promise((r) => setTimeout(r, 0));

describe("a passkey, or the key typed in its place (the page's choice between them)", () => {
    it("asks a visitor who presses nothing for their passkey at once, and hands on what it gave untouched", async () => {
        const page = fakeWays();
        const got = passkeyOrKey(page.ways);
        expect(page.did).toEqual(["passkey at once", "link"]);
        const prf: PrfResult = { credentialId: Uint8Array.of(1), secret: bytes(), secretIs: "passkey" };
        page.requests[0].answer(prf);
        const { by, prf: given } = await got;
        expect(by).toBe("passkey");
        expect(given).toBe(prf);
        expect(Array.from(given.secret)).toEqual(Array.from(bytes()));
        expect(page.requests[0].signal.aborted).toBe(false);
        expect(page.did).toEqual(["passkey at once", "link", "link gone"]);
    });

    it("hands on a passkey's refusal as it is, and keeps the page's own rule of asking from a button", async () => {
        const page = fakeWays({ askFirst: true });
        const got = passkeyOrKey(page.ways);
        expect(page.did).toEqual(["passkey from a button", "link"]);
        const refusal = new Error("refused");
        page.requests[0].refuse(refusal);
        await expect(got).rejects.toBe(refusal);
        expect(page.did).not.toContain("key asked");
    });

    it("ends the passkey's request at a press of the link, asks for the key, and uses nothing the passkey gives after", async () => {
        const label = new TextEncoder().encode("alice1@07");
        const page = fakeWays({ userId: label });
        const got = passkeyOrKey(page.ways);
        page.press();
        expect(page.requests[0].signal.aborted).toBe(true);
        expect(page.did).toEqual(["passkey at once", "link", "key asked"]);
        // (The request answers all the same: what it gave is wiped and is not what comes of this.)
        const late: PrfResult = { credentialId: Uint8Array.of(1), secret: new Uint8Array(64).fill(0x11), secretIs: "passkey" };
        page.requests[0].answer(late);
        await settled();
        expect(Array.from(late.secret)).toEqual(new Array(64).fill(0));
        expect(page.did).not.toContain("link gone");
        const typed = bytes();
        page.keys[0](typed);
        const { by, prf } = await got;
        expect(by).toBe("key");
        expect(prf.secret).toBe(typed);
        expect(prf.secretIs).toBe("root");
        expect(bytesToHex(prf.credentialId)).toBe(GOLDEN_STAND_IN);
        expect(prf.userId).toBe(label);
    });

    it("takes a refusal of the request it ended as nobody's: the key is still asked for", async () => {
        const page = fakeWays();
        let failed: unknown;
        const got = passkeyOrKey(page.ways);
        got.catch((e) => (failed = e));
        page.press();
        page.requests[0].refuse(new Error("ended"));
        await settled();
        expect(failed).toBeUndefined();
        page.keys[0](bytes());
        expect((await got).by).toBe("key");
    });

    it("goes back to the passkey from the key's screen: asked from a button, with a request of its own", async () => {
        const page = fakeWays();
        const got = passkeyOrKey(page.ways);
        page.press();
        page.keys[0](undefined);
        await settled();
        expect(page.did).toEqual(["passkey at once", "link", "key asked", "passkey from a button", "link"]);
        expect(page.requests[1].signal.aborted).toBe(false);
        const prf: PrfResult = { credentialId: Uint8Array.of(2), secret: bytes(), secretIs: "passkey" };
        page.requests[1].answer(prf);
        expect(await got).toEqual({ by: "passkey", prf });
    });

    it("asks for the key at once, and for no passkey, where whoever sent the visitor says they chose it", async () => {
        const page = fakeWays({ keyFirst: true });
        const got = passkeyOrKey(page.ways);
        expect(page.did).toEqual(["key asked"]);
        page.keys[0](bytes());
        expect((await got).by).toBe("key");
        expect(page.requests).toEqual([]);
    });
});

describe("where the field can be", () => {
    it("is in no page's file: it is made by script on the passkey page, which no frame of the vault loads", () => {
        const ui = new URL("../../", import.meta.url);
        const pages = readdirSync(ui).filter((file) => file.endsWith(".html"));
        expect(pages).toContain("passkey.html");
        for (const file of pages) expect(readFileSync(new URL(file, ui), "utf8")).not.toMatch(/sk-field|<input[^>]*secret/i);
        // (The link is small secondary text, never a second primary button.)
        expect(readFileSync(new URL("passkey.html", ui), "utf8")).toMatch(/<p class="other" id="other" hidden><button class="link" id="other-way" type="button">Other options<\/button><\/p>/);
        expect(WORDS.link).toBe("Other options");
    });
});
