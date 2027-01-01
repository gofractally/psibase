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
// read with no key record for the name.
//
// AND WHERE NO VAULT OF THE ACCOUNT IS KEPT HERE, the page makes one, and keeps her signing key, only with a passkey
// that makes the key the chain names. Where the node refuses the read the page says so before it sends the visitor to
// a passkey; where the record cannot be read, or names no key, or names another, nothing is made. The last group.
//
// THE PAGE ITSELF IS RUN: page.ts and its own modules, over the stand-in for the browser's database that the vault's
// tests share (browser.testkit.ts), a played document (an element for every id that is asked for), the node's answer
// for the chain's id, and the account's record as the page's one reader of it ends (../cli-login/chain-record.ts
// `readRecord`, stood in for here; what the node's answers come to there is held on the service's own bytes in
// ../cli-login/chain-record.test.ts).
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
import { activeSecret, ownerSecret, publicKeyHex, rootOfSeed, seedOf, vaultSecretOf, vaultWrapKey } from "../passkey/account-keys";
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
const rootOf = (secret: number) => rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(secret)));

/** An element of the page, as far as the page's script uses one. */
interface Played {
    textContent: string;
    hidden: boolean;
    disabled: boolean;
    onclick?: () => void;
}

/**
 * How the read of alice's record ends: it cannot be read (the node fails); the node refuses the read, not knowing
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

vi.mock("../cli-login/chain-record", async (original) => {
    const real = await original<typeof import("../cli-login/chain-record")>();
    const readRecord: typeof real.readRecord = async () => {
        ++chainAsked;
        if (chain === "unread") throw new Error("the account could not be read");
        if (chain === "refused") throw new real.NotSignedIn();
        if (chain === "no such account") return undefined;
        return { state: "normal", owner: { key: chain.owner, seq: 0n }, active: { key: chain.active, seq: 0n } };
    };
    return { ...real, readRecord };
});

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
        return new Response("", { status: 404 });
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
/** The account's own vault, from its making (by a passkey that was found to be hers), and her key. */
const own = async () => {
    await made({ foundOwn: true });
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

/** The round every row but the ones that say otherwise plays: one nobody pressed for (`quiet`), back from the passkey page (`tried`). */
const BACK_QUIET = { tried: "1", quiet: "1" };
/**
 * The page is opened for alice on the way into the app `notes`, and runs until it has come to rest or has sent the
 * visit on. `more`: what else the address carries (what a passkey unlocked, held: `pk`; the numbers of her keys as the
 * sign-in page read them). `round`: which round it is.
 */
const opened = async (more: Record<string, string> = {}, round: Record<string, string> = BACK_QUIET) => {
    const request = await newRequestKey();
    const search = `?${new URLSearchParams({ account: "alice", app: "notes", return: SIGN_IN, enter: encodeRequest({ publicHalf: request.publicHalf, nonce: request.nonce, shared: false }), ...round, ...more })}`;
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

/**
 * What the passkey `secret` unlocked is held for this page, as the passkey page leaves it: the handle the address
 * carries (`pk`). `says`: the account the passkey says it is for (its user id); it says nothing where none is given.
 */
const heldFrom = async (secret: number, says?: string) => {
    const passkeys = await import("../passkey/passkey");
    const { holdAndDescribe } = await import("../passkey/ops");
    const { userIdFor } = await import("../passkey/labels");
    const used = { credentialId: new Uint8Array(16).fill(secret), secret: new Uint8Array(32).fill(secret), secretIs: "answer" as const, ...(says ? { userId: userIdFor(says, bytesToHex(CHAIN)) } : {}) };
    return (await holdAndDescribe(await passkeys.unlockWith(used))).handle;
};
/** Alice's own vault and no signing key of hers beside it, so that the page goes on by the passkey; `locked`: the vault locked since (not by its holder). */
const ownAlone = async (locked: boolean) => {
    await made({ foundOwn: true }, false);
    if (locked) await (await import("../store")).lock(ID, false);
};
/** The numbers of her keys, as the sign-in page read them and put them in the address. */
const NUMBERS = { owner: "0", active: "0" };
/** What the page says where the chain's record was read and names no key for the name; and where it names a signing key the passkey does not make. */
const NO_KEY_RECORD = { title: "No key controls alice", lede: "There is no account named alice that a key controls." };
const NOT_ITS_KEY = {
    title: "Not a key this passkey makes",
    lede: "The signing key alice has on the network is not one this passkey makes. Sign in to alice the way it was set up.",
    act: "Use another passkey",
    went: [],
    mark: false,
};
const EARLIER_PASSKEY = {
    title: "The vault was not opened",
    lede: "alice's vault in this browser was made with an earlier passkey of the account. Its backup file opens it.",
    act: "Open it with its backup file",
    went: [],
    mark: false,
};
/** Her vault as the page finds it, and the one button beside Back where the page says that no key controls the name: none at a locked vault, the page's own retry at an open one. */
const VAULT: [string, boolean, string][] = [
    ["LOCKED", true, ""],
    ["OPEN", false, "Try again"],
];

describe("A PASSKEY IS AT HAND OF WHICH THE VAULT KEPT HERE TAKES NOTHING (it opens none of its wrappers): what the page says goes by what the chain said of the account. Its record unread, read with her keys, or READ WITH NO KEY RECORD FOR THE NAME: there the page says that no key controls the name, and nothing of the passkey", () => {
    it.each(VAULT)(
        "THE CHAIN WAS READ AND HAS NO KEY RECORD FOR THE NAME, and the address carries no numbers of her keys, her vault %s: the network was asked and answered, so the page does not say that it could not be asked. It says that no key controls the name",
        async (_what, locked, act) => {
            await ownAlone(locked);
            chain = "no such account";
            await opened({ pk: await heldFrom(ANOTHER) });
            expect(seen()).toEqual({ ...NO_KEY_RECORD, act, went: [], mark: false });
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
        "THE CHAIN WAS READ AND HAS NO KEY RECORD FOR THE NAME, the address carries the numbers, and her vault %s takes nothing of the passkey: the page says that no key controls the name. Nothing is said of an earlier passkey, and the vault's backup file is not offered",
        async (_what, locked, act) => {
            await ownAlone(locked);
            chain = "no such account";
            await opened({ pk: await heldFrom(ANOTHER), ...NUMBERS });
            expect(seen()).toEqual({ ...NO_KEY_RECORD, act, went: [], mark: false });
        },
    );

    it.each([
        ["LOCKED", true],
        ["OPEN", false],
    ])("THE CHAIN NAMES A SIGNING KEY THAT THE PASSKEY AT HAND DOES NOT MAKE, her vault %s: the page says that, and nothing of how her keys were set; another passkey may be used", async (_what, locked) => {
        await ownAlone(locked);
        chain = naming(MADE_WITH);
        await opened({ pk: await heldFrom(ANOTHER, "alice") });
        expect([seen(), wayBack()]).toEqual([NOT_ITS_KEY, "Back"]);
    });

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

describe("NO VAULT OF THE ACCOUNT IS KEPT HERE: one is made, and her signing key kept, only with a passkey that makes the key the chain names. What the passkey says of itself makes none, and neither do the numbers in the address", () => {
    /** What is here after the visit: whether a vault of hers is kept, and how many signing keys the vault's key store keeps. */
    const left = () => ({ vault: record() !== undefined, keys: [...rows.keys()].filter((id) => id.startsWith("key:")).length });
    const NOTHING = { vault: false, keys: 0 };
    /** With the numbers of her keys in the address, as the sign-in page puts them there; and without. */
    const ADDRESS: [string, Record<string, string>][] = [
        ["the address carries the numbers of her keys", NUMBERS],
        ["the address carries no numbers", {}],
    ];
    /** The visitor answered this page's question for the app in this tab: the page then asks nothing before the passkey. */
    const answered = async () => (await import("./answered")).noteAnswered(window.sessionStorage, "notes", "alice");
    /** The round a person pressed for, at its first load: not back from the passkey page. */
    const FIRST_LOAD = {};

    it.each(ADDRESS)("THE CHAIN NAMES THE KEY THE PASSKEY MAKES, and %s: her vault is made, her key is kept, and the page has the vault's secret in hand for the app", async (_what, numbers) => {
        chain = naming(MADE_WITH);
        await opened({ pk: await heldFrom(MADE_WITH), ...numbers });
        expect([seen(), left()]).toEqual([{ ...IN_HAND, mark: false }, { vault: true, keys: 1 }]);
    });

    it.each(ADDRESS)("THE CHAIN WAS READ AND HAS NO KEY RECORD FOR THE NAME, the passkey says alice, and %s: NOTHING IS MADE and no key is kept. The page says that no key controls the name, and its way back is the one control", async (_what, numbers) => {
        chain = "no such account";
        await opened({ pk: await heldFrom(MADE_WITH, "alice"), ...numbers });
        expect([seen(), wayBack(), left()]).toEqual([{ ...NO_KEY_RECORD, act: "", went: [], mark: false }, "Back", NOTHING]);
    });

    it.each(ADDRESS)("THE CHAIN'S RECORD CANNOT BE READ, the passkey says alice, and %s: NOTHING IS MADE and no key is kept. The account could not be checked, and that may be tried again; nothing is said of a vault made with an earlier passkey, for none is kept", async (_what, numbers) => {
        chain = "unread";
        await opened({ pk: await heldFrom(MADE_WITH, "alice"), ...numbers });
        expect([seen(), left()]).toEqual([{ ...COULD_NOT_CHECK, mark: false }, NOTHING]);
    });

    it.each(ADDRESS)("THE CHAIN'S RECORD CANNOT BE READ, the passkey says bob, and %s: the page says that the account could not be checked. It says nothing of whose the passkey is, which is not known while the record is not read", async (_what, numbers) => {
        chain = "unread";
        await opened({ pk: await heldFrom(ANOTHER, "bob"), ...numbers });
        expect([seen(), left()]).toEqual([{ ...COULD_NOT_CHECK, mark: false }, NOTHING]);
    });

    // (HELD TWICE OVER: the page stops before it looks at what the passkey unlocked; and were it to go on, the opening
    // is told that nobody found the passkey to be hers, and makes nothing.)
    it("THE NODE REFUSES THE READ, what the passkey unlocked is at hand (the visit is back from the passkey page), the passkey says alice, and the address carries the numbers of her keys: NOTHING IS MADE and no key is kept. The page says that this browser is not signed in to the network, and offers no retry; its way back is the one control", async () => {
        chain = "refused";
        await opened({ pk: await heldFrom(MADE_WITH, "alice"), ...NUMBERS });
        expect([seen(), wayBack(), left(), chainAsked]).toEqual([{ ...NOT_SIGNED_IN, mark: false }, "Back", NOTHING, 1]);
    });

    it("THE NODE REFUSES THE READ, and nothing a passkey unlocked is at hand, in the round back from the passkey page: the page says that this browser is not signed in to the network. IT DOES NOT OFFER THE PASSKEY, which could make nothing here while the record is not read; its way back is the one control", async () => {
        chain = "refused";
        await opened();
        expect([seen(), wayBack(), left()]).toEqual([{ ...NOT_SIGNED_IN, mark: false }, "Back", NOTHING]);
    });

    it("THE NODE REFUSES THE READ AT THE FIRST LOAD, the visitor having answered this page's question for the app: THE VISIT IS NOT SENT TO THE PASSKEY PAGE. The page says at once that this browser is not signed in to the network; its way back is the one control", async () => {
        chain = "refused";
        await answered();
        await opened({}, FIRST_LOAD);
        expect([seen(), wayBack(), left()]).toEqual([{ ...NOT_SIGNED_IN, mark: false }, "Back", NOTHING]);
    });

    it("THE CHAIN'S RECORD CANNOT BE READ AT THE FIRST LOAD, which is no refusal: the visit goes on to the passkey page, as before (the read may be answered by the time it is back)", async () => {
        chain = "unread";
        await answered();
        await opened({}, FIRST_LOAD);
        expect([went.map((to) => to.split("?")[0]), text("title")]).toEqual([["/passkey.html"], "One moment"]);
    });

    it("HER VAULT IS KEPT HERE, LOCKED, AND THE NODE REFUSES THE READ AT THE FIRST LOAD: the page does not stop there. Her vault's own passkey opens it whatever the node answers, and the visit goes on to the passkey page, as before", async () => {
        await ownAlone(true);
        chain = "refused";
        await answered();
        await opened({}, FIRST_LOAD);
        expect([went.map((to) => to.split("?")[0]), text("title")]).toEqual([["/passkey.html"], "One moment"]);
    });

    it("THE NODE REFUSES THE READ, AND THE SIGN-IN PAGE SAYS THAT THE ACCOUNT SIGNS IN FROM A KEY FILE (`keyfile=1`): the page does not stop there. Such an account has no passkey and no vault, there is nothing of it to place, and the visit goes back, as before", async () => {
        chain = "refused";
        await opened({ keyfile: "1" });
        expect([went, text("title"), left()]).toEqual([[`${SIGN_IN}?vg=1`], "One moment", NOTHING]);
    });

    it("THE CHAIN NAMES A SIGNING KEY THAT THE PASSKEY AT HAND DOES NOT MAKE, and the passkey says alice: NOTHING IS MADE and no key is kept. The page says that, and nothing of how her keys were set; another passkey may be used", async () => {
        chain = naming(ANOTHER);
        await opened({ pk: await heldFrom(MADE_WITH, "alice"), ...NUMBERS });
        expect([seen(), wayBack(), left()]).toEqual([NOT_ITS_KEY, "Back", NOTHING]);
    });
});
