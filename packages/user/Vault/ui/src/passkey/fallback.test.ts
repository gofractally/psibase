// @vitest-environment node
// A PASSKEY THAT GIVES NO SECRET WORKS WITH A PASSWORD (fallback.ts), and the password HOLDS this network's seed
// (account-keys.ts): 32 random bytes, written as a secret key is written. Nothing of the passkey is in it, so the
// password typed under "Other options" with no passkey at all is the same account.
import { beforeEach, describe, expect, it, vi } from "vitest";

import { accountKeys, bytesToHex, rootOfSeed, seedOf } from "./account-keys";
import { type FallbackUi, NotThePassword, type PasswordFormParts, newPassword, passwordForm, secretWithoutPrf, whyNotPassword } from "./fallback";
import { worksWithPassword } from "./hints";
import { createPasskey, onPasskeyWithoutSecret, readPasskey, unlockWith } from "./passkey";
import { exportedSecretKey, inPlaceOfPasskey, secretKeyOf } from "./secret-key";

const CHAIN = new Uint8Array(32).fill(7);

/** A device whose passkey signs and gives no secret; `id`: the passkey's id. What the page asked of it is counted. */
const device = (id: number[]) => {
    const asked = { made: 0, used: 0 };
    const credential = (prf: unknown) => ({ rawId: Uint8Array.from(id).buffer, response: { userHandle: new ArrayBuffer(0) }, getClientExtensionResults: () => ({ prf }) });
    vi.stubGlobal("navigator", {
        credentials: {
            create: async () => (asked.made++, credential({ enabled: false })),
            get: async () => (asked.used++, credential(undefined)),
        },
    });
    return asked;
};

/** A password manager: keeps what the page shows it, and fills it in when asked. */
const manager = () => {
    const saved: { password: string; account: string }[] = [];
    const ui: FallbackUi = {
        keep: async (entry) => void saved.push(entry),
        ask: async () => saved[saved.length - 1].password,
    };
    return { saved, ui };
};

beforeEach(() => {
    const kept = new Map<string, string>();
    vi.stubGlobal("window", {
        location: { hostname: "vault.example" },
        PublicKeyCredential: {},
        localStorage: { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) },
    });
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    return () => {
        onPasskeyWithoutSecret(undefined);
        vi.restoreAllMocks();
    };
});

