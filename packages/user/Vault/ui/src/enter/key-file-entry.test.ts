// @vitest-environment node
// AN ACCOUNT SIGNED IN FROM A KEY FILE IS ENTERED WITHOUT A PASSKEY BEING JUDGED (page.ts `ownCopy`): nothing of a
// passkey is judged, adopted or kept for it on the vault's page on the way into an app.
//
// Such an account has no passkey and no vault; the sign-in page says so in the address (`keyfile=1`). Where this
// browser keeps no vault of the account, the page then leaves at once for the sign-in page with its mark alone,
// WHATEVER ELSE THE ADDRESS CARRIES: also where it carries the handle of what a passkey unlocked a moment ago (`pk`:
// the visitor's own passkey, used for the sign-in page's session). No screen is shown, no vault is made, no key is
// kept, and a key that was brought in for the account and is kept here stays as it is.
//
// The word alone decides nothing more than that: a vault of the account kept here keeps the page on the passkey's
// road, and an address without the word is every other account's.
//
// THE PAGE ITSELF IS RUN (as ./page.test.ts runs it): page.ts and its own modules, over the stand-in for the
// browser's database and the cookie jar that the vault's tests share, a played document, the node's answer for the
// chain's id, and the account's record as the page's one reader of it ends (../cli-login/chain-record.ts `readRecord`,
// stood in for here, as ./page.test.ts does). The address carries a request of the app's frame and is a round
// nobody pressed for (`quiet`), back from the passkey page (`tried`), so that every row ends with nothing left to
// wait for, whichever way the page goes: it leaves, or it stands on a screen.
import { bytesToHex, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "../browser.testkit";
import { accountNumber } from "../derive";
import { activeSecret, exportedKeyPem, ownerSecret, publicKeyHex, rootOfSeed, seedOf, vaultSecretOf, vaultWrapKey } from "../passkey/account-keys";
import { userIdFor } from "../passkey/labels";
import type { VaultRecord } from "../store";
import { openVault } from "../vault.testkit";
import { encodeRequest, newRequestKey } from "./transport";

const CHAIN = new Uint8Array(32).fill(7);
const ID = `${bytesToHex(CHAIN)}:alice`;
const HERE = "https://vault.net.example";
/** The sign-in page the visit came from, and goes back to. */
const SIGN_IN = "https://supervisor.net.example/sign-in.html";
const N = accountNumber("alice");
/** What a passkey makes from: one that makes alice's keys, and the visitor's own, which makes none of hers. */
const HERS = 0x2a;
const VISITORS = 0x2b;
const rootOf = (secret: number) => rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(secret)));

/** An element of the page, as far as the page's script uses one. */
interface Played {
    textContent: string;
    hidden: boolean;
    disabled: boolean;
    onclick?: () => void;
}

/**
 * How the read of alice's record ends: the node cannot be reached; it refuses the read, not knowing this browser; the
 * chain has no such account; or her two keys.
 */
type Chain = "not reachable" | "refused" | "no such account" | { owner: string; active: string };
/** Alice's record as the chain has it: her keys are those the passkey `HERS` makes. */
const HER_KEYS: Chain = { owner: publicKeyHex(ownerSecret(CHAIN, rootOf(HERS), N, 0n)), active: publicKeyHex(activeSecret(CHAIN, rootOf(HERS), N, 0n, 0n)) };
/** The numbers of her keys, as the sign-in page read them and put them in the address. */
const NUMBERS = { owner: "0", active: "0" };

/** Everything this browser keeps for the vault's origin, as its storage keeps it. */
let rows: Map<string, unknown>;
let elements: Map<string, Played>;
/** Where the page sent the visit, in turn. */
let went: string[];
let chain: Chain;

vi.mock("../cli-login/chain-record", async (original) => {
    const real = await original<typeof import("../cli-login/chain-record")>();
    const readRecord: typeof real.readRecord = async () => {
        if (chain === "not reachable") throw new Error("the account could not be read");
        if (chain === "refused") throw new real.NotSignedIn();
        if (chain === "no such account") return undefined;
        return { state: "normal", owner: { key: chain.owner, seq: 0n }, active: { key: chain.active, seq: 0n } };
    };
    return { ...real, readRecord };
});

