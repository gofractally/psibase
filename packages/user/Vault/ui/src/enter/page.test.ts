// @vitest-environment node
// THE VAULT'S PAGE ON THE WAY INTO AN APP TAKES A VAULT'S SECRET IN HAND FOR THE APP ONLY OF A VAULT THAT IS THE
// ACCOUNT'S OWN (page.ts `ownCopy`), where the vault and a signing key of the account are kept here and no passkey is
// used in the visit.
//
// A vault that carries the mark of a new account's making (store.ts `VaultRecord.provisional`) is nobody's yet. The
// page takes its secret in hand only together with the mark going, which it does here only where the chain's record
// of the account was read and names the key kept beside the vault. Where the record cannot be read the page says so
// at once and asks for no passkey: none can take the mark off while the chain is not read. Where the chain has no
// such account, or names another key, or the vault's count moved before the mark could go, the page goes on as
// where no key of the account stands here.
//
// AND WHERE A PASSKEY IS AT HAND OF WHICH THE VAULT KEPT HERE TAKES NOTHING, what the page says goes by what the chain
// said of the account (../opened-with-words.ts `enterNotOpened`): its record unread, read with the account's keys, or
// read with no key record for the name. The last rows.
//
// THE PAGE ITSELF IS RUN: page.ts and its own modules, over the stand-in for the browser's database that the vault's
// tests share (browser.testkit.ts), a played document (an element for every id that is asked for), and the node's
// answers for the chain's id and for the account's record.
//
// WHAT SHOWS THAT THE PAGE HAS THE SECRET IN HAND FOR THE APP. The address carries a request of the app's frame, so
// the page comes to its question for the app only with the secret in hand. It is a round nobody pressed for
// (`quiet`), back from the passkey page with nothing (`tried`): with the secret in hand the page puts its question
// and leaves, nothing asked and nothing made; without it, it says the passkey is needed. Every row ends on a screen
// with nothing left to wait for.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "../browser.testkit";
import { accountNumber } from "../derive";
import { activeSecret, ownerSecret, publicKeyHex, rootFrom, vaultSecretOf, vaultWrapKey } from "../passkey/account-keys";
import type { VaultRecord } from "../store";
import { type OpenedHow, openVault } from "../vault.testkit";
import { encodeRequest, newRequestKey } from "./transport";

const CHAIN = new Uint8Array(32).fill(7);
const ID = `${bytesToHex(CHAIN)}:alice`;
const HERE = "https://vault.net.example";
/** The sign-in page the visit came from, and goes back to. */
const SIGN_IN = "https://supervisor.net.example/sign-in.html";
const N = accountNumber("alice");
/** What a passkey makes from: the one the vault here was made with, and another. */
const MADE_WITH = 0x2a;
const ANOTHER = 0x2b;
const rootOf = (secret: number) => rootFrom(CHAIN, new Uint8Array(64).fill(secret));

/** An element of the page, as far as the page's script uses one. */
interface Played {
    textContent: string;
    hidden: boolean;
    disabled: boolean;
    onclick?: () => void;
}

/**
 * What the node answers of alice's record: it cannot be read (the node fails); the node refuses the read, not knowing
 * this browser; the chain has no such account; or her two keys.
 */
type Chain = "unread" | "refused" | "no such account" | { owner: string; active: string };
/** Alice's record as the chain has it where her keys are those the passkey `secret` makes. */
const naming = (secret: number): Chain => ({ owner: publicKeyHex(ownerSecret(CHAIN, rootOf(secret), N, 0n)), active: publicKeyHex(activeSecret(CHAIN, rootOf(secret), N, 0n, 0n)) });

/** Everything this browser keeps for the vault's origin, as its storage keeps it. */
let rows: Map<string, unknown>;
/** Told the id of each row as it is about to be read. */
let reads: ((id: string) => void) | undefined;
let elements: Map<string, Played>;
/** Where the page sent the visit, in turn. */
let went: string[];
let chain: Chain;
/** How often the node was asked for alice's record. */
let chainAsked: number;