describe("the password of a passkey that gives no secret", () => {
    it("is 32 bytes, each one from the browser's random source", () => {
        const filled: number[] = [];
        vi.spyOn(crypto, "getRandomValues").mockImplementation(((into: Uint8Array) => {
            filled.push(into.length);
            return into.fill(0xc3);
        }) as typeof crypto.getRandomValues);
        const password = newPassword();
        expect(filled).toEqual([32]);
        expect(bytesToHex(password)).toBe("c3".repeat(32));
    });

    it("is a seed whatever the random source gives: 32 bytes that are no key number are made one, so the password can be written", () => {
        vi.spyOn(crypto, "getRandomValues").mockImplementation(((into: Uint8Array) => into.fill(0)) as typeof crypto.getRandomValues);
        const fromZero = newPassword();
        expect(bytesToHex(fromZero)).toBe("00".repeat(31) + "01");
        expect(bytesToHex(secretKeyOf(exportedSecretKey(fromZero))!)).toBe(bytesToHex(fromZero));
        vi.spyOn(crypto, "getRandomValues").mockImplementation(((into: Uint8Array) => into.fill(0xff)) as typeof crypto.getRandomValues);
        const fromOnes = newPassword();
        expect(bytesToHex(fromOnes)).toBe("000000000000000000000000000000014551231950b75fc4402da1732fc9bec0");
        expect(bytesToHex(secretKeyOf(exportedSecretKey(fromOnes))!)).toBe(bytesToHex(fromOnes));
    });

    it("is shown as a secret key is written, under the account's name, and holds the seed: the bytes shown are the bytes returned", async () => {
        const { saved, ui } = manager();
        const secret = await secretWithoutPrf({ credentialId: Uint8Array.of(4, 4), made: { label: "alice1@07" } }, ui);
        expect(saved).toHaveLength(1);
        expect(saved[0].account).toBe("alice1@07");
        expect(saved[0].password).toMatch(/^[KL][1-9A-HJ-NP-Za-km-z]{51}$/);
        expect(secret).toHaveLength(32);
        expect(bytesToHex(secretKeyOf(saved[0].password)!)).toBe(bytesToHex(secret));
        // (Two passkeys, two passwords.)
        const other = await secretWithoutPrf({ credentialId: Uint8Array.of(4, 4), made: { label: "alice1@07" } }, ui);
        expect(bytesToHex(other)).not.toBe(bytesToHex(secret));
    });

    it("a passkey made with a password, then used with the saved password, reaches the same root and keys: one request each, none besides", async () => {
        const asked = device([9, 9]);
        const { saved, ui } = manager();
        onPasskeyWithoutSecret((evidence) => secretWithoutPrf(evidence, ui));
        const made = await createPasskey("example", { name: "alice1@07", displayName: "alice1" }, () => undefined);
        expect(made.secretIs).toBe("seed");
        const atMaking = await unlockWith(made);
        expect(saved).toHaveLength(1);
        const used = await readPasskey(Uint8Array.of(9, 9));
        expect(used.secretIs).toBe("seed");
        const atUse = await unlockWith(used);
        expect(bytesToHex(atUse.root)).toBe(bytesToHex(atMaking.root));
        // THE PASSWORD HOLDS THE SEED, as it is: not an answer this network's seed is made of.
        expect(bytesToHex(atUse.root)).toBe(bytesToHex(rootOfSeed(CHAIN, secretKeyOf(saved[0].password)!)));
        expect(bytesToHex(atUse.root)).not.toBe(bytesToHex(rootOfSeed(CHAIN, seedOf(CHAIN, secretKeyOf(saved[0].password)!))));
        expect(accountKeys(CHAIN, atUse.root, "alice1", 0n, 0n).owner).toEqual(accountKeys(CHAIN, atMaking.root, "alice1", 0n, 0n).owner);
        expect(accountKeys(CHAIN, atUse.root, "alice1", 0n, 0n).active).toEqual(accountKeys(CHAIN, atMaking.root, "alice1", 0n, 0n).active);
        expect(atUse.credentialId).toBe("CQk");
        // (The passkey is used once where it is made and once where it is used: nothing more is asked of it.)
        expect(asked).toEqual({ made: 1, used: 1 });
        expect(saved).toHaveLength(1);
    });

    it("typed under \"Other options\" with no passkey at all, reaches the root the passkey and the password reach; so does any passkey with it", async () => {
        device([9, 9]);
        const { saved, ui } = manager();
        onPasskeyWithoutSecret((evidence) => secretWithoutPrf(evidence, ui));
        await createPasskey("example", { name: "alice1@07", displayName: "alice1" }, () => undefined);
        const byPasskey = await unlockWith(await readPasskey(Uint8Array.of(9, 9)));
        // As a person pastes it: spaces, a line end.
        const pasted = ` ${saved[0].password.match(/.{4}/g)!.join(" ")}\n`;
        const byKey = await unlockWith(inPlaceOfPasskey(secretKeyOf(pasted)!));
        expect(bytesToHex(byKey.root)).toBe(bytesToHex(byPasskey.root));
        expect(bytesToHex(byKey.root)).toBe(bytesToHex(rootOfSeed(CHAIN, secretKeyOf(saved[0].password)!)));
        expect(byKey.guest.publicKey).toBe(byPasskey.guest.publicKey);
        expect(accountKeys(CHAIN, byKey.root, "alice1", 0n, 0n).owner).toEqual(accountKeys(CHAIN, byPasskey.root, "alice1", 0n, 0n).owner);
        // (Another passkey, another id: with the same password, the same root.)
        device([7, 7, 7]);
        const byOther = await unlockWith(await readPasskey(Uint8Array.of(7, 7, 7)));
        expect(bytesToHex(byOther.root)).toBe(bytesToHex(byPasskey.root));
    });

    it("what is filled in is taken as a secret key is taken; what is no password is said to be none", async () => {
        // (Bitcoin's own example of the form: the key number 0c28...aa1d.)
        const password = "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617";
        const ask = (text: string) => secretWithoutPrf({ credentialId: Uint8Array.of(1) }, { keep: async () => undefined, ask: async () => text });
        expect(bytesToHex(await ask(`  ${password.slice(0, 20)} ${password.slice(20)}\n`))).toBe("0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d");
        // (Nothing; what a password once was, 128 hex characters; a character lost; one more; a typo; a test network's key.)
        for (const text of ["", "5a".repeat(64), password.slice(1), password + "5", password.slice(0, 51) + "8", "cMzLdeGd5vEqxB8B6VFQoRopQ3sLAAvEzDAoQgvX54xwofSWj1fx"])
            await expect(ask(text)).rejects.toBeInstanceOf(NotThePassword);
    });

    it("this browser remembers that the passkey works with a password, where one was made and where one was used", async () => {
        const { ui } = manager();
        expect(worksWithPassword(Uint8Array.of(4, 4))).toBe(false);
        await secretWithoutPrf({ credentialId: Uint8Array.of(4, 4), made: { label: "alice1@07" } }, ui);
        expect(worksWithPassword(Uint8Array.of(4, 4))).toBe(true);
        expect(worksWithPassword(Uint8Array.of(5))).toBe(false);
        await secretWithoutPrf({ credentialId: Uint8Array.of(5) }, ui);
        expect(worksWithPassword(Uint8Array.of(5))).toBe(true);
        expect(worksWithPassword(Uint8Array.of(6))).toBe(false);
    });
});


// ------------------------------------------------------- the password's screens

/** Bitcoin's own example of the form, as a password; and the same with one character changed. */
const PASSWORD = "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617";
const TYPO = PASSWORD.slice(0, 51) + "8";
const NOT_IT = "That is not the password this site made for alice1. Check the entry for alice1 in your password manager.";