beforeEach(() => {
    vi.resetModules();
    rows = new Map();
    elements = new Map();
    went = [];
    chain = "not reachable";
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(rows));
    const kept = new Map<string, string>();
    // (The vault's own storage: its window is the top one.)
    const window: Record<string, unknown> = {
        sessionStorage: { setItem: (name: string, value: string) => void kept.set(name, value), getItem: (name: string) => kept.get(name) ?? null, removeItem: (name: string) => void kept.delete(name) },
    };
    window.top = window;
    vi.stubGlobal("window", window);
    vi.stubGlobal(
        "document",
        Object.assign(fakeJar().document(), {
            title: "",
            getElementById: (id: string) => elements.get(id) ?? elements.set(id, { textContent: "", hidden: false, disabled: false }).get(id),
        }),
    );
    vi.stubGlobal("fetch", async (url: string) => {
        if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(CHAIN)));
        return new Response("", { status: 404 });
    });
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const record = () => rows.get(ID) as VaultRecord | undefined;
/** What this browser keeps of alice: her vault's record and every signing key kept here, each as it lies. */
const ofAlice = () => [...rows].filter(([id]) => id === ID || id.startsWith("key:"));

/**
 * What a passkey unlocked is held for this page, as the passkey page leaves it: the handle the address carries
 * (`pk`). `secret`: what the passkey makes from. `saysAlice`: the passkey was made under her name.
 */
const heldFrom = async (secret: number, saysAlice = false) => {
    const passkeys = await import("../passkey/passkey");
    const { holdAndDescribe } = await import("../passkey/ops");
    const says = saysAlice ? { userId: userIdFor("alice", bytesToHex(CHAIN), true) } : {};
    return (await holdAndDescribe(await passkeys.unlockWith({ credentialId: new Uint8Array(16).fill(secret), secret: new Uint8Array(32).fill(secret), secretIs: "answer", ...says }))).handle;
};
/** A key brought in for alice from a key file is kept in this storage, as the vault keeps one it is handed with her name: no vault of hers beside it. */
const keyBroughtIn = async () => {
    const ops = await import("../passkey/ops");
    await ops.passkeyOp({ op: "pk/keep-brought", account: "alice", privateKey: exportedKeyPem(randomBytes(32)) });
    // (It IS kept, and no vault with it: what the row that begins here leans on.)
    expect([ofAlice().length, record()]).toEqual([1, undefined]);
};
/** Alice's own vault in this storage, made by what the passkey `HERS` makes for her (as one is made for a passkey that was found to be hers by the key the chain names) and open, and no signing key of hers beside it. */
const ownVault = async () => {
    const session = await import("../session");
    const store = await import("../store");
    const { presentEpoch } = await import("./epoch");
    const root = rootOf(HERS);
    await openVault(session, store, "alice", vaultWrapKey(CHAIN, root, N), new Uint8Array(16).fill(HERS), { derived: vaultSecretOf(CHAIN, root, N), stamp: presentEpoch("alice"), foundOwn: true });
    // (Her vault IS here, and carries no mark: what the row that begins here leans on.)
    expect([record() !== undefined, record()?.provisional]).toEqual([true, undefined]);
};

const text = (id: string) => elements.get(id)?.textContent ?? "";
/** The words of an element that is on the screen; none where it is hidden. */
const shown = (id: string) => (elements.get(id)?.hidden === false ? text(id) : "");

/**
 * The page is opened for alice on the way into the app `notes`, and runs until it has left or stands on a screen.
 * `more`: what else the address carries (`keyfile`; what a passkey unlocked, held: `pk`; the numbers of her keys).
 */
const visited = async (more: Record<string, string> = {}) => {
    const request = await newRequestKey();
    const search = `?${new URLSearchParams({ account: "alice", app: "notes", return: SIGN_IN, enter: encodeRequest({ publicHalf: request.publicHalf, nonce: request.nonce, shared: false }), tried: "1", quiet: "1", ...more })}`;
    vi.stubGlobal("location", {
        protocol: "https:",
        host: "vault.net.example",
        hostname: "vault.net.example",
        origin: HERE,
        pathname: "/grant.html",
        search,
        href: `${HERE}/grant.html${search}`,
        replace: (to: string) => void went.push(to),
        reload: () => void went.push("the page again"),
    });
    vi.resetModules();
    await import("./page");
    await vi.waitFor(() => expect(went.length > 0 || !["", "One moment"].includes(text("title")), `the page says "${text("title")}: ${text("lede")}"`).toBe(true), { timeout: 5000, interval: 5 });
};
/** What a person is shown, and where the visit was sent. */
const seen = () => ({ title: text("title"), lede: text("lede"), act: shown("act"), went });

