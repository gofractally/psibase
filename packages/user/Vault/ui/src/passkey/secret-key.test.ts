// @vitest-environment node
// A SECRET KEY TYPED IN PLACE OF A PASSKEY (secret-key.ts; passkey.ts `unlockWith`; the vault's passkey page, "Other
// options"). What is typed holds the seed of the network it is typed on, and everything made from it is what a
// passkey with that seed here makes. A passkey's own way is not changed by any of it.
//
// What a passkey's answer and a typed key make is taken from the vectors made apart from this code
// (packages/user/Vault/vectors/derivation-v3.json: its first passkey, and that passkey's secret key typed).
import { readFileSync, readdirSync } from "node:fs";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber, activeSecret, bytesToHex, hexToBytes, ownerSecret, publicKeyHex } from "./account-keys";
import { toB64Url } from "./labels";
import { type PrfResult, type Unlocked, readPasskey, unlockWith } from "./passkey";
import {
    type GatedParts,
    WORDS,
    type Ways,
    asTyped,
    exportedSecretKey,
    gatedForm,
    inPlaceOfPasskey,
    keyScreenWords,
    passkeyOrKey,
    readSecretKey,
    secretKeyForm,
    secretKeyOf,
    standInId,
    typedSoFar,
} from "./secret-key";

type Made = { chainId: string; account: string; seed: string; secretKey: string; standInId: string; root: string; guest: Record<string, { publicKey: string }>; owner: Record<string, { publicKey: string }>; active: Record<string, { publicKey: string }> };
const VECTORS = JSON.parse(readFileSync(new URL("../../../vectors/derivation-v3.json", import.meta.url), "utf8")) as {
    passkeys: (Made & { answer: string })[];
    secretKeys: (Made & { typed: string })[];
};
/** A passkey's answer on the page's network, and what it makes there for `alice` at 0/0. */
const PASSKEY = VECTORS.passkeys[0];
/** That passkey's secret key, typed where it was shown, and the same key as a person pastes it. */
const TYPED = VECTORS.secretKeys[0];
const PASTED = VECTORS.secretKeys[2].typed;
const SPKI_K1 = "3036301006072a8648ce3d020106052b8104000a032200";

const CHAIN = hexToBytes(PASSKEY.chainId);
/** The key as it is written: 52 characters. */
const KEY = TYPED.secretKey;
const answer = () => hexToBytes(PASSKEY.answer);
const seed = () => hexToBytes(TYPED.seed);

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
/** What the vectors say `made` makes: the guest key and the account's two keys. */
const GOLDEN = { guest: SPKI_K1 + PASSKEY.guest["verify-k1"].publicKey, owner: SPKI_K1 + PASSKEY.owner["verify-k1"].publicKey, active: SPKI_K1 + PASSKEY.active["verify-k1"].publicKey };

describe("the vectors this is held to", () => {
    it("are a passkey's answer and that passkey's secret key typed on the same network, for one account", () => {
        expect([TYPED.chainId, TYPED.account, TYPED.typed]).toEqual([PASSKEY.chainId, PASSKEY.account, PASSKEY.secretKey]);
        expect(PASSKEY.account).toBe("alice");
        expect(KEY).toHaveLength(52);
        expect(PASTED).not.toBe(KEY);
        expect(PASTED.replace(/\s/g, "")).toBe(KEY);
    });
});

describe("a passkey's own way", () => {
    it("makes the root, the guest key and an account's two keys of its answer, and passes on what the passkey said", async () => {
        const prf: PrfResult = { credentialId: Uint8Array.of(1, 2, 3), secret: answer(), secretIs: "answer", userId: new TextEncoder().encode("alice@11"), notes: { accounts: ["alice@11"] }, notesWritten: false };
        const unlocked = await unlockWith(prf);
        expect(bytesToHex(unlocked.root)).toBe(PASSKEY.root);
        expect(unlocked.guest.publicKey).toBe(GOLDEN.guest);
        expect(keysOf(unlocked, "alice")).toEqual({ owner: GOLDEN.owner, active: GOLDEN.active });
        expect(bytesToHex(unlocked.chainId)).toBe(bytesToHex(CHAIN));
        expect(unlocked.credentialId).toBe("AQID");
        expect(unlocked.userId).toBe(toB64Url(new TextEncoder().encode("alice@11")));
        expect(unlocked.notes).toEqual({ accounts: ["alice@11"] });
        expect(unlocked.notesWritten).toBe(false);
        // (The passkey's answer is gone when the root is made.)
        expect(Array.from(prf.secret)).toEqual(new Array(32).fill(0));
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
        // (The passkey's answer: the first one, its 32 bytes. What else the device reports is not in it.)
        expect(bytesToHex(got.secret)).toBe("a1".repeat(32));
        expect(got.secretIs).toBe("answer");
        expect(Array.from(got.credentialId)).toEqual([9, 9]);

        // The page gives the request a way to be ended (the visitor chose "Other options" while it waited).
        const stop = new AbortController();
        await readPasskey(undefined, false, undefined, stop.signal);
        expect(asked[1].signal).toBe(stop.signal);
        expect(Object.keys(asked[1].publicKey as object).sort()).toEqual(Object.keys(publicKey).sort());
    });
});