beforeEach(() => {
    vi.resetModules();
    rows = new Map();
    reads = undefined;
    elements = new Map();
    went = [];
    chain = "unread";
    chainAsked = 0;
    vi.stubGlobal(
        "indexedDB",
        fakeIndexedDBOver(rows, (id) => reads?.(id)),
    );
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
        if (url !== "/proxy/auth-sig/graphql") return new Response("", { status: 404 });
        ++chainAsked;
        if (chain === "unread") return new Response("", { status: 503 });
        if (chain === "refused") return new Response("", { status: 401 });
        const account = chain === "no such account" ? null : { state: "Normal", owner: { key: chain.owner, seq: "0" }, active: { key: chain.active, seq: "0" } };
        return new Response(JSON.stringify({ data: { account } }));
    });
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const record = () => rows.get(ID) as VaultRecord | undefined;
/**
 * WHAT A VISIT THAT MADE A VAULT LEAVES HERE (passkey/page.ts): alice's vault, made as `how` says by what the passkey
 * makes for her, open, and beside it the signing key that passkey makes, both held to her present epoch.
 */
const made = async (how: OpenedHow, withKey = true) => {
    const session = await import("../session");
    const store = await import("../store");
    const { keepAccountKey } = await import("../keystore");
    const { presentEpoch } = await import("./epoch");
    const root = rootOf(MADE_WITH);
    const stamp = presentEpoch("alice");
    expect(await openVault(session, store, "alice", vaultWrapKey(CHAIN, root, N), new Uint8Array(16).fill(MADE_WITH), { ...how, derived: vaultSecretOf(CHAIN, root, N), stamp })).toBe("created");
    if (withKey) await keepAccountKey("alice", { curve: "k1", secret: activeSecret(CHAIN, root, N, 0n, 0n) }, stamp);
};
/** The account's own vault, from its making, and her key. */
const own = async () => {
    await made({});
    expect(record()?.provisional).toBeUndefined();
};
/** A vault as a new account's making leaves it, the mark standing, and the key that making kept; `locked`: the vault locked since. */
const marked = async (locked = false) => {
    await made({ forNewAccount: true });
    if (locked) await (await import("../store")).lock(ID, false);
    expect(record()).toMatchObject({ provisional: true });
};

const text = (id: string) => elements.get(id)?.textContent ?? "";
/** The words of an element that is on the screen; none where it is hidden. */
const shown = (id: string) => (elements.get(id)?.hidden === false ? text(id) : "");

/**
 * The page is opened for alice on the way into the app `notes`, and runs until it has come to rest. `more`: what else
 * the address carries (what a passkey unlocked, held: `pk`; the numbers of her keys as the sign-in page read them).
 */
const opened = async (more: Record<string, string> = {}) => {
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
    await vi.waitFor(() => expect(["", "One moment"]).not.toContain(text("title")), { timeout: 5000, interval: 5 });
};
/** What a person is shown, where the visit was sent, and whether the vault's record still carries the mark. */
const seen = () => ({ title: text("title"), lede: text("lede"), act: shown("act"), went, mark: record()?.provisional === true });

/** The page has the vault's secret in hand for the app: it puts its question for the app, and leaves the round nobody pressed for. */
const IN_HAND = {
    title: "Let notes.net.example use alice?",
    lede: "Pages of notes.net.example will be able to sign as alice on this device, until you sign out. notes.net.example has not been given this on this device before.",
    act: "",
    went: [`${SIGN_IN}?vg=1&vg_error=quiet`],
};
/** It has none: as where no key of the account stands here. */
const BY_THE_PASSKEY = { title: "Your passkey is needed", lede: "This browser's vault has no key for alice yet. Its passkey puts it there.", act: "Use your passkey", went: [] };
const COULD_NOT_CHECK = { title: "Could not check the account", lede: "Could not ask the network which keys alice has now. Try again.", act: "Try again", went: [] };
/** The node refused the read: what is so is said, and no retry is offered (it would ask the same and be refused the same). */
const NOT_SIGNED_IN = {
    title: "Could not check the account",
    lede: "This browser is not signed in to net.example, so alice cannot be checked with the network. Go back and sign in again.",
    act: "",
    went: [],
};
/** The page's way back, as its control reads; and where the visit is sent once it is pressed. */
const wayBack = () => shown("cancel");
const pressedBack = () => {
    elements.get("cancel")?.onclick?.();
    return went;
};
const STOPPED = [`${SIGN_IN}?vg=1&vg_error=stopped`];

