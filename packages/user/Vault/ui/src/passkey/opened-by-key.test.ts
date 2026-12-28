// WHAT THE VAULT SAYS OF WHAT OPENED AN ACCOUNT (ops.ts `describe`, `byKey`): that its id stands in for a passkey's
// ONLY where the account's secret key was typed in a passkey's place (gofractally/psibase#3310). The sign-in page
// notes the kind with the id, and asks no device for a passkey of a stand-in id.
//
// Each is unlocked by the page's own way in (`unlockWith`), kept and opened again as the vault keeps it
// (`sealHeld`, `openHeld`), and described as the sign-in page is told (`describe`).
import { afterEach, beforeEach, describe as group, expect, it, vi } from "vitest";

import { sealHeld, openHeld } from "./held";
import type { PrfResult } from "./passkey";
import { inPlaceOfPasskey } from "./secret-key";

vi.mock("../store", () => ({ seesOwnPage: async () => true }));

const CHAIN = "07".repeat(32);
const HANDLE = "ab".repeat(24);
/** The secret of the hold it is kept under (../enter/epoch.ts): its cookie's id, and its 32 bytes. */
const HOLD = { id: "AAAAAAAAAAA", value: new Uint8Array(32).fill(9) };
const secret = (fill: number) => new Uint8Array(64).fill(fill);
/** A passkey's own id, as an authenticator gives one. */
const RAW_ID = new Uint8Array(32).fill(0x5c);

let ops: typeof import("./ops");
let passkey: typeof import("./passkey");
beforeEach(async () => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(CHAIN)));
    passkey = await import("./passkey");
    ops = await import("./ops");
});
afterEach(() => vi.unstubAllGlobals());

/** What the sign-in page is told of `prf`, by way of what the vault keeps of it. */
const told = async (prf: PrfResult, facts: { passwordUsed?: boolean } = {}) => {
    const held = await sealHeld(await passkey.unlockWith(prf), facts, HANDLE, Date.now() + 60_000, HOLD);
    return ops.describe(HANDLE, (await openHeld(held, HANDLE, HOLD.value))!);
};

group("which kind of id the vault says it is (`describe`)", () => {
    it("THE ACCOUNT'S SECRET KEY, TYPED: the id stands in for a passkey's, and the vault says so", async () => {
        expect((await told(inPlaceOfPasskey(secret(0x11)))).byKey).toBe(true);
    });
    it("A PASSKEY: the id is its own, and the vault says that", async () => {
        expect((await told({ credentialId: RAW_ID, secret: secret(0x22), secretIs: "passkey" })).byKey).toBe(false);
    });
    it("A PASSKEY THAT GIVES NO SECRET, USED WITH ITS PASSWORD (the root itself is typed, under the passkey's own id): a passkey", async () => {
        expect((await told({ credentialId: RAW_ID, secret: secret(0x11), secretIs: "root" }, { passwordUsed: true })).byKey).toBe(false);
    });
    it("THE STAND-IN ID ITSELF IS TOLD AS BEFORE: the kind is said beside it, not in its place", async () => {
        const byKey = inPlaceOfPasskey(secret(0x11));
        const standIn = Buffer.from(byKey.credentialId).toString("base64url");
        expect((await told(byKey)).credentialId).toBe(standIn);
    });
});