describe("the key typed in its place", () => {
    it("HOLDS THE SEED: its 32 bytes are this network's seed as they are, and not an answer the network's seed is made of", async () => {
        const byKey = await unlockWith(inPlaceOfPasskey(secretKeyOf(KEY)!));
        expect(bytesToHex(byKey.root)).toBe(TYPED.root);
        expect(bytesToHex(byKey.chainId)).toBe(bytesToHex(CHAIN));
        // (Not what a passkey whose ANSWER is those bytes has here: that is this network's seed of them, another.)
        const byAnswer = await unlockWith({ credentialId: Uint8Array.of(1), secret: seed(), secretIs: "answer" });
        expect(bytesToHex(byAnswer.root)).not.toBe(bytesToHex(byKey.root));
        expect(byAnswer.guest.publicKey).not.toBe(byKey.guest.publicKey);
        expect(keysOf(byAnswer, "alice")).not.toEqual(keysOf(byKey, "alice"));
    });

    it("makes the root and the keys of the passkey whose seed here is written as that key", async () => {
        const byPasskey = await unlockWith({ credentialId: Uint8Array.of(1), secret: answer(), secretIs: "answer" });
        const byKey = await unlockWith(inPlaceOfPasskey(secretKeyOf(PASTED)!));
        expect(bytesToHex(byKey.root)).toBe(PASSKEY.root);
        expect(bytesToHex(byKey.root)).toBe(bytesToHex(byPasskey.root));
        expect(byKey.guest.publicKey).toBe(GOLDEN.guest);
        expect(bytesToHex(byKey.guest.secret)).toBe(bytesToHex(byPasskey.guest.secret));
        expect(keysOf(byKey, "alice")).toEqual({ owner: GOLDEN.owner, active: GOLDEN.active });
        expect(keysOf(byKey, "bob2")).toEqual(keysOf(byPasskey, "bob2"));
        expect(bytesToHex(byKey.chainId)).toBe(bytesToHex(CHAIN));
    });

    it("is wiped when the root is made of it, and wipe() takes the root and the guest key", async () => {
        const typed = secretKeyOf(KEY)!;
        const unlocked = await unlockWith(inPlaceOfPasskey(typed));
        expect(Array.from(typed)).toEqual(new Array(32).fill(0));
        // (The root is there after the typed bytes are gone.)
        expect(bytesToHex(unlocked.root)).toBe(TYPED.root);
        unlocked.wipe();
        expect(Array.from(unlocked.root)).toEqual(new Array(64).fill(0));
        expect(Array.from(unlocked.guest.secret)).toEqual(new Array(32).fill(0));
    });

    it("has a stand-in for the passkey's id: a labelled one-way hash, the same wherever the key is typed, and nothing of the key", async () => {
        const id = standInId(seed());
        expect(bytesToHex(id)).toBe(TYPED.standInId);
        expect(bytesToHex(id)).not.toBe(TYPED.seed);
        expect(bytesToHex(id)).not.toBe(TYPED.root.slice(0, 64));
        expect(bytesToHex(standInId(new Uint8Array(32).fill(0x5b)))).not.toBe(TYPED.standInId);
        expect(() => standInId(new Uint8Array(31))).toThrow();
        expect(() => standInId(new Uint8Array(64))).toThrow();
        const unlocked = await unlockWith(inPlaceOfPasskey(seed()));
        expect(unlocked.credentialId).toBe(toB64Url(id));
    });

    it("says of itself only what it is given: the label of the account being made, or nothing; never notes", async () => {
        const label = new TextEncoder().encode("alice1@0707070707070707");
        const made = await unlockWith(inPlaceOfPasskey(seed(), label));
        expect(made.userId).toBe(toB64Url(label));
        const used = await unlockWith(inPlaceOfPasskey(seed()));
        expect(used.userId).toBeUndefined();
        for (const unlocked of [made, used]) {
            expect(unlocked.notes).toBeUndefined();
            expect(unlocked.notesWritten).toBeUndefined();
        }
    });
});

