// THE DOCK'S GRANT CARRIES P (enter/grant.ts, version 2): who gets one, what the frame under the dock's pages answers
// from it where the browser keeps the vault's own storage apart, and WHEN IT GOES: signed out, signed out by another
// device (the account's signing key replaced), or its time up.
//
// The store is the real one over a stand-in for the browser's database (each `browser()` is one place: the vault's
// own storage, or the frame's storage under some top-level page). The keys are made by the real functions from a
// passkey's secret; the chain's word on the account's signing key is what the vault's one reader of the account's
// record gives (cli-login/chain-record.ts `readRecord`, stood in for here: what the node's answers come to there is
// held on the service's own bytes in cli-login/chain-record.test.ts).
import { secp256k1 } from "@noble/curves/secp256k1";
import { bytesToHex, randomBytes, utf8ToBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountName } from "../../../../shared-ui/lib/account-codec.ts";
import { CLOCK_MS, FIRST_EPOCH, RAISED_FIRST, fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import { accountNumber, serviceSecret, settingsKey } from "./derive";
import { decodeGrant } from "./enter/grant";
import { type PrivateKey, publicSpki } from "./keystore-codec";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { openVault } from "./vault.testkit";
import { overWire } from "./wire.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const hex = bytesToHex;
const NOTE = hex(utf8ToBytes("note/1"));
const DAY = 24 * 60 * 60;

const browser = () => {
    const rows = new Map<string, unknown>();
    /** `reads`: called with the id of each row as it is read (what another tab does between two steps of one page). */
    const place: { rows: Map<string, unknown>; reads?: (id: string) => void; use: () => void } = { rows, use: () => void ((globalThis as { indexedDB?: unknown }).indexedDB = idb) };
    // (The stand-in the vault's tests share: browser.testkit.ts.)
    const idb = fakeIndexedDBOver(rows, (id) => place.reads?.(id));
    return place;
};

const passkey = (secret: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(secret));
    const n = accountNumber(account);
    return { root, key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};

/**
 * How the read of the account's record ends: a record naming this signing key; the chain has no such account; the
 * node refuses the read, not knowing this browser; the node fails; or it is not reached.
 */
let chainSays: { active: PrivateKey } | "no such account" | "refused" | "failed" | "unreachable";
let chainAsked = 0;
const signing = (): PrivateKey => ({ curve: "k1", secret: randomBytes(32) });

vi.mock("./cli-login/chain-record", async (original) => {
    const real = await original<typeof import("./cli-login/chain-record")>();
    const readRecord: typeof real.readRecord = async () => {
        ++chainAsked;
        if (chainSays === "unreachable") throw new TypeError("Failed to fetch");
        if (chainSays === "refused") throw new real.NotSignedIn();
        if (chainSays === "failed") throw new Error("the account could not be read");
        if (chainSays === "no such account") return undefined;
        // (The key as the record gives it: the hex of its DER bytes.)
        const key = hex(publicSpki(chainSays.active));
        return { state: "normal", owner: { key, seq: 0n }, active: { key, seq: 0n } };
    };
    return { ...real, readRecord };
});

let session: typeof import("./session");
let store: typeof import("./store");
let answer: typeof import("./answer").answer;
/** The modules anew, as the vault's own page (`own`) or as a frame under another site's page in a browser that keeps storage apart. */
const load = async (own: boolean) => {
    vi.resetModules();
    vi.stubGlobal("fetch", async (url: string) => {
        if (url === "/common/chainid") return new Response(JSON.stringify(hex(CHAIN)));
        return new Response("", { status: 404 });
    });
    const w: Record<string, unknown> = {};
    w.top = own ? w : {};
    vi.stubGlobal("window", w);
    session = await import("./session");
    store = await import("./store");
    answer = (await import("./answer")).answer;
};
beforeEach(() => {
    chainAsked = 0;
    return load(true);
});
afterEach(() => vi.restoreAllMocks());

/** The account's vault is made in the browser in use (or opened again there by the passkey it was made with), with a passkey that was found to be the account's. */
const open = (k: ReturnType<typeof passkey>, account: string, legacy = false) => openVault(session, store, account, k.key, k.credentialId, { derived: legacy ? undefined : k.p, foundOwn: true });
/** The clock, in seconds since 1970. */
const at = (seconds: number) => vi.spyOn(Date, "now").mockReturnValue(seconds * 1000);
const T0 = 1_800_000_000;

/** What is asked of the key store that takes the account's P, each with what it answers. */
const eph = hex(secp256k1.getPublicKey(new Uint8Array(32).fill(9), true));
const asks = (account: string): Record<string, unknown>[] => [
    { op: "ks/roots", account },
    { op: "ks/account-keys", account },
    { op: "ks/app-pub", account, app: "notes", label: "mail" },
    { op: "ks/app-xpub", account, app: "notes", label: "mail" },
    { op: "ks/app-decap", account, app: "notes", items: [{ eph, context: NOTE }] },
    { op: "ks/app-decap", account, app: "chat", key: { kind: "plain", label: "mail" }, items: [{ eph, context: NOTE }] },
    { op: "ks/app-sign", account, app: "notes", items: [{ digest: "11".repeat(32), context: NOTE }] },
];

/**
 * The frame's storage under some top-level page, with the grant the vault's own page placed there for `app`: made at
 * `T0`, at epoch 3, with P in it only if `withP`. Returns the place and the grant's signing key.
 */
const placed = async (k: ReturnType<typeof passkey>, app: string, withP: boolean, account = "bob") => {
    const place = browser();
    place.use();
    await load(false);
    const key = signing();
    const scope = { chainId: CHAIN, account };
    const vs = serviceSecret(k.p, scope, app);
    await (await import("./enter/kept")).keepGrant({
        chainId: CHAIN,
        account,
        app,
        epoch: 3,
        time: T0,
        partitionSecret: new Uint8Array(32).fill(1),
        signingKey: { curve: key.curve, secret: Uint8Array.from(key.secret) },
        serviceSecret: vs,
        settingsKey: settingsKey(vs, scope, app),
        ...(withP ? { portable: Uint8Array.from(k.p) } : {}),
        imported: {},
        erasable: {},
    });
    return { place, key };
};
/** (The message carries bytes; what is written and compared here is their hex: wire.testkit.ts.) */
const asked = (request: Record<string, unknown>, epochs: Record<string, number> = { bob: 3 }) => overWire((sent) => answer("host", "host", sent as never, epochs))(request);
/** The same asked where the vault's own storage answers (no epochs are handed there). */
const askedOwn = (request: Record<string, unknown>) => overWire((sent) => answer("host", "host", sent as never))(request);
const apart = { code: "not-here", detail: { partition: true } };
const grantRow = (place: ReturnType<typeof browser>, account = "bob") => place.rows.get(`grant:${hex(CHAIN)}:${account}`);

describe("who is given P: the grant the vault's own page makes (enter/make-grant.ts)", () => {
    /** The grant for `app` as the vault's own page makes it, opened as the frame that asked opens it. */
    const made = async (k: ReturnType<typeof passkey>, app: string, legacy = false) => {
        browser().use();
        await open(k, "bob", legacy);
        // (The host's cookies: the jar the vault's tests share, browser.testkit.ts.)
        vi.stubGlobal("document", fakeJar().document());
        await (await import("./keystore")).keepAccountKey("bob", signing(), (await import("./enter/epoch")).presentEpoch("bob"));
        const { newRequestKey, openWith } = await import("./enter/transport");
        const frame = await newRequestKey();
        const request = { publicHalf: frame.publicHalf, nonce: frame.nonce, shared: false, held: [] };
        const v = (await store.recall(`${hex(CHAIN)}:bob`))!;
        const sealed = await (await import("./enter/make-grant")).sealedGrantFor(v, request, "bob", app);
        return decodeGrant(await openWith(frame.privateKey, request, "grant", app, sealed));
    };
    it("THE DOCK'S carries the account's P, the one its passkey makes", async () => {
        const k = passkey(0x2a, "bob");
        const grant = await made(k, "home");
        expect(grant.app).toBe("home");
        expect(hex(grant.portable!)).toBe(hex(k.p));
    });
    it("NO OTHER APP'S carries it, or anything P is found in", async () => {
        const k = passkey(0x2a, "bob");
        for (const app of ["notes", "tokens", "homes", "supervisor"]) {
            const grant = await made(k, app);
            expect(grant.app).toBe(app);
            expect(grant.portable).toBeUndefined();
            for (const field of [grant.serviceSecret, grant.settingsKey, grant.partitionSecret, grant.signingKey.secret]) expect(hex(field)).not.toBe(hex(k.p));
        }
    });
    it("where P is not in the vault yet (its passkey has not been used here since) the dock's grant has none: nothing is made up in its place", async () => {
        const grant = await made(passkey(0x2a, "bob"), "home", true);
        expect(grant.portable).toBeUndefined();
    });
});

describe("the vault's own record that an app was given an account (enter/make-grant.ts; gofractally/psibase#3208)", () => {
    /**
     * The vault's own storage with bob's vault open and a signing key kept, the cookies of its host, and the making of a
     * grant for a frame's request. BOB HAD NO EPOCH: the keep begins it at the clock, which these set (`CLOCK_MS`), so
     * it is `FIRST_EPOCH`; the sign-out after it leaves `RAISED_FIRST`.
     */
    const own = async () => {
        const place = browser();
        place.use();
        await open(passkey(0x2a, "bob"), "bob");
        // (The host's cookies: the jar the vault's tests share, browser.testkit.ts.)
        const jar = fakeJar();
        vi.stubGlobal("document", jar.document());
        vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS);
        /** The account's signing key kept at its present epoch, as its passkey keeps it (passkey/ops.ts `keepActiveKey`); `at`: at that epoch instead, or with none. */
        const keep = async (at?: number | "none") =>
            (await import("./keystore")).keepAccountKey("bob", signing(), at === "none" ? undefined : (at ?? (await import("./enter/epoch")).presentEpoch("bob")));
        await keep();
        const { newRequestKey, openWith } = await import("./enter/transport");
        /** `spoiled`: the frame's request names no key anything can be sealed to. */
        const give = async (app: string, spoiled = false) => {
            const frame = await newRequestKey();
            const request = { publicHalf: spoiled ? new Uint8Array(5) : frame.publicHalf, nonce: frame.nonce, shared: false, held: [] };
            const v = (await store.recall(`${hex(CHAIN)}:bob`))!;
            const sealed = await (await import("./enter/make-grant")).sealedGrantFor(v, request, "bob", app);
            /** The grant, as the frame that asked opens it. */
            return { opened: async () => decodeGrant(await openWith(frame.privateKey, request, "grant", app, sealed)) };
        };
        const record = (app: string) => place.rows.get(`partition:${hex(CHAIN)}:bob:${app}`) as { secret: Uint8Array; epoch?: number } | undefined;
        return { place, jar, give, keep, record };
    };
    const signOut = async () => (await import("./enter/epoch")).raiseEpoch("bob");
    it("says the EPOCH THE GRANT WAS MADE AT, for that app and no other: the account's first is the clock's number", async () => {
        const { give, record } = await own();
        expect(record("tokens")).toBeUndefined();
        await give("tokens");
        expect(record("tokens")?.epoch).toBe(FIRST_EPOCH);
        expect(record("notes")).toBeUndefined();
    });
    it("after the account was signed out of this browser (its epoch raised) the record still says the epoch that no longer stands, until a grant is made again, with the key its passkey has put here since: then the new one, under the same partition secret", async () => {
        const { jar, give, keep, record } = await own();
        await give("tokens");
        const secret = hex(record("tokens")!.secret);
        await signOut();
        expect(jar.value("__Host-VE-bob")).toBe(String(RAISED_FIRST));
        expect(record("tokens")?.epoch).toBe(FIRST_EPOCH);
        await keep();
        await give("notes");
        expect(record("tokens")?.epoch).toBe(FIRST_EPOCH);
        expect(record("notes")?.epoch).toBe(RAISED_FIRST);
        await give("tokens");
        expect(record("tokens")?.epoch).toBe(RAISED_FIRST);
        expect(hex(record("tokens")!.secret)).toBe(secret);
    });
    it("a grant that COULD NOT BE MADE is not recorded as given: a first one leaves a record with no epoch, a later one leaves the epoch of the grant that was made", async () => {
        const { give, keep, record } = await own();
        await expect(give("tokens", true)).rejects.toThrow();
        expect(record("tokens")).toBeDefined();
        expect(record("tokens")).not.toHaveProperty("epoch");
        await give("tokens");
        expect(record("tokens")?.epoch).toBe(FIRST_EPOCH);
        await signOut();
        await keep();
        await expect(give("tokens", true)).rejects.toThrow();
        expect(record("tokens")?.epoch).toBe(FIRST_EPOCH);
    });

    // A PAGE DECIDES THAT A GRANT MAY BE MADE, MAY SHOW A QUESTION FOR MINUTES, AND MAKES IT AFTER THE ANSWER. What
    // it found as it started is not what is handed on: the key is looked at again where the grant is made.
    it("THE ACCOUNT WAS SIGNED OUT OF THIS BROWSER SINCE ITS KEY WAS KEPT (in another tab, while a question stood: its epoch is raised and the key is still here): NO GRANT IS MADE with that key, for an app that was given the account before or for one that was not, and nothing is recorded", async () => {
        const { give, record } = await own();
        await give("tokens");
        await signOut();
        await expect(give("tokens")).rejects.toThrow("no signing key for bob that stands");
        await expect(give("notes")).rejects.toThrow("no signing key for bob that stands");
        expect(record("tokens")?.epoch).toBe(FIRST_EPOCH);
        expect(record("notes")).toBeUndefined();
    });
    it("nor with a key that was kept with NO epoch, nor where the account's epoch CANNOT BE READ now: and the epoch is not made anew for the asking", async () => {
        const none = await own();
        await none.keep("none");
        await expect(none.give("tokens")).rejects.toThrow("no signing key for bob that stands");

        const unread = await own();
        for (const name of unread.jar.names()) unread.jar.remove(name);
        await expect(unread.give("tokens")).rejects.toThrow("no signing key for bob that stands");
        expect(unread.jar.names()).toEqual([]);
        expect(unread.record("tokens")).toBeUndefined();
    });
    it("THE GRANT SAYS THE EPOCH ITS KEY WAS KEPT AT, not the epoch as it reads when the grant is sealed: a sign-out that lands after the key was read out leaves a grant that is behind as it is made. Its record says that epoch too, and the frame it was made for does not keep it", async () => {
        const { place, jar, give, record } = await own();
        // (The sign-out lands between the key being read out and the grant being put together: as the page reads its record of the app.)
        const { raiseEpoch } = await import("./enter/epoch");
        let landed = 0;
        place.reads = (id) => {
            if (id.startsWith("partition:") && landed++ === 0) raiseEpoch("bob");
        };
        const grant = await (await give("tokens")).opened();
        expect(landed).toBeGreaterThan(0);
        expect(jar.value("__Host-VE-bob")).toBe(String(RAISED_FIRST));
        expect(grant.epoch).toBe(FIRST_EPOCH);
        expect(record("tokens")?.epoch).toBe(FIRST_EPOCH);
        // (Under the app's pages, with the account's epoch as it reads there now: enter/kept.ts.)
        browser().use();
        await load(false);
        const kept = await import("./enter/kept");
        await kept.keepGrant(grant);
        expect(await kept.grantOf(hex(CHAIN), "bob", { bob: RAISED_FIRST })).toBeUndefined();
        // (One made at the epoch that stands is kept and answered from.)
        await kept.keepGrant({ ...grant, epoch: RAISED_FIRST });
        expect((await kept.grantOf(hex(CHAIN), "bob", { bob: RAISED_FIRST }))?.app).toBe("tokens");
    });

    it("BOB'S EPOCH IS BEGUN ANEW, ITS COOKIE BEING GONE (enter/epoch.ts; gofractally/psibase#3454), whatever epoch his key and the record of an app were kept at, UNDER THE ONE THAT IS BEGUN OR ABOVE IT: the epoch begun is the clock's, by an asking of his present epoch and by a raise. The record then says an epoch that is not his present one, so the sign-in page's note does not decide there (enter/again.ts `noteDecides`), and no grant is made with the key from before (keystore.ts `keptStands`: a key stands only at the very epoch it was kept at). Before the cookie went the note decided", async () => {
        const COOKIE = "__Host-VE-bob";
        const { noteDecides } = await import("./enter/again");
        const { epochs, presentEpoch, raiseEpoch } = await import("./enter/epoch");
        /**
         * The epoch bob has as his key is kept and the app is given him, each with how it came to be. UNDER THE ONE
         * THE CLOCK BEGINS ANEW: a small number, written by hand; one begun at the clock an hour before and raised
         * three times. ABOVE IT: one begun while the clock was an hour ahead (it was set back since); one begun at
         * this very second and raised three times (the raises outran the clock's seconds).
         */
        const BEFORE: [name: string, epoch: number, come: (jar: ReturnType<typeof fakeJar>) => void][] = [
            ...[1, 2, 7].map((small): [string, number, (jar: ReturnType<typeof fakeJar>) => void] => [`${small}, a small number`, small, (jar) => jar.rewrite(COOKIE, String(small))]),
            [
                "one begun at the clock an hour before and raised three times",
                FIRST_EPOCH - 3595,
                (jar) => {
                    jar.remove(COOKIE);
                    vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS - 3_600_000);
                    presentEpoch("bob");
                    for (let raise = 0; raise < 3; ++raise) raiseEpoch("bob");
                },
            ],
            [
                "one begun while the clock was an hour ahead",
                FIRST_EPOCH + 3600,
                (jar) => {
                    jar.remove(COOKIE);
                    vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS + 3_600_000);
                    presentEpoch("bob");
                },
            ],
            [
                "one begun at this very second and raised three times",
                FIRST_EPOCH + 5,
                (jar) => {
                    jar.remove(COOKIE);
                    presentEpoch("bob");
                    for (let raise = 0; raise < 3; ++raise) raiseEpoch("bob");
                },
            ],
        ];
        const ANEW = [
            ["asked", () => void presentEpoch("bob"), FIRST_EPOCH],
            ["raised", () => void raiseEpoch("bob"), RAISED_FIRST],
        ] as const;
        const said: unknown[] = [];
        for (const [name, , come] of BEFORE)
            for (const [anew, begin] of ANEW) {
                const { jar, give, keep, record } = await own();
                come(jar);
                await keep();
                await give("tokens");
                /** Whether the note decides, all else being so: the page's own copy was whole, and the address carries a mark. */
                const decides = () => noteDecides({ withoutPasskey: true, given: record("tokens"), epoch: epochs().bob, mark: "A".repeat(22) });
                const before = { given: record("tokens")?.epoch, decides: decides() };
                jar.remove(COOKIE);
                vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS);
                begin();
                const made = await give("notes").then(
                    () => "made",
                    (e: unknown) => (e instanceof Error ? e.message : String(e)),
                );
                said.push({ name, anew, before, epochNow: jar.value(COOKIE), decides: decides(), made });
            }
        expect(said).toEqual(
            BEFORE.flatMap(([name, then]) =>
                ANEW.map(([anew, , begun]) => ({ name, anew, before: { given: then, decides: true }, epochNow: String(begun), decides: false, made: "This browser's vault has no signing key for bob that stands." })),
            ),
        );
    });
});