describe("THE ACCOUNT'S OWN VAULT, OPEN, AND A KEY OF THE ACCOUNT'S THAT STANDS: its secret is taken in hand as it is kept", () => {
    it("THE CHAIN'S RECORD CANNOT BE READ: what is kept is taken as it is", async () => {
        await own();
        chain = "unread";
        await opened();
        expect(seen()).toEqual({ ...IN_HAND, mark: false });
    });
});

describe("A VAULT THAT CARRIES THE MARK, AND THE KEY ITS MAKING KEPT: its secret is taken in hand only together with the mark going", () => {
    it("THE CHAIN NAMES THE KEY KEPT BESIDE THE VAULT: the mark goes, and the secret is taken in hand", async () => {
        await marked();
        chain = naming(MADE_WITH);
        await opened();
        expect(seen()).toEqual({ ...IN_HAND, mark: false });
    });

    it.each([
        ["OPEN", false],
        ["LOCKED", true],
    ])("THE CHAIN'S RECORD CANNOT BE READ, the marked vault %s: the page says at once that the account could not be checked, asks for no passkey, and the mark stands", async (_what, locked) => {
        await marked(locked);
        chain = "unread";
        await opened();
        expect([seen(), chainAsked]).toEqual([{ ...COULD_NOT_CHECK, mark: true }, 1]);
    });

    it.each([
        ["OPEN", false],
        ["LOCKED", true],
    ])("THE NODE REFUSES THE READ (it does not know this browser), the marked vault %s: the page says at once that this browser is not signed in to the network, asks for no passkey, OFFERS NO RETRY, and the mark stands. Its way back is the one control, and takes the visit back to the sign-in page", async (_what, locked) => {
        await marked(locked);
        chain = "refused";
        await opened();
        expect([seen(), wayBack(), chainAsked]).toEqual([{ ...NOT_SIGNED_IN, mark: true }, "Back", 1]);
        expect(pressedBack()).toEqual(STOPPED);
    });

    it("THE CHAIN WAS READ AND HAS NO SUCH ACCOUNT: nothing is taken in hand, the mark stands, and the page goes on as where no key of the account stands here", async () => {
        await marked();
        chain = "no such account";
        await opened();
        expect(seen()).toEqual({ ...BY_THE_PASSKEY, mark: true });
    });

    it("THE CHAIN NAMES ANOTHER KEY: nothing is taken in hand, the mark stands, and the page goes on by the passkey", async () => {
        await marked();
        chain = naming(ANOTHER);
        await opened();
        expect(seen()).toEqual({ ...BY_THE_PASSKEY, mark: true });
    });

    it("THE CHAIN NAMES THE KEPT KEY, AND THE VAULT'S COUNT MOVES BEFORE THE MARK CAN GO (a lock, or a later making of the vault, once the chain was asked): the mark stands, and nothing is taken in hand", async () => {
        await marked();
        chain = naming(MADE_WITH);
        let moved = false;
        reads = (id) => {
            if (id !== ID || chainAsked === 0 || moved) return;
            moved = true;
            const kept = rows.get(ID) as VaultRecord;
            rows.set(ID, { ...kept, locks: (kept.locks ?? 0) + 1 });
        };
        await opened();
        expect([moved, seen()]).toEqual([true, { ...BY_THE_PASSKEY, mark: true }]);
    });
});

/** What the passkey `secret` unlocked is held for this page, as the passkey page leaves it: the handle the address carries (`pk`). */
const heldFrom = async (secret: number) => {
    const passkeys = await import("../passkey/passkey");
    const { holdAndDescribe } = await import("../passkey/ops");
    return (await holdAndDescribe(await passkeys.unlockWith({ credentialId: new Uint8Array(16).fill(secret), secret: new Uint8Array(64).fill(secret), secretIs: "passkey" }))).handle;
};
/** Alice's own vault and no signing key of hers beside it, so that the page goes on by the passkey; `locked`: the vault locked since (not by its holder). */
const ownAlone = async (locked: boolean) => {
    await made({}, false);
    if (locked) await (await import("../store")).lock(ID, false);
};
/** The numbers of her keys, as the sign-in page read them and put them in the address. */
const NUMBERS = { owner: "0", active: "0" };
const NOT_HERS = { title: "Not this account's passkey", lede: "That passkey is not alice's." };
const EARLIER_PASSKEY = {
    title: "The vault was not opened",
    lede: "alice's vault in this browser was made with an earlier passkey of the account. Its backup file opens it.",
    act: "Open it with its backup file",
    went: [],
    mark: false,
};
/** Her vault as the page finds it, and the one button beside Back where the page says the passkey is not hers: none at a locked vault, the page's own retry at an open one. */
const VAULT: [string, boolean, string][] = [
    ["LOCKED", true, ""],
    ["OPEN", false, "Try again"],
];