describe("what is typed", () => {
    it("is taken as a key is written: spaces, line ends and what is no character of a key are dropped as typed, and no letter's case is changed", () => {
        expect(asTyped(PASTED)).toBe(KEY);
        expect(asTyped("  L3Hk pRPW\r\nyeJL\tMX5q ")).toBe("L3HkpRPWyeJLMX5q");
        expect(asTyped("Kk Ll")).toBe("KkL");
        // (0, O, I and l are no characters of a key; nor is anything that is no letter or digit.)
        expect(asTyped("0OIl")).toBe("");
        expect(asTyped("a0b:c-d,e\"f'")).toBe("abcdef");
        expect(asTyped("")).toBe("");
    });

    it("is a key at exactly a key's characters with a matching check: its 32 bytes, and nothing for less, more or a typo", () => {
        expect(bytesToHex(secretKeyOf(KEY)!)).toBe(TYPED.seed);
        expect(bytesToHex(secretKeyOf(PASTED)!)).toBe(TYPED.seed);
        expect(secretKeyOf(KEY.slice(0, 51))).toBeUndefined();
        expect(secretKeyOf(KEY + "3")).toBeUndefined();
        expect(secretKeyOf(KEY.slice(0, 20) + (KEY[20] === "x" ? "y" : "x") + KEY.slice(21))).toBeUndefined();
        expect(secretKeyOf("")).toBeUndefined();
        // (What a secret key once was, 128 hex characters, is none.)
        expect(secretKeyOf("5a".repeat(64))).toBeUndefined();
        expect(secretKeyOf(TYPED.seed)).toBeUndefined();
    });

    it("written again it is the same 52 characters, whichever way it was typed", () => {
        for (const typed of [KEY, PASTED, VECTORS.secretKeys[3].typed]) expect(exportedSecretKey(secretKeyOf(typed)!)).toBe(KEY);
        expect(VECTORS.secretKeys[3].typed).toHaveLength(51);
    });

    it("says why what is typed is not yet a key: too short until its last character, then its check", () => {
        expect(readSecretKey("")).toEqual({ why: "empty" });
        for (const length of [1, 10, 51]) expect(readSecretKey(KEY.slice(0, length)), String(length)).toEqual({ why: "too-short" });
        expect(readSecretKey(KEY + "3")).toEqual({ why: "too-long" });
        expect(readSecretKey(KEY.slice(0, 51) + (KEY[51] === "x" ? "y" : "x"))).toEqual({ why: "check" });
    });
});

/** One text the vectors say is refused for `reason`, by what the vectors say it is. */
const refused = (what: string) => (VECTORS as unknown as { refused: { typed: string; reason: string; what: string }[] }).refused.find((r) => r.what.startsWith(what))!.typed;