describe("under the dock's pages, where the browser keeps the vault's own storage apart", () => {
    it("WHAT THE VAULT'S OWN STORAGE ANSWERS IS ANSWERED THERE, the same to the byte: the roots, the account's keys, an app's keys, what opens a box, a signature", async () => {
        const k = passkey(0x2a, "bob");
        browser().use();
        await open(k, "bob");
        const own = [];
        for (const ask of asks("bob")) own.push(await askedOwn(ask));
        expect(own.length).toBe(7);
        at(T0 + 60);
        const { key } = await placed(k, "home", true);
        chainSays = { active: key };
        const there = [];
        for (const ask of asks("bob")) there.push(await asked(ask));
        expect(there).toEqual(own);
    });
    it("AN APP'S SEALED DATA (its settings, kept in the person's files) is sealed and opened there with the key the vault's own storage uses: each opens what the other sealed", async () => {
        const k = passkey(0x2a, "bob");
        const data = "c0ffee".repeat(8);
        const own = browser();
        own.use();
        await open(k, "bob");
        const sealedOwn = (await askedOwn({ op: "ks/seal", account: "bob", app: "chat", name: "seed", data })) as { sealed: string };
        at(T0 + 60);
        const { key } = await placed(k, "home", true);
        chainSays = { active: key };
        expect(await asked({ op: "ks/open", account: "bob", app: "chat", name: "seed", sealed: sealedOwn.sealed })).toEqual({ data });
        const sealedThere = (await asked({ op: "ks/seal", account: "bob", app: "chat", name: "seed", data })) as { sealed: string };
        // (Another app's key, and another name, do not open it.)
        await expect(asked({ op: "ks/open", account: "bob", app: "notes", name: "seed", sealed: sealedThere.sealed })).rejects.toMatchObject({ code: "invalid-input" });
        await expect(asked({ op: "ks/open", account: "bob", app: "chat", name: "other", sealed: sealedThere.sealed })).rejects.toMatchObject({ code: "invalid-input" });
        own.use();
        await load(true);
        await open(k, "bob");
        expect(await askedOwn({ op: "ks/open", account: "bob", app: "chat", name: "seed", sealed: sealedThere.sealed })).toEqual({ data });
    });
    it("NOT under another app's pages, and not under the dock's where its grant has no P: another app's data is not sealed or opened there (`no-key`)", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        for (const [app, withP] of [["notes", false], ["home", false]] as const) {
            const { key } = await placed(k, app, withP);
            chainSays = { active: key };
            await expect(asked({ op: "ks/seal", account: "bob", app: "chat", name: "seed", data: "00" }), app).rejects.toMatchObject({ code: "no-key", detail: { partition: true } });
        }
    });
    it("where the chain names another signing key for the account, or cannot be asked, the dock's grant seals nothing for another app", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        await placed(k, "home", true);
        chainSays = { active: signing() };
        await expect(asked({ op: "ks/seal", account: "bob", app: "chat", name: "seed", data: "00" })).rejects.toMatchObject({ code: "no-key" });
    });
    it("under ANOTHER APP'S pages nothing of it is answered (`not-here`)", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { key } = await placed(k, "notes", false);
        chainSays = { active: key };
        for (const ask of asks("bob")) await expect(asked(ask), String(ask.op)).rejects.toMatchObject(apart);
    });
    it("under the dock's where its grant has NO P (placed before one was carried) nothing is answered either, AND IT IS SAID AS THAT (`no-secret`): the chain is not asked, and the grant stays", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place, key } = await placed(k, "home", false);
        chainSays = { active: key };
        for (const ask of asks("bob")) await expect(asked(ask), String(ask.op)).rejects.toMatchObject({ code: "no-secret", detail: { partition: true } });
        expect(chainAsked).toBe(0);
        expect(grantRow(place)).toBeDefined();
        // Not said of a grant that no longer stands, nor of another account.
        await expect(asked({ op: "ks/roots", account: "bob" }, { bob: 4 })).rejects.toMatchObject(apart);
        const again = await placed(k, "home", false);
        expect(grantRow(again.place)).toBeDefined();
        await expect(asked({ op: "ks/roots", account: "alice" }, { bob: 3, alice: 3 })).rejects.toMatchObject(apart);
    });
    it("another account than the grant's is answered nothing", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { key } = await placed(k, "home", true);
        chainSays = { active: key };
        for (const ask of asks("alice")) await expect(asked(ask, { bob: 3, alice: 3 })).rejects.toMatchObject(apart);
    });
    it("no answer there holds P or a private key made from it", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { key } = await placed(k, "home", true);
        chainSays = { active: key };
        const said = JSON.stringify(await Promise.all(asks("bob").map((ask) => asked(ask))));
        expect(said).not.toContain(hex(k.p));
        const { rootPrivate, appPrivate, appNumber } = await import("./key-roots");
        for (const kind of ["enc", "sig"] as const) {
            const root = rootPrivate(k.p, CHAIN, "bob", kind);
            expect(said).not.toContain(hex(root.key));
            expect(said).not.toContain(hex(appPrivate(root, appNumber("notes"))));
        }
    });
});