describe("what a password screen says beside its dead button", () => {
    it("is nothing for an empty field and nothing for a password", () => {
        expect(whyNotPassword("", "alice1", "alice1")).toBe("");
        expect(whyNotPassword(" \n", "alice1", "alice1")).toBe("");
        expect(whyNotPassword(PASSWORD, "alice1", "alice1")).toBe("");
        expect(whyNotPassword(` ${PASSWORD.slice(0, 20)} ${PASSWORD.slice(20)}\n`, "alice1", "alice1")).toBe("");
    });

    it("counts the characters while the password is not whole, and says no more", () => {
        expect(whyNotPassword(PASSWORD.slice(0, 31), "alice1", "alice1")).toBe("Too short: 31 of 52 characters.");
    });

    it("says a typo is one, and where the right password is", () => {
        expect(whyNotPassword(TYPO, "alice1", "alice1")).toBe("There is a typo: the check does not match. Check the entry for alice1 in your password manager.");
    });

    it("says of anything else that it is not the password, whose password is asked for, and which entry to look at", () => {
        // (One character more; what a password once was, 128 hex characters; a test network's key; something else altogether.)
        for (const text of [PASSWORD + "5", "5a".repeat(64), "cMzLdeGd5vEqxB8B6VFQoRopQ3sLAAvEzDAoQgvX54xwofSWj1fx", "hunter2"]) expect(whyNotPassword(text, "alice1", "alice1"), text).toBe(NOT_IT);
        expect(whyNotPassword(PASSWORD + "5", "this passkey", "vault.example")).toBe(
            "That is not the password this site made for this passkey. Check the entry for vault.example in your password manager.",
        );
    });
});

/** A password screen's elements, as much of them as the form touches; `press`: what a browser does at a press of the button. */
const screenParts = (held = "") => {
    const did = { prevented: 0, focused: 0 };
    const field = { value: held, oninput: null as null | (() => void), onchange: null as null | (() => void), focus: () => void did.focused++ };
    const form = { onsubmit: null as null | ((event: { preventDefault(): void }) => void) };
    const go = { attributes: {} as Record<string, string>, disabled: false, setAttribute: (name: string, value: string) => void (go.attributes[name] = value) };
    const why = { textContent: "left from before", className: "small notice", hidden: false };
    const press = () => {
        // (A button a browser holds disabled takes no press.)
        if (!go.disabled) form.onsubmit?.({ preventDefault: () => void did.prevented++ });
    };
    const given: string[] = [];
    const asked: string[] = [];
    passwordForm(
        { form, field, go, why } as unknown as PasswordFormParts,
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

describe("a password screen's form", () => {
    it("starts with the button off and nothing beside it, whatever the screen showed before", () => {
        expect(screenParts().shown()).toEqual({ off: true, said: undefined });
        // (A field that already holds the password: the button is on from the start.)
        expect(screenParts(PASSWORD).shown()).toEqual({ off: false, said: undefined });
    });

    it("turns the button on at a password and off at anything else, with the reason beside it, as it is typed", () => {
        const s = screenParts();
        s.field.value = PASSWORD.slice(0, 31);
        s.field.oninput!();
        expect(s.shown()).toEqual({ off: true, said: { words: "why: 31", fault: false } });
        s.field.value = PASSWORD;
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
        const s = screenParts();
        s.field.value = ` ${PASSWORD.slice(0, 20)} ${PASSWORD.slice(20)}\n`;
        s.field.onchange!();
        expect(s.field.value).toBe(PASSWORD);
        expect(s.shown()).toEqual({ off: false, said: undefined });
        // (The reason is asked for with the text as it was put right.)
        s.field.value = " K w d ";
        s.field.onchange!();
        expect(s.asked[s.asked.length - 1]).toBe("Kwd");
    });

    it("gives the password at a press, once, and the button is off from then on", () => {
        const s = screenParts();
        s.field.value = PASSWORD;
        s.field.oninput!();
        s.press();
        expect(s.given).toEqual([PASSWORD]);
        expect(s.did.prevented).toBe(1);
        expect(s.shown().off).toBe(true);
        s.press();
        s.field.oninput!();
        expect(s.shown().off).toBe(true);
        s.press();
        expect(s.given).toEqual([PASSWORD]);
    });

    it("A PRESS READS THE FIELD AGAIN: a field that was filled with nothing said to the page is taken at the press", () => {
        const s = screenParts();
        s.field.value = `${PASSWORD} `;
        // (Nothing was heard: the button still shows off. It is a button a press reaches.)
        expect(s.shown().off).toBe(true);
        s.press();
        expect(s.given).toEqual([PASSWORD]);
    });

    it("gives nothing at a press with no password in the field: the reason stays beside the button, and the field is where the person is", () => {
        const s = screenParts();
        s.field.value = TYPO;
        s.press();
        expect(s.given).toEqual([]);
        expect(s.did).toEqual({ prevented: 1, focused: 1 });
        expect(s.shown()).toEqual({ off: true, said: { words: "why: 52", fault: true } });
    });
});
