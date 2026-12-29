// WHAT THE VAULT SAYS OF WHAT OPENED AN ACCOUNT (ops.ts `describe`, `byKey`): that its id stands in for a passkey's
// ONLY where the account's secret key was typed in a passkey's place (gofractally/psibase#3310). The sign-in page
// notes the kind with the id, and asks no device for a passkey of a stand-in id.
//
// Each is unlocked by the page's own way in (`unlockWith`), kept and opened again as the vault keeps it
// (`sealHeld`, `openHeld`), and described as the sign-in page is told (`describe`). A secret key holds the network's
// seed (32 bytes), and the root that is kept is one way from it: which of the two it was is said where the seed is
// (`unlockWith`) and kept with the root.
import { afterEach, beforeEach, describe as group, expect, it, vi } from "vitest";

import { fakeJar } from "../browser.testkit";
import { sealHeld, openHeld } from "./held";
import type { PrfResult } from "./passkey";
import { inPlaceOfPasskey } from "./secret-key";

vi.mock("../store", () => ({ seesOwnPage: async () => true }));

const CHAIN = "07".repeat(32);
const HANDLE = "ab".repeat(24);
/** The secret of the hold it is kept under (../enter/epoch.ts): its cookie's id, and its 32 bytes. */
const HOLD = { id: "AAAAAAAAAAA", value: new Uint8Array(32).fill(9) };
/** 32 bytes: a passkey's answer, or the seed a typed key or a passkey's password holds. */
const secret = (fill: number) => new Uint8Array(32).fill(fill);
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
        expect((await told({ credentialId: RAW_ID, secret: secret(0x22), secretIs: "answer" })).byKey).toBe(false);
    });
    it("A PASSKEY THAT GIVES NO SECRET, USED WITH ITS PASSWORD (the seed itself is typed, under the passkey's own id): a passkey", async () => {
        expect((await told({ credentialId: RAW_ID, secret: secret(0x11), secretIs: "seed" }, { passwordUsed: true })).byKey).toBe(false);
    });
    it("THE STAND-IN ID ITSELF IS TOLD AS BEFORE: the kind is said beside it, not in its place", async () => {
        const byKey = inPlaceOfPasskey(secret(0x11));
        const standIn = Buffer.from(byKey.credentialId).toString("base64url");
        expect((await told(byKey)).credentialId).toBe(standIn);
    });
});

// ---------------------------------------------- where the kind is kept: with the root, inside what is sealed
//
// The root says nothing of what made it, so the kind is kept with it (held.ts): through a change of page, and through
// the hop to the vault's frame elsewhere in a browser that keeps frames apart (`carried`, `keepCarried`).

/** One place's database of what is held, as held.ts uses a browser's: each row under its handle, a key apart from the row. */
const heldDatabase = () => {
    const rows = new Map<string, unknown>();
    const idb = {
        open: () => {
            const db = {
                createObjectStore: () => undefined,
                close: () => undefined,
                transaction: () => {
                    const tx: { oncomplete?: () => void; objectStore: () => unknown } = {
                        objectStore: () => {
                            const done = <T>(result: T) => {
                                queueMicrotask(() => tx.oncomplete?.());
                                return { result };
                            };
                            return {
                                get: (handle: string) => done(rows.get(handle)),
                                put: (row: unknown, handle: string) => (rows.set(handle, row), done(handle)),
                                delete: (handle: string) => (rows.delete(handle), done(undefined)),
                                // (Nothing here is past its time: the sweep finds no row to look at.)
                                openCursor: () => {
                                    const req: { result: null; onsuccess?: () => void } = { result: null };
                                    queueMicrotask(() => {
                                        req.onsuccess?.();
                                        tx.oncomplete?.();
                                    });
                                    return req;
                                },
                            };
                        },
                    };
                    return tx;
                },
            };
            const req: { result: typeof db; onsuccess?: () => void } = { result: db };
            queueMicrotask(() => req.onsuccess?.());
            return req;
        },
    };
    return { rows, use: () => vi.stubGlobal("indexedDB", idb) };
};

/** A page of the vault, its modules loaded anew, over whichever database is in front. */
const page = async () => {
    vi.resetModules();
    return { held: await import("./held"), ops: await import("./ops"), passkey: await import("./passkey") };
};
type Page = Awaited<ReturnType<typeof page>>;

/** The account's secret key, typed on `at` and held there as the vault holds it between pages: its handle. */
const heldByKey = async (at: Page) => at.held.hold(await at.passkey.unlockWith(inPlaceOfPasskey(secret(0x11))));
/** What `at` says of what it holds under `handle`. */
const saidAt = async (at: Page, handle: string) => at.ops.describe(handle, (await at.held.take(handle))!);

group("the kind is kept with the root, inside what is sealed (held.ts)", () => {
    // (The host's cookies, which every page of the vault reads: a hold's secret lives there, ../enter/epoch.ts.)
    beforeEach(() => void vi.stubGlobal("document", fakeJar().document()));

    it("A CHANGE OF PAGE: what one page of the vault holds of a typed key, the next page takes and still says is a key", async () => {
        heldDatabase().use();
        const handle = await heldByKey(await page());
        expect((await saidAt(await page(), handle)).byKey).toBe(true);
    });

    it("THE HOP TO THE VAULT'S FRAME ELSEWHERE (a browser that keeps frames apart): carried there, it still says a key", async () => {
        const [own, frame] = [heldDatabase(), heldDatabase()];
        own.use();
        const first = await page();
        const handle = await heldByKey(first);
        const carried = (await first.held.carried(handle))!;
        frame.use();
        const there = await page();
        await there.held.keepCarried(handle, carried);
        expect((await saidAt(there, handle)).byKey).toBe(true);
    });

    it("WHAT IS HELD WITH NO MARK IS NOT A KEY'S, whatever its id: nothing works the kind out again from what is held", async () => {
        // (The very unlock of a typed key, its stand-in id and all, sealed with the mark taken out. What is carried is
        // sealed under the hold's secret, so the mark is taken out before the sealing, where it still can be.)
        const { byKey: _mark, ...unmarked } = await passkey.unlockWith(inPlaceOfPasskey(secret(0x11)));
        const held = await sealHeld(unmarked, {}, HANDLE, Date.now() + 60_000, HOLD);
        expect(ops.describe(HANDLE, (await openHeld(held, HANDLE, HOLD.value))!).byKey).toBe(false);
    });

    it("THE MARK IS INSIDE WHAT IS SEALED: the row a typed key's hold is kept as has nothing beside the sealed bytes, their key, their end and the id of the hold's secret", async () => {
        const db = heldDatabase();
        db.use();
        const handle = await heldByKey(await page());
        expect(Object.keys(db.rows.get(handle) as object).sort()).toEqual(["data", "iv", "key", "secret", "until"]);
    });
});