describe("WHEN IT GOES: the dock's grant, and P with it", () => {
    const roots = { op: "ks/roots", account: "bob" };
    /** Something asked of the frame that has nothing to do with the account. */
    const other = { op: "ks/held", app: "notes" };

    it("SIGNED OUT in this place: the grant is deleted at once (enter/kept.ts `dropGrant`, which the vault's sign-out calls), and nothing is answered", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place, key } = await placed(k, "home", true);
        chainSays = { active: key };
        expect(await asked(roots)).toHaveProperty("enc");
        await (await import("./enter/kept")).dropGrant("bob");
        expect(grantRow(place)).toBeUndefined();
        await expect(asked(roots)).rejects.toMatchObject(apart);
    });
    it("THE DOCK WAS LOGGED OUT under whose pages the frame is (`ks/left`, asked by Supervisor's frame for the app's own Log out): the grant with P is deleted at once; a grant without P, and another app's, stay", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place, key } = await placed(k, "home", true);
        chainSays = { active: key };
        expect(await asked({ op: "ks/left", app: "notes" })).toEqual({ dropped: 0 });
        expect(grantRow(place)).toBeDefined();
        expect(await asked({ op: "ks/left", app: "home" })).toEqual({ dropped: 1 });
        expect(grantRow(place)).toBeUndefined();
        await expect(asked(roots)).rejects.toMatchObject(apart);
        const plain = await placed(k, "notes", false);
        expect(await asked({ op: "ks/left", app: "notes" })).toEqual({ dropped: 0 });
        expect(grantRow(plain.place)).toBeDefined();
        // An app's plugin cannot ask it, and what is asked for is an app's name.
        await expect(answer("notes", "bob", { op: "ks/left", app: "home" } as never, { bob: 3 })).rejects.toMatchObject({ code: "invalid-input" });
        await expect(asked({ op: "ks/left", app: "Not An App" })).rejects.toMatchObject({ code: "invalid-input" });
    });
    describe("THE PERSON SIGNED OUT OF THE DOCK as an account (`ks/left` with `account`)", () => {
        const DIGEST = "11".repeat(32);
        const sign = async (key: PrivateKey, epochs: Record<string, number>) => asked({ op: "ks/sign", digest: DIGEST, publicKey: hex((await import("./keystore-codec")).publicSpki(key)) }, epochs);
        it("in the vault's own storage: that account's kept signing key goes, and signs nothing; ANOTHER ACCOUNT'S STAYS and signs", async () => {
            browser().use();
            await load(true);
            const keystore = await import("./keystore");
            const [bob, carol] = [signing(), signing()];
            await keystore.keepAccountKey("bob", bob, 3);
            await keystore.keepAccountKey("carol", carol, 3);
            expect(await sign(bob, { bob: 3, carol: 3 })).toHaveProperty("signature");
            expect(await asked({ op: "ks/left", app: "home", account: "bob" })).toEqual({ dropped: 0, forgot: "bob" });
            expect(await keystore.keepsAccountKey("bob", { bob: 3 })).toBe(false);
            await expect(sign(bob, { bob: 4, carol: 3 })).rejects.toMatchObject({ code: "no-key" });
            expect(await keystore.keepsAccountKey("carol", { carol: 3 })).toBe(true);
            expect(await sign(carol, { bob: 4, carol: 3 })).toHaveProperty("signature");
        });
        it("ANOTHER APP'S Log out forgets nothing, whoever it names; nor does the dock's that names nobody", async () => {
            browser().use();
            await load(true);
            const keystore = await import("./keystore");
            await keystore.keepAccountKey("bob", signing(), 3);
            expect(await asked({ op: "ks/left", app: "notes", account: "bob" })).toEqual({ dropped: 0 });
            expect(await asked({ op: "ks/left", app: "home" })).toEqual({ dropped: 0 });
            expect(await keystore.keepsAccountKey("bob", { bob: 3 })).toBe(true);
            await expect(asked({ op: "ks/left", app: "home", account: "Not A Name" })).rejects.toMatchObject({ code: "invalid-input" });
            expect(await keystore.keepsAccountKey("bob", { bob: 3 })).toBe(true);
        });
        it("under the dock's pages, in storage kept apart: the account's grant goes whether or not it carries P; another account's stays", async () => {
            const k = passkey(0x2a, "bob");
            at(T0 + 60);
            const plain = await placed(k, "home", false);
            expect(await asked({ op: "ks/left", app: "home", account: "bob" })).toEqual({ dropped: 0, forgot: "bob" });
            expect(grantRow(plain.place)).toBeUndefined();
            const other = await placed(passkey(0x2b, "carol"), "home", true, "carol");
            expect(await asked({ op: "ks/left", app: "home", account: "bob" }, { bob: 4, carol: 3 })).toEqual({ dropped: 1, forgot: "bob" });
            // (The dock's Log out takes every grant with a vault secret, as before; one without it is another account's to keep.)
            expect(grantRow(other.place, "carol")).toBeUndefined();
            const kept = await placed(passkey(0x2b, "carol"), "home", false, "carol");
            expect(await asked({ op: "ks/left", app: "home", account: "bob" }, { bob: 4, carol: 3 })).toEqual({ dropped: 0, forgot: "bob" });
            expect(grantRow(kept.place, "carol")).toBeDefined();
        });
        it("THE DOCK'S Log out THAT NAMES WHAT IS NO ACCOUNT'S NAME, under the dock's pages in storage kept apart: it is refused, and it is done as the dock's Log out that names nobody: a grant that carries P is gone, one without it stays", async () => {
            at(T0 + 60);
            const request = { op: "ks/left", app: "home", account: "Not A Name" };
            const withP = await placed(passkey(0x2b, "carol"), "home", true, "carol");
            await expect(asked(request, { carol: 3 })).rejects.toMatchObject({ code: "invalid-input" });
            expect(grantRow(withP.place, "carol")).toBeUndefined();
            const plain = await placed(passkey(0x2b, "carol"), "home", false, "carol");
            await expect(asked(request, { carol: 3 })).rejects.toMatchObject({ code: "invalid-input" });
            expect(grantRow(plain.place, "carol")).toBeDefined();
        });
        it("A COPY OF THE SIGNING KEY KEPT APART (under the sign-in page, where the page that signed out could not reach) signs nothing once the account's epoch has moved, or cannot be read: it is deleted; another account's, and a key kept without an epoch, sign as before", async () => {
            browser().use();
            await load(false);
            const keystore = await import("./keystore");
            const [bob, carol, old] = [signing(), signing(), signing()];
            await keystore.keepAccountKey("bob", bob, 3, true);
            await keystore.keepAccountKey("carol", carol, 3, true);
            await keystore.keepAccountKey("dave", old, undefined, true);
            expect(await sign(bob, { bob: 3, carol: 3 })).toHaveProperty("signature");
            await expect(sign(bob, { bob: 4, carol: 3 })).rejects.toMatchObject({ code: "no-key" });
            expect(await keystore.keepsAccountKey("bob", { bob: 3 })).toBe(false);
            // (Deleted, not skipped: the old number does not bring it back.)
            await expect(sign(bob, { bob: 3, carol: 3 })).rejects.toMatchObject({ code: "no-key" });
            expect(await sign(carol, { bob: 4, carol: 3 })).toHaveProperty("signature");
            await expect(sign(carol, { bob: 4 })).rejects.toMatchObject({ code: "no-key" });
            expect(await sign(old, {})).toHaveProperty("signature");
        });
        // AN ACCOUNT'S NAME IS WHAT THE ONE SHARED RULE SAYS (shared-ui account-form.ts), and it may begin with a digit.
        // `ks/left` asked an APP's name of the account, and the frame's page had a pattern of its own: both wanted a
        // leading letter, so the sign-out of an account named otherwise was refused, its key kept and no epoch raised.
        /** Names an account may have, and how each is stored: readable, or hashed (its code does not fit the number). */
        const NAMES = [
            ["begins with a digit, readable", "1alice", false],
            ["begins with a digit, stored hashed", "4zyzx-quartz-vortex-9917", true],
            ["begins with a letter, readable", "alice", false],
            ["begins with a letter, stored hashed", "zzyzx-quartz-vortex-9917", true],
        ] as const;
        it("the names are what they are said to be: each is an account's, a readable one is the text of its own number, a hashed one is not", () => {
            for (const [kind, name, hashed] of NAMES) {
                expect(accountNumber(name), kind).not.toBe(0n);
                expect(accountName(accountNumber(name)) !== name, kind).toBe(hashed);
            }
        });
        for (const [kind, name] of NAMES) {
            it(`AN ACCOUNT WHOSE NAME ${kind}: the vault says it forgot THAT account, its kept signing key is gone and signs nothing, and the frame's page takes the request for the person's sign-out (its epoch is raised); another account's key stays`, async () => {
                browser().use();
                await load(true);
                const keystore = await import("./keystore");
                const [theirs, carol] = [signing(), signing()];
                await keystore.keepAccountKey(name, theirs, 3);
                await keystore.keepAccountKey("carol", carol, 3);
                expect(await sign(theirs, { [name]: 3, carol: 3 })).toHaveProperty("signature");
                const request = { op: "ks/left", app: "home", account: name };
                expect((await import("./enter/dock")).leftDockAs(request)).toBe(true);
                expect(await asked(request, { [name]: 4, carol: 3 })).toEqual({ dropped: 0, forgot: name });
                expect(await keystore.keepsAccountKey(name, { [name]: 3 })).toBe(false);
                await expect(sign(theirs, { [name]: 4, carol: 3 })).rejects.toMatchObject({ code: "no-key" });
                expect(await keystore.keepsAccountKey("carol", { carol: 3 })).toBe(true);
                expect(await sign(carol, { [name]: 4, carol: 3 })).toHaveProperty("signature");
            });
            it(`${kind}, under the dock's pages in storage kept apart: that account's grant goes; another account's stays`, async () => {
                at(T0 + 60);
                const theirs = await placed(passkey(0x2a, name), "home", false, name);
                expect(grantRow(theirs.place, name)).toBeDefined();
                expect(await asked({ op: "ks/left", app: "home", account: name }, { [name]: 4, carol: 3 })).toEqual({ dropped: 0, forgot: name });
                expect(grantRow(theirs.place, name)).toBeUndefined();
                const other = await placed(passkey(0x2b, "carol"), "home", false, "carol");
                expect(await asked({ op: "ks/left", app: "home", account: name }, { [name]: 4, carol: 3 })).toEqual({ dropped: 0, forgot: name });
                expect(grantRow(other.place, "carol")).toBeDefined();
            });
        }
        it("WHAT THE SHARED RULE SAYS IS NO ACCOUNT'S NAME is refused by both, and nothing is forgotten: a hyphen first, last or doubled, a capital, too long, the text of a number, a subaccount", async () => {
            browser().use();
            await load(true);
            const keystore = await import("./keystore");
            await keystore.keepAccountKey("bob", signing(), 3);
            const { leftDockAs } = await import("./enter/dock");
            for (const bad of ["", "Not A Name", "Alice", "a--b", "-a", "a-", "1-", "a".repeat(25), "#ng3ytczr2iiaa", "a.b", "alice+1"]) {
                expect(leftDockAs({ op: "ks/left", app: "home", account: bad }), bad).toBe(false);
                await expect(asked({ op: "ks/left", app: "home", account: bad }), bad).rejects.toMatchObject({ code: "invalid-input" });
            }
            expect(await keystore.keepsAccountKey("bob", { bob: 3 })).toBe(true);
        });
        it("AN ACCOUNT NAMED AS THE SUPERVISOR'S OR THE VAULT'S OWN HOST IS AN ACCOUNT LIKE ANY OTHER HERE: those two names are refused for an APP's slot (transit.ts `isAppName`), which the account that leaves the dock is not", async () => {
            browser().use();
            await load(true);
            const keystore = await import("./keystore");
            const { leftDockAs } = await import("./enter/dock");
            for (const name of ["supervisor", "vault"]) {
                await keystore.keepAccountKey(name, signing(), 3);
                expect(leftDockAs({ op: "ks/left", app: "home", account: name }), name).toBe(true);
                expect(await asked({ op: "ks/left", app: "home", account: name }, { [name]: 4 }), name).toEqual({ dropped: 0, forgot: name });
                expect(await keystore.keepsAccountKey(name, { [name]: 3 }), name).toBe(false);
            }
            // (As an APP they are refused as before: nobody logs out of the supervisor's or the vault's own slot.)
            for (const app of ["supervisor", "vault"]) await expect(asked({ op: "ks/left", app }), app).rejects.toMatchObject({ code: "invalid-input" });
        });
        // (THAT THE FRAME'S PAGE RAISES THE EPOCH BEFORE ITS WORKER IS TOLD, after it has held the request to the app
        // at the top, and that it takes `ks/left` only for that app: frame.test.ts, which runs the frame's door.)
        it("WHICH REQUEST makes the frame's page raise an account's epoch (enter/dock.ts `leftDockAs`): only the dock's Log out that names an account", async () => {
            const { leftDockAs } = await import("./enter/dock");
            expect(leftDockAs({ op: "ks/left", app: "home", account: "bob" })).toBe(true);
            expect(leftDockAs({ op: "ks/left", app: "home" })).toBe(false);
            expect(leftDockAs({ op: "ks/left", app: "notes", account: "bob" })).toBe(false);
            expect(leftDockAs({ op: "ks/held", app: "home", account: "bob" })).toBe(false);
            expect(leftDockAs({ op: "ks/left", app: "home", account: "Bob!" })).toBe(false);
            expect(leftDockAs(undefined)).toBe(false);
        });
    });
    it("THE SIGN-IN PAGE'S SIGN-OUT, told to the frame that keeps the grant (passkey/ops.ts `pk/forget-account`): the grant is deleted at once and the account's epoch is raised, both", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place } = await placed(k, "home", true);
        // (The host's cookies: the jar the vault's tests share, browser.testkit.ts.)
        vi.stubGlobal("document", fakeJar().document());
        const epoch = await import("./enter/epoch");
        const before = epoch.presentEpoch("bob");
        expect(grantRow(place)).toBeDefined();
        await (await import("./passkey/ops")).passkeyOp({ op: "pk/forget-account", account: "bob" });
        expect(grantRow(place)).toBeUndefined();
        expect(epoch.epochs().bob).toBe(before + 1);
    });
    it("SIGNED OUT ELSEWHERE in this browser (the account's epoch moved on): nothing is answered, and the grant is deleted by the next thing asked of the frame, whatever it is", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place, key } = await placed(k, "home", true);
        chainSays = { active: key };
        expect(await asked(roots, { bob: 3 })).toHaveProperty("enc");
        // Something else is asked, with the epoch as it is now: the grant is gone.
        await asked(other, { bob: 4 });
        expect(grantRow(place)).toBeUndefined();
        await expect(asked(roots, { bob: 4 })).rejects.toMatchObject(apart);
        // An epoch that cannot be read counts as moved on.
        const again = await placed(k, "home", true);
        chainSays = { active: again.key };
        await expect(asked(roots, {})).rejects.toMatchObject(apart);
        expect(grantRow(again.place)).toBeUndefined();
    });
    it("THE ACCOUNT'S EPOCH IS UNDER THE ONE THE GRANT WAS MADE AT (the epoch's cookie went and the epoch was begun anew under it; or the cookie is of an older state than this storage): nothing is answered and the grant is deleted, as where the epoch moved on. A grant stands only at the very epoch it was made at (enter/kept.ts `usable`), and there it is answered from", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place, key } = await placed(k, "home", true);
        chainSays = { active: key };
        const atItsEpoch = Object.keys((await asked(roots, { bob: 3 })) as object).includes("enc");
        const under = await asked(roots, { bob: 2 }).then(
            () => "answered",
            (e: unknown) => (e as { code?: unknown }).code,
        );
        expect({ atItsEpoch, under, kept: grantRow(place) !== undefined }).toEqual({ atItsEpoch: true, under: "not-here", kept: false });
    });
    it("A GRANT'S RECORD THAT SAYS NO EPOCH, WHILE THE ACCOUNT'S EPOCH CANNOT BE READ: nothing is answered and the grant is deleted. None is no epoch a grant stands at (enter/kept.ts `usable`). THE RECORD IS WRITTEN BY HAND HERE: a grant is always kept with the epoch it was made at (`keepGrant`), and the one placed says 3 until its epoch is taken out of it", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place, key } = await placed(k, "home", true);
        chainSays = { active: key };
        const id = `grant:${hex(CHAIN)}:bob`;
        const { epoch: keptAt, ...noEpoch } = place.rows.get(id) as { epoch: number };
        place.rows.set(id, noEpoch);
        const unread = await asked(roots, {}).then(
            () => "answered",
            (e: unknown) => (e as { code?: unknown }).code,
        );
        expect({ keptAt, unread, kept: grantRow(place) !== undefined }).toEqual({ keptAt: 3, unread: "not-here", kept: false });
    });
    it("and by a frame of the vault's as it starts under the page (`dropFallenApart`), with nothing asked: a grant that still stands is left; in the vault's own storage nothing is looked at", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place } = await placed(k, "home", true);
        const { dropFallenApart } = await import("./enter/kept");
        await dropFallenApart({ bob: 3 });
        expect(grantRow(place)).toBeDefined();
        await dropFallenApart({ bob: 4 });
        expect(grantRow(place)).toBeUndefined();
        // Where the vault's own mark is seen, this is the vault's own storage: whatever is there is not this function's to delete.
        const own = await placed(k, "home", true);
        // (The mark the vault's own page leaves, store.ts `markOwnPage`: a frame never writes it, so it is put as that page would.)
        await store.putRecord({ id: "own-page", at: 1 });
        await (await import("./enter/kept")).dropFallenApart({ bob: 4 });
        expect(grantRow(own.place)).toBeDefined();
    });
    it("the vault's frame says the epochs to its worker as it starts, and the worker sweeps then (frame.ts, worker.ts)", async () => {
        const { readFileSync } = await import("node:fs");
        expect(readFileSync(new URL("./frame.ts", import.meta.url), "utf8")).toMatch(/core\.postMessage\(\{ place: here\(\), epochs: epochs\(\) \}\)/);
        const worker = readFileSync(new URL("./worker.ts", import.meta.url), "utf8");
        expect(worker.slice(worker.indexOf('if ("place" in event.data)'))).toMatch(/setPlace\(event\.data\.place\);\s+void dropFallenApart\(event\.data\.epochs \?\? \{\}\)/);
    });
    it("SIGNED OUT BY ANOTHER DEVICE (the chain names another signing key for the account): nothing is answered and the grant is deleted", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place, key } = await placed(k, "home", true);
        chainSays = { active: key };
        expect(await asked(roots)).toHaveProperty("enc");
        expect(grantRow(place)).toBeDefined();
        // The key is replaced on another device. The chain's word is asked again after a minute: until then the frame goes by what it read.
        chainSays = { active: signing() };
        at(T0 + 60 + 59);
        expect(await asked(roots)).toHaveProperty("enc");
        expect(chainAsked).toBe(1);
        at(T0 + 60 + 61);
        for (const ask of asks("bob").slice(0, 1)) await expect(asked(ask)).rejects.toMatchObject(apart);
        expect(chainAsked).toBe(2);
        expect(grantRow(place)).toBeUndefined();
        // And a frame that starts after the replacement never answers from it.
        const late = await placed(k, "home", true);
        chainSays = { active: signing() };
        for (const ask of asks("bob")) await expect(asked(ask), String(ask.op)).rejects.toMatchObject(apart);
        expect(grantRow(late.place)).toBeUndefined();
    });
    it("an account the chain no longer has is answered nothing, and the grant is deleted", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place } = await placed(k, "home", true);
        chainSays = "no such account";
        await expect(asked(roots)).rejects.toMatchObject(apart);
        expect(grantRow(place)).toBeUndefined();
    });
    it("WHERE THE CHAIN CANNOT BE ASKED nothing is answered from the grant (it is not taken on trust), and the grant stays for when it can", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        for (const failure of ["unreachable", "refused", "failed"] as const) {
            const { place, key } = await placed(k, "home", true);
            chainSays = failure;
            for (const ask of asks("bob")) await expect(asked(ask), String(ask.op)).rejects.toMatchObject(apart);
            expect(grantRow(place)).toBeDefined();
            chainSays = { active: key };
            expect(await asked(roots)).toHaveProperty("enc");
        }
    });
    it("ITS TIME IS UP 30 days after it was made: answered to the last second, then nothing, and the grant is deleted by the next thing asked, whatever it is", async () => {
        const k = passkey(0x2a, "bob");
        const { PORTABLE_STANDS_S } = await import("./enter/kept");
        expect(PORTABLE_STANDS_S).toBe(30 * DAY);
        at(T0 + 30 * DAY - 1);
        const { place, key } = await placed(k, "home", true);
        chainSays = { active: key };
        expect(await asked(roots)).toHaveProperty("enc");
        at(T0 + 30 * DAY);
        await expect(asked(roots)).rejects.toMatchObject(apart);
        expect(grantRow(place)).toBeUndefined();
        // Deleted by another question too, and it no longer signs for the account either: the visitor is taken to where a new one is placed.
        const again = await placed(k, "home", true);
        chainSays = { active: again.key };
        expect(await asked(other)).toMatchObject({ partition: true });
        expect(grantRow(again.place)).toBeUndefined();
    });
    it("a grant WITHOUT P does not go by age: an app's grant stands as it did", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 400 * DAY);
        const { place } = await placed(k, "notes", false);
        expect(await asked({ op: "ks/held", app: "notes" })).toMatchObject({ partition: true, accounts: ["bob"] });
        expect(grantRow(place)).toBeDefined();
    });
    it("what is kept of P there is not its bytes: the grant is kept encrypted under a key the browser will not export", async () => {
        const k = passkey(0x2a, "bob");
        at(T0 + 60);
        const { place } = await placed(k, "home", true);
        const row = grantRow(place) as { key: CryptoKey; data: Uint8Array; until: number };
        expect(row.key.extractable).toBe(false);
        expect(hex(row.data)).not.toContain(hex(k.p));
        expect(row.until).toBe(T0 + 30 * DAY);
    });
});