describe("A PASSKEY IS AT HAND OF WHICH THE VAULT KEPT HERE TAKES NOTHING (it opens none of its wrappers): what the page says goes by what the chain said of the account. Its record unread, read with her keys, or READ WITH NO KEY RECORD FOR THE NAME: there the page says that the passkey is not this account's", () => {
    it.each(VAULT)(
        "THE CHAIN WAS READ AND HAS NO KEY RECORD FOR THE NAME, and the address carries no numbers of her keys, her vault %s: the network was asked and answered, so the page does not say that it could not be asked. It says the passkey is not this account's",
        async (_what, locked, act) => {
            await ownAlone(locked);
            chain = "no such account";
            await opened({ pk: await heldFrom(ANOTHER) });
            expect(seen()).toEqual({ ...NOT_HERS, act, went: [], mark: false });
        },
    );

    it("THE CHAIN'S RECORD CANNOT BE READ, and the address carries no numbers: the account could not be checked, and that may be tried again, as before", async () => {
        await ownAlone(true);
        chain = "unread";
        await opened({ pk: await heldFrom(ANOTHER) });
        expect(seen()).toEqual({ ...COULD_NOT_CHECK, mark: false });
    });

    it("THE NODE REFUSES THE READ, and the address carries no numbers: the page says that this browser is not signed in to the network, and offers no retry; its way back is the one control", async () => {
        await ownAlone(true);
        chain = "refused";
        await opened({ pk: await heldFrom(ANOTHER) });
        expect([seen(), wayBack()]).toEqual([{ ...NOT_SIGNED_IN, mark: false }, "Back"]);
    });

    it("THE CHAIN'S RECORD CANNOT BE READ, the address carries the numbers, and her OPEN vault takes nothing of the passkey: the account could not be checked, and that may be tried again, as before", async () => {
        await ownAlone(false);
        chain = "unread";
        await opened({ pk: await heldFrom(ANOTHER), ...NUMBERS });
        expect(seen()).toEqual({ ...COULD_NOT_CHECK, mark: false });
    });

    it("THE NODE REFUSES THE READ, the address carries the numbers, and her OPEN vault takes nothing of the passkey: the page says that this browser is not signed in to the network, and offers no retry; its way back is the one control", async () => {
        await ownAlone(false);
        chain = "refused";
        await opened({ pk: await heldFrom(ANOTHER), ...NUMBERS });
        expect([seen(), wayBack()]).toEqual([{ ...NOT_SIGNED_IN, mark: false }, "Back"]);
    });

    it.each(VAULT)(
        "THE CHAIN WAS READ AND HAS NO KEY RECORD FOR THE NAME, the address carries the numbers, and her vault %s takes nothing of the passkey: the page says the passkey is not this account's. Nothing is said of an earlier passkey, and the vault's backup file is not offered",
        async (_what, locked, act) => {
            await ownAlone(locked);
            chain = "no such account";
            await opened({ pk: await heldFrom(ANOTHER), ...NUMBERS });
            expect(seen()).toEqual({ ...NOT_HERS, act, went: [], mark: false });
        },
    );

    it("THE CHAIN'S RECORD CANNOT BE READ, the address carries the numbers, and her LOCKED vault takes nothing of the passkey: what the page says of an earlier passkey's vault, with the vault's backup file as the way on, as before", async () => {
        await ownAlone(true);
        chain = "unread";
        await opened({ pk: await heldFrom(ANOTHER), ...NUMBERS });
        expect(seen()).toEqual(EARLIER_PASSKEY);
    });

    it("THE CHAIN NAMES THE KEYS THIS PASSKEY MAKES (her passkey was replaced), and her LOCKED vault takes nothing of it: what the page says of an earlier passkey's vault, with the vault's backup file as the way on, as before", async () => {
        await ownAlone(true);
        chain = naming(ANOTHER);
        await opened({ pk: await heldFrom(ANOTHER) });
        expect(seen()).toEqual(EARLIER_PASSKEY);
    });
});