describe("what is said of what is typed so far", () => {
    it("is nothing but that it is a key, for a key: nothing of the key is given", () => {
        for (const typed of [KEY, PASTED, VECTORS.secretKeys[3].typed]) expect(typedSoFar(typed)).toEqual({ key: true });
    });

    it("counts the characters of a key that is not whole yet, of 52, and of 51 where it starts as the older form does", () => {
        expect(typedSoFar(KEY.slice(0, 31))).toEqual({ key: false, why: "too-short", words: "Too short: 31 of 52 characters." });
        // (What is no character of a key is not counted: it is not taken.)
        expect(typedSoFar(` ${KEY.slice(0, 4)} ${KEY.slice(4, 8)}\n`)).toEqual({ key: false, why: "too-short", words: "Too short: 8 of 52 characters." });
        expect(typedSoFar(VECTORS.secretKeys[3].typed.slice(0, 50))).toEqual({ key: false, why: "too-short", words: "Too short: 50 of 51 characters." });
    });

    it("says each other reason in its own words", () => {
        expect(typedSoFar("")).toEqual({ key: false, why: "empty", words: "" });
        expect(typedSoFar(KEY + "3")).toEqual({ key: false, why: "too-long", words: "Too long: 53 of 52 characters." });
        expect(typedSoFar(VECTORS.secretKeys[3].typed + "3")).toEqual({ key: false, why: "too-long", words: "Too long: 52 of 51 characters." });
        expect(typedSoFar(refused("a typo: one character is another"))).toEqual({ key: false, why: "check", words: "There is a typo in this key." });
        // (A text that starts as no key starts, what a secret key once was among them, is no key: said as any other that is none.)
        expect(typedSoFar(refused("a first character that no secret key starts with"))).toEqual({ key: false, why: "start", words: "This is not a secret key." });
        expect(typedSoFar(refused("128 hex characters"))).toEqual({ key: false, why: "start", words: "This is not a secret key." });
        expect(typedSoFar(refused("a test network's key (52"))).toEqual({ key: false, why: "test-network", words: "This key is for a test network. It cannot be used here." });
        expect(typedSoFar(refused("zero as the key number"))).toEqual({ key: false, why: "not-a-key", words: "This is not a secret key." });
    });
});

// ------------------------------------------- a form that takes a key (`gatedForm`)

/** A form's elements, as much of them as `gatedForm` touches; `press`: what a browser does at a press of the button. */
const gated = (held = "") => {
    const did = { prevented: 0, focused: 0 };
    const field = {
        value: held,
        attributes: {} as Record<string, string>,
        oninput: null as null | (() => void),
        onchange: null as null | (() => void),
        focus: () => void did.focused++,
        setAttribute: (name: string, value: string) => void (field.attributes[name] = value),
    };
    const form = { onsubmit: null as null | ((event: { preventDefault(): void }) => void) };
    const go = { attributes: {} as Record<string, string>, disabled: false, setAttribute: (name: string, value: string) => void (go.attributes[name] = value) };
    const why = { textContent: "left from before", className: "small notice", hidden: false };
    const press = () => {
        // (A button a browser holds disabled takes no press.)
        if (!go.disabled) form.onsubmit?.({ preventDefault: () => void did.prevented++ });
    };
    const given: string[] = [];
    const asked: string[] = [];
    gatedForm(
        { form, field, go, why } as unknown as GatedParts,
        (text) => {
            asked.push(text);
            return text ? `why: ${text.length}` : "";
        },
        (text) => void given.push(text),
    );
    /** Whether the button is off for a person, and what is beside it where anything is: its words, and whether they are said as a fault. */
    const shown = () => ({ off: go.attributes["aria-disabled"] === "true", said: why.hidden ? undefined : { words: why.textContent, fault: why.className === "small notice" } });
    return { did, field, form, go, why, press, given, asked, shown };
};

/** A key with one character changed: a key's length, and its check does not match. */
const TYPO = KEY.slice(0, 20) + (KEY[20] === "x" ? "y" : "x") + KEY.slice(21);

