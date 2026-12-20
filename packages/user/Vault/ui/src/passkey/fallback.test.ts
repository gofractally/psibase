// @vitest-environment node
// A PASSKEY THAT GIVES NO SECRET WORKS WITH A PASSWORD (fallback.ts), and the password IS this network's root
// (account-keys.ts): 64 random bytes, written as a secret key is written. Nothing of the passkey is in it, so the
// password typed under "Other options" with no passkey at all is the same account.
import { beforeEach, describe, expect, it, vi } from "vitest";

import { accountKeys, bytesToHex, rootFrom } from "./account-keys";
import { type FallbackUi, NotThePassword, looksLikePassword, newPassword, secretWithoutPrf } from "./fallback";
import { worksWithPassword } from "./hints";
import { createPasskey, onPasskeyWithoutSecret, readPasskey, unlockWith } from "./passkey";
import { inPlaceOfPasskey, secretKeyOf } from "./secret-key";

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
    it("is 64 bytes, each one from the browser's random source", () => {
        const filled: number[] = [];
        vi.spyOn(crypto, "getRandomValues").mockImplementation(((into: Uint8Array) => {
            filled.push(into.length);
            return into.fill(0xc3);
        }) as typeof crypto.getRandomValues);
        const password = newPassword();
        expect(filled).toEqual([64]);
        expect(bytesToHex(password)).toBe("c3".repeat(64));
    });

    it("is shown as 128 hex characters under the account's name, and is the root: the bytes shown are the bytes returned", async () => {
        const { saved, ui } = manager();
        const secret = await secretWithoutPrf({ credentialId: Uint8Array.of(4, 4), made: { label: "alice1@07" } }, ui);
        expect(saved).toHaveLength(1);
        expect(saved[0].account).toBe("alice1@07");
        expect(saved[0].password).toMatch(/^[0-9a-f]{128}$/);
        expect(secret).toHaveLength(64);
        expect(bytesToHex(secret)).toBe(saved[0].password);
        // (Two passkeys, two passwords.)
        const other = await secretWithoutPrf({ credentialId: Uint8Array.of(4, 4), made: { label: "alice1@07" } }, ui);
        expect(bytesToHex(other)).not.toBe(bytesToHex(secret));
    });

    it("a passkey made with a password, then used with the saved password, reaches the same root and keys: one request each, none besides", async () => {
        const asked = device([9, 9]);
        const { saved, ui } = manager();
        onPasskeyWithoutSecret((evidence) => secretWithoutPrf(evidence, ui));
        const made = await createPasskey("example", { name: "alice1@07", displayName: "alice1" }, () => undefined);
        expect(made.secretIs).toBe("root");
        const atMaking = await unlockWith(made);
        expect(saved).toHaveLength(1);
        const used = await readPasskey(Uint8Array.of(9, 9));
        expect(used.secretIs).toBe("root");
        const atUse = await unlockWith(used);
        expect(bytesToHex(atUse.root)).toBe(bytesToHex(atMaking.root));
        // THE PASSWORD IS THE ROOT, as it is: not this network's hash of it.
        expect(bytesToHex(atUse.root)).toBe(saved[0].password);
        expect(bytesToHex(atUse.root)).not.toBe(bytesToHex(rootFrom(CHAIN, secretKeyOf(saved[0].password)!)));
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
        // As a person pastes it: capitals, spaces.
        const pasted = saved[0].password.toUpperCase().match(/.{4}/g)!.join(" ");
        const byKey = await unlockWith(inPlaceOfPasskey(secretKeyOf(pasted)!));
        expect(bytesToHex(byKey.root)).toBe(bytesToHex(byPasskey.root));
        expect(bytesToHex(byKey.root)).toBe(saved[0].password);
        expect(byKey.guest.publicKey).toBe(byPasskey.guest.publicKey);
        expect(accountKeys(CHAIN, byKey.root, "alice1", 0n, 0n).owner).toEqual(accountKeys(CHAIN, byPasskey.root, "alice1", 0n, 0n).owner);
        // (Another passkey, another id: with the same password, the same root.)
        device([7, 7, 7]);
        const byOther = await unlockWith(await readPasskey(Uint8Array.of(7, 7, 7)));
        expect(bytesToHex(byOther.root)).toBe(bytesToHex(byPasskey.root));
    });

    it("what is filled in is taken as a secret key is taken; what is no password is said to be none", async () => {
        const password = "5a".repeat(64);
        const ask = (text: string) => secretWithoutPrf({ credentialId: Uint8Array.of(1) }, { keep: async () => undefined, ask: async () => text });
        expect(bytesToHex(await ask(`  0x${password.toUpperCase()}\n`))).toBe(password);
        for (const text of ["", "5a".repeat(32), password.slice(1), password + "5", "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn"]) {
            await expect(ask(text)).rejects.toBeInstanceOf(NotThePassword);
            expect(looksLikePassword(text)).toBe(false);
        }
        expect(looksLikePassword(password)).toBe(true);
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