/** ENTERED AS A KEY-FILE ACCOUNT: the page showed no screen of its own and left once, with its mark alone. */
const ENTERED = { title: "One moment", lede: "Checking this browser's vault.", act: "", went: [`${SIGN_IN}?vg=1`] };
/** THE PASSKEY'S ROAD, with the vault's secret in hand for the app: the page puts its question for the app, and leaves the round nobody pressed for. */
const IN_HAND = {
    title: "Let notes.net.example use alice?",
    lede: "Pages of notes.net.example will be able to sign as alice on this device, until you sign out. notes.net.example has not been given this on this device before.",
    act: "",
    went: [`${SIGN_IN}?vg=1&vg_error=quiet`],
};

describe("`keyfile=1`, NO VAULT OF THE ACCOUNT HERE, AND THE ADDRESS CARRIES WHAT A PASSKEY UNLOCKED: the account is entered without the passkey being judged", () => {
    it.each<[string, Chain, Record<string, string>]>([
        ["THE CHAIN NAMES KEYS THAT THIS PASSKEY DOES NOT MAKE", HER_KEYS, NUMBERS],
        ["THE CHAIN HAS NO SUCH ACCOUNT", "no such account", {}],
        ["THE CHAIN CANNOT BE REACHED", "not reachable", NUMBERS],
        ["THE NODE REFUSES THE READ", "refused", NUMBERS],
    ])("%s: the page shows no screen of its own and leaves once with its mark alone", async (_what, answers, numbers) => {
        chain = answers;
        await visited({ keyfile: "1", pk: await heldFrom(VISITORS), ...numbers });
        expect(seen()).toEqual(ENTERED);
    });

    it("THE CHAIN CANNOT BE REACHED, the address carries the numbers of her keys, and the passkey was made under her name: no vault is made and no key is kept, and the page leaves once with its mark alone", async () => {
        chain = "not reachable";
        await visited({ keyfile: "1", pk: await heldFrom(VISITORS, true), ...NUMBERS });
        expect({ seen: seen(), kept: ofAlice() }).toEqual({ seen: ENTERED, kept: [] });
    });

    it("A KEY BROUGHT IN FOR ALICE IS KEPT HERE, and the chain was read: the page leaves once with its mark alone, and the key is as it was", async () => {
        await keyBroughtIn();
        const before = structuredClone(ofAlice());
        chain = HER_KEYS;
        await visited({ keyfile: "1", pk: await heldFrom(VISITORS), ...NUMBERS });
        // (Byte for byte: `toStrictEqual` looks into what a row keeps sealed.)
        expect({ seen: seen(), kept: ofAlice() }).toStrictEqual({ seen: ENTERED, kept: before });
    });
});

describe("`keyfile=1`, no vault of the account here, and NO PASSKEY WAS USED", () => {
    it("the page leaves once with its mark alone", async () => {
        await visited({ keyfile: "1" });
        expect(seen()).toEqual(ENTERED);
    });
});

describe("THE WORD ALONE DECIDES NOTHING MORE", () => {
    it("`keyfile=1` AND A VAULT OF ALICE'S HERE, the address carrying what the passkey that made it unlocked, the chain naming her keys: the passkey's road, and the page comes to its question for the app", async () => {
        await ownVault();
        chain = HER_KEYS;
        await visited({ keyfile: "1", pk: await heldFrom(HERS) });
        expect(seen()).toEqual(IN_HAND);
    });

    it.each<[string, Record<string, string>]>([
        ["NO `keyfile`", {}],
        ["`keyfile=0`", { keyfile: "0" }],
    ])("%s, no vault of alice's here, the address carrying what a passkey unlocked that makes the keys the chain names: her vault is made here, and the page comes to its question for the app", async (_what, word) => {
        chain = HER_KEYS;
        await visited({ ...word, pk: await heldFrom(HERS) });
        expect({ seen: seen(), vault: record() !== undefined }).toEqual({ seen: IN_HAND, vault: true });
    });
});