describe("a form that takes a key", () => {
    it("starts with the button off and nothing beside it, whatever the screen showed before", () => {
        expect(gated().shown()).toEqual({ off: true, said: undefined });
        // (A field that already holds a key: the button is on from the start.)
        expect(gated(KEY).shown()).toEqual({ off: false, said: undefined });
    });

    it("turns the button on at a key and off at anything else, with the reason beside it, as it is typed: quietly while the key is not whole, as a fault otherwise", () => {
        const s = gated();
        s.field.value = KEY.slice(0, 31);
        s.field.oninput!();
        expect(s.shown()).toEqual({ off: true, said: { words: "why: 31", fault: false } });
        s.field.value = KEY;
        s.field.oninput!();
        expect(s.shown()).toEqual({ off: false, said: undefined });
        s.field.value = TYPO;
        s.field.oninput!();
        expect(s.shown()).toEqual({ off: true, said: { words: "why: 52", fault: true } });
        s.field.value = "";
        s.field.oninput!();
        expect(s.shown()).toEqual({ off: true, said: undefined });
    });

    it("hears of a field a password manager fills as it hears of a typed character, and puts what is filled in right", () => {
        const s = gated();
        s.field.value = PASTED;
        s.field.onchange!();
        expect(s.field.value).toBe(KEY);
        expect(s.shown()).toEqual({ off: false, said: undefined });
        // (The reason is asked for with the text as it was put right.)
        s.field.value = " K w d ";
        s.field.onchange!();
        expect(s.asked[s.asked.length - 1]).toBe("Kwd");
    });

    it("gives the text at a press, once, and the button is off from then on", () => {
        const s = gated();
        s.field.value = KEY;
        s.field.oninput!();
        s.press();
        expect(s.given).toEqual([KEY]);
        expect(s.did.prevented).toBe(1);
        expect(s.shown().off).toBe(true);
        s.press();
        s.field.oninput!();
        expect(s.shown().off).toBe(true);
        s.press();
        expect(s.given).toEqual([KEY]);
    });

    it("A PRESS READS THE FIELD AGAIN: a field that was filled with nothing said to the page is taken at the press", () => {
        const s = gated();
        s.field.value = `${KEY} `;
        // (Nothing was heard: the button still shows off. It is a button a press reaches.)
        expect(s.shown().off).toBe(true);
        s.press();
        expect(s.given).toEqual([KEY]);
    });

    it("gives nothing at a press with no key in the field: the reason stays beside the button, and the field is where the person is", () => {
        const s = gated();
        s.field.value = TYPO;
        s.press();
        expect(s.given).toEqual([]);
        expect(s.did).toEqual({ prevented: 1, focused: 1 });
        expect(s.shown()).toEqual({ off: true, said: { words: "why: 52", fault: true } });
    });

    it("SAYS ON THE KEYBOARD'S OWN KEY THAT RETURN IN THE FIELD IS THE BUTTON'S PRESS, on the field of whichever form it is given", () => {
        // (Return in a form's field is the form's submit in a browser: the handler `press` calls here. The forms it
        // is given are the key's, and a passkey's password on the two pages that ask for one; those two are given
        // to it by their pages, which no test here draws.)
        expect(gated().field.attributes.enterkeyhint).toBe("go");
    });
});

// ------------------------------------------------------------------ the form

type Fake = {
    tag: string;
    attributes: Record<string, string>;
    listeners: Record<string, ((event: { preventDefault(): void }) => void)[]>;
    children: Fake[];
    value: string;
    textContent: string;
    hidden?: boolean;
    type?: string;
    id?: string;
    className?: string;
    htmlFor?: string;
    noValidate?: boolean;
    tabIndex?: number;
    disabled?: boolean;
    focused: number;
    setAttribute(name: string, value: string): void;
    getAttribute(name: string): string | null;
    addEventListener(kind: string, run: (event: { preventDefault(): void }) => void): void;
    append(...children: Fake[]): void;
    focus(): void;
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
            textContent: "",
            focused: 0,
            setAttribute: (name, value) => void (el.attributes[name] = value),
            getAttribute: (name) => el.attributes[name] ?? null,
            addEventListener: (kind, run) => void (el.listeners[kind] ??= []).push(run),
            append: (...children) => void el.children.push(...children),
            focus: () => void el.focused++,
            // (What a browser does for an event: the listeners, and the handler set as a property.)
            fire: (kind) => {
                const event = { preventDefault: () => undefined };
                (el.listeners[kind] ?? []).forEach((run) => run(event));
                (el as unknown as Record<string, ((event: { preventDefault(): void }) => void) | undefined>)[`on${kind}`]?.(event);
            },
        };
        made.push(el);
        return el;
    };
    return { made, page: { createElement } as unknown as { createElement(tag: string): HTMLElement } };
};

const drawn = (onKey: (secret: Uint8Array) => void = () => undefined, onBack: () => void = () => undefined, account = "alice1") => {
    const { made, page } = fakePage();
    const form = secretKeyForm({ own: true }, page, account, onKey, onBack) as unknown as Fake;
    const [name, field] = made.filter((el) => el.tag === "input");
    const [show, go, back] = made.filter((el) => el.tag === "button");
    const [nameLabel, label] = made.filter((el) => el.tag === "label");
    const [why] = made.filter((el) => el.tag === "p");
    const [line] = made.filter((el) => el.tag === "div");
    const type = (text: string) => {
        field.value = text;
        field.fire("input");
    };
    /** Whether the button is off for a person. */
    const off = () => go.attributes["aria-disabled"] === "true";
    /** What is beside the button: its words where it is shown, and whether it is said as a fault. */
    const said = () => (why.hidden ? undefined : { words: why.textContent, fault: why.className === "small notice" });
    return { made, form, name, field, show, go, back, nameLabel, label, line, why, type, off, said };
};

/** What an element is called: its id where it has one, else its class. */
const named = (el: Fake) => el.attributes.id ?? el.id ?? el.className ?? el.tag;

/**
 * WHERE A KEYBOARD'S TAB STOPS IN `el`, in order: its fields and buttons as the document has them, one with a tab
 * index above 0 before the others, and one with a tab index under 0, or one a browser holds disabled, not at all.
 */
const stops = (el: Fake): Fake[] => {
    const inOrder = (at: Fake): Fake[] => [at, ...at.children.flatMap(inOrder)];
    const index = (at: Fake) => at.tabIndex ?? Number(at.attributes.tabindex ?? 0);
    const all = inOrder(el).filter((at) => (at.tag === "input" || at.tag === "button") && !at.disabled && index(at) >= 0);
    return [...all.filter((at) => index(at) > 0).sort((a, b) => index(a) - index(b)), ...all.filter((at) => index(at) === 0)];
};

describe("the form the key is typed in", () => {
    it("IS NOT MADE IN A FRAME: nothing is created and nothing is given back", () => {
        const { made, page } = fakePage();
        expect(secretKeyForm({ own: false }, page, "alice1", () => undefined, () => undefined)).toBeUndefined();
        expect(made).toEqual([]);
    });

    it("is the account's name, its key with Show in the key's own line, the reason's line, one primary button and the way back, on the vault's own page", () => {
        const { made, form, name, field, show, go, back, nameLabel, label, line, why } = drawn();
        expect(made.filter((el) => el.tag === "input")).toEqual([name, field]);
        expect(form.children).toEqual([nameLabel, name, label, line, why, go, back]);
        // (THE KEY'S OWN LINE: the field, and Show after it. Nothing else is in it.)
        expect(line.children.map(named)).toEqual(["sk-field", "sk-show"]);
        expect(made.filter((el) => el.className === "primary")).toEqual([go]);
        expect([go.type, go.textContent, back.type, back.textContent]).toEqual(["submit", "Continue", "button", "Use a passkey instead"]);
        expect([nameLabel.textContent, nameLabel.htmlFor, label.textContent, label.htmlFor]).toEqual(["Username", name.attributes.id, "Secret key", field.attributes.id]);
        expect([show.type, show.className, line.className]).toEqual(["button", "link", "key-line"]);
    });

    it("IS WALKED BY A KEYBOARD AS IT READS: the name, the key, Show, the button, the way back, and every one of them is a stop", () => {
        expect(stops(drawn().form).map(named)).toEqual(["sk-name", "sk-field", "sk-show", "sk-go", "sk-back"]);
    });

    it("HAS THE BUTTON AS THE FIRST THING UNDER THE KEY'S LINE with nothing typed and with a whole key; while a key is typed only the reason's line is between, and it is never under the button", () => {
        const { form, line, type } = drawn();
        /** What is drawn under the key's line, from it down. */
        const under = () => form.children.slice(form.children.indexOf(line) + 1).filter((el) => !el.hidden).map(named);
        expect(under()).toEqual(["sk-go", "sk-back"]);
        type(KEY.slice(0, 31));
        expect(under()).toEqual(["sk-why", "sk-go", "sk-back"]);
        type(PASTED);
        expect(under()).toEqual(["sk-go", "sk-back"]);
    });

    it("SAYS ON THE KEYBOARD'S OWN KEY WHAT RETURN DOES: in the key's field the button's press; in the name's field, with no key typed, the way on to the key's field", () => {
        const { form, name, field } = drawn();
        expect(field.attributes.enterkeyhint).toBe("go");
        expect(name.attributes.enterkeyhint).toBe("next");
        // (Return in either field is the form's submit in a browser. With no key typed it gives nothing, and the
        // caret is in the key's field.)
        form.fire("submit");
        expect(field.focused).toBe(1);
    });

    it("says of the way back what the page that draws it says it is, where that is not the way to a passkey", () => {
        const { made, page } = fakePage();
        secretKeyForm({ own: true }, page, "alice1", () => undefined, () => undefined, "Back");
        // (The buttons as they are made: Show, the primary one, the way back.)
        expect(made.filter((el) => el.tag === "button")[2].textContent).toBe("Back");
    });

    it('WHERE THE KEY IS WHAT THE VISIT ASKS FOR FIRST, its screen and its way back say nothing of "instead"', () => {
        expect(keyScreenWords(true)).toEqual({ title: "Use your secret key", back: "Use a passkey" });
    });

    it("where the person chose the key from a screen that waited for a passkey, they read as before", () => {
        expect(keyScreenWords(false)).toEqual({ title: "Use a secret key instead", back: "Use a passkey instead" });
    });

    it("IS A USERNAME AND A PASSWORD AS EVERY SIGN-IN'S ARE, so that a password manager fills the key in and saves it under the account's name", () => {
        const { form, name, field } = drawn();
        expect(form.attributes.autocomplete).toBe("on");
        expect([name.attributes.name, name.attributes.type, name.attributes.autocomplete, name.value]).toEqual(["username", "text", "username", "alice1"]);
        expect([field.attributes.name, field.attributes.type, field.attributes.autocomplete]).toEqual(["password", "password", "current-password"]);
        // (Nothing a browser would change in a name or a key as it is typed.)
        expect([name.attributes.autocapitalize, name.attributes.spellcheck, field.attributes.autocapitalize, field.attributes.autocorrect, field.attributes.spellcheck]).toEqual(["none", "false", "none", "off", "false"]);
        // (What a key looks like is the field's example: the start of one.)
        expect(field.attributes.placeholder).toBe("KwdMAjGmerYanjeui5SH…");
        // (Where the page does not know the account, the name is the person's to give.)
        expect(drawn(undefined, undefined, "").name.value).toBe("");
    });

    it("hides the key as a password is hidden, with Show beside it; shown at a press, hidden at the next, and hidden again as it is sent", () => {
        const { form, field, show, type } = drawn();
        expect([field.attributes.type, show.textContent]).toEqual(["password", "Show"]);
        show.fire("click");
        expect([field.attributes.type, show.textContent]).toEqual(["text", "Hide"]);
        show.fire("click");
        expect([field.attributes.type, show.textContent]).toEqual(["password", "Show"]);
        show.fire("click");
        type(KEY);
        form.fire("submit");
        expect([field.attributes.type, show.textContent]).toEqual(["password", "Show"]);
    });

    it("says nothing beside the button while nothing is typed, in a line that is the field's and is said as it changes", () => {
        const { field, why, off, said } = drawn();
        expect([off(), said()]).toEqual([true, undefined]);
        expect(why.textContent).toBe("");
        expect([why.id, why.attributes.role, field.attributes["aria-describedby"]]).toEqual(["sk-why", "status", "sk-why"]);
    });

    it("puts what is typed right as it is typed, and turns the button on at exactly a key", () => {
        const { field, off, type } = drawn();
        type(" " + KEY.slice(0, 4) + " " + KEY.slice(4, 30) + "\n");
        expect(field.value).toBe(KEY.slice(0, 30));
        expect(off()).toBe(true);
        type(KEY.slice(0, 51));
        expect(off()).toBe(true);
        type(PASTED);
        expect(field.value).toBe(KEY);
        expect(off()).toBe(false);
        // (One character more, and a key's length with a typo in it: the button is off again.)
        type(KEY + "3");
        expect(off()).toBe(true);
        type(KEY);
        expect(off()).toBe(false);
        type(TYPO);
        expect(field.value).toHaveLength(52);
        expect(off()).toBe(true);
        // (The older form of 51 characters is a key too.)
        type(VECTORS.secretKeys[3].typed);
        expect(off()).toBe(false);
    });

    it("SAYS BESIDE THE DEAD BUTTON WHY IT IS OFF, AS IT IS TYPED, hidden or shown: a count while the key is not whole, a fault for what more typing cannot put right", () => {
        const { show, off, type, said } = drawn();
        type(KEY.slice(0, 31));
        expect([off(), said()]).toEqual([true, { words: "Too short: 31 of 52 characters.", fault: false }]);
        show.fire("click");
        type(KEY.slice(0, 51));
        expect([off(), said()]).toEqual([true, { words: "Too short: 51 of 52 characters.", fault: false }]);
        // (A key: the button is on and nothing is beside it.)
        type(PASTED);
        expect([off(), said()]).toEqual([false, undefined]);
        type(KEY + "3");
        expect([off(), said()]).toEqual([true, { words: "Too long: 53 of 52 characters.", fault: true }]);
        type(refused("a typo: two characters changed places"));
        expect([off(), said()]).toEqual([true, { words: "There is a typo in this key.", fault: true }]);
        type("x");
        expect([off(), said()]).toEqual([true, { words: "This is not a secret key.", fault: true }]);
        type(refused("a test network's key, not yet whole"));
        expect([off(), said()]).toEqual([true, { words: "This key is for a test network. It cannot be used here.", fault: true }]);
        type(refused("the group's order as the key number"));
        expect([off(), said()]).toEqual([true, { words: "This is not a secret key.", fault: true }]);
        // (Emptied again: nothing is said.)
        type("  ");
        expect([off(), said()]).toEqual([true, undefined]);
    });

    it("gives the 32 bytes once, and leaves the field as it was sent: the page empties it once the form is out of view", () => {
        const given: Uint8Array[] = [];
        const { form, field, off, type } = drawn((secret) => given.push(secret));
        type(KEY.slice(2));
        form.fire("submit");
        expect(given).toEqual([]);
        type(PASTED);
        form.fire("submit");
        expect(given.map((secret) => bytesToHex(secret))).toEqual([TYPED.seed]);
        expect(field.value).toBe(KEY);
        expect(off()).toBe(true);
        // (A second press, or the same text again, gives nothing more.)
        type(KEY);
        expect(off()).toBe(true);
        form.fire("submit");
        expect(given.length).toBe(1);
    });

    it("takes a key that was filled in with nothing said to the page, at the press", () => {
        const given: Uint8Array[] = [];
        const { form, field, off } = drawn((secret) => given.push(secret));
        field.value = KEY;
        expect(off()).toBe(true);
        form.fire("submit");
        expect(given.map((secret) => bytesToHex(secret))).toEqual([TYPED.seed]);
    });

    it("goes back to the passkey with nothing given, and the field emptied; and not at all once the key is given", () => {
        const given: Uint8Array[] = [];
        let back = 0;
        const d = drawn((secret) => given.push(secret), () => back++);
        d.type(KEY);
        d.back.fire("click");
        expect([back, given.length, d.field.value]).toEqual([1, 0, ""]);
        const sent = drawn((secret) => given.push(secret), () => back++);
        sent.type(KEY);
        sent.form.fire("submit");
        sent.back.fire("click");
        expect([back, given.length, sent.field.value]).toEqual([1, 1, KEY]);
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
        const prf: PrfResult = { credentialId: Uint8Array.of(1), secret: answer(), secretIs: "answer" };
        page.requests[0].answer(prf);
        const { by, prf: given } = await got;
        expect(by).toBe("passkey");
        expect(given).toBe(prf);
        expect(Array.from(given.secret)).toEqual(Array.from(answer()));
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
        const late: PrfResult = { credentialId: Uint8Array.of(1), secret: new Uint8Array(32).fill(0x11), secretIs: "answer" };
        page.requests[0].answer(late);
        await settled();
        expect(Array.from(late.secret)).toEqual(new Array(32).fill(0));
        expect(page.did).not.toContain("link gone");
        const typed = seed();
        page.keys[0](typed);
        const { by, prf } = await got;
        expect(by).toBe("key");
        expect(prf.secret).toBe(typed);
        expect(prf.secretIs).toBe("seed");
        expect(bytesToHex(prf.credentialId)).toBe(TYPED.standInId);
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
        page.keys[0](seed());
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
        const prf: PrfResult = { credentialId: Uint8Array.of(2), secret: answer(), secretIs: "answer" };
        page.requests[1].answer(prf);
        expect(await got).toEqual({ by: "passkey", prf });
    });

    it("asks for the key at once, and for no passkey, where whoever sent the visitor says they chose it", async () => {
        const page = fakeWays({ keyFirst: true });
        const got = passkeyOrKey(page.ways);
        expect(page.did).toEqual(["key asked"]);
        page.keys[0](seed());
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
