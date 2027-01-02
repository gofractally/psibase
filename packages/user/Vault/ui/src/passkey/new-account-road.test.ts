// @vitest-environment node
// THE SIGN-IN PAGE'S ROAD FOR A NEW ACCOUNT (page.ts `create`, the address `do=create&account=<name>&new=1`): A NEW
// ACCOUNT'S PASSKEY PAGE HANDS NOTHING ON UNLESS ITS VAULT WAS MADE IN THIS VISIT.
//
// The page makes the passkey, makes the account's vault with it, and goes back to the sign-in page with the handle of
// what the passkey unlocked and the new account's two public keys: all that asking the network for the account needs.
// So the handle goes back only where the making answered that it made the vault. A making that fails, and one that
// answers that a vault of the name was here and was opened, end the visit by the page's failure mark: nothing is held,
// and no handle is in any address. And where this browser already holds the name (its vault, or its signing key with
// no vault), the visit ends BEFORE the device is asked: no passkey is made for such a name.
//
// AND THE CHAIN IS ASKED WHETHER THE NAME IS AN ACCOUNT'S, BEFORE THE DEVICE IS (name-asked.ts): only its plain "no"
// goes on. The new account's two public keys are kept with the vault made here, as bytes, while it carries the mark
// (../store.ts `keepMadeKeys`), and the vault's frame answers them to the supervisor's `host` alone (`ks/made-keys`).
//
// `do=create` WITHOUT `new` (a passkey to take an existing account over) makes no vault and is held to none of this.
//
// THE PAGE ITSELF IS RUN (as ../own-unlock-page.test.ts runs it): page.ts and its own modules, loaded by an address
// of its own, over the stand-in for the browser's database and the cookie jar the vault's tests share, a played
// document (with the form a secret key is typed in, as the page's script makes it), a played device (the passkey it
// makes answers the input it is asked with 32 bytes of its own) and the node's answers. THE NOTE for the very address
// is left as the vault's frame under the sign-in page leaves it (intent.ts `noteIntent`), through the same played node.
import { bytesToHex, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type Jar, RAISED_FIRST, fakeIndexedDBOver, fakeJar } from "../browser.testkit";
import type { VaultRecord } from "../store";
import { HOST_CHECKERS, packCheckers } from "./new-form.testkit";
import { exportedSecretKey } from "./secret-key";
import type { Described } from "./wire";

const CHAIN = new Uint8Array(32).fill(7);
const NETWORK = "net.example";
const HERE = `https://vault.${NETWORK}`;
/** The sign-in page the visit came from, as that page writes its own way back: with the mark of what it began. */
const SIGN_IN = `https://supervisor.${NETWORK}/sign-in.html?app=notes&pk_state=0123`;
const ID = `${bytesToHex(CHAIN)}:alice`;
/** The passkey the device makes in this visit, and another that made a vault here before: the number each one's id is made of, and the number its answer is made of. */
const MADE_NOW = { id: 0x09, answers: 0x2a };
/** That passkey's id as the password manager is told it: the 16 bytes, in the address form of base64. */
const MADE_ID = Buffer.from(new Uint8Array(16).fill(MADE_NOW.id)).toString("base64url");
const ANOTHER = { id: 0x0b, answers: 0x3c };
/** A secret key as it is typed: its 52 characters, of no account. */
const TYPED = exportedSecretKey(new Uint8Array(32).fill(0x5a));
/** The cookie alice's epoch is kept in (../enter/epoch.ts), and the beginning of the name of one that a hold of what a passkey unlocked is sealed under. */
const EPOCH = "__Host-VE-alice";
const HOLD = "__Host-VH-";

const LOCKED_MEANWHILE = "The vault was locked while it was being opened. Use the passkey again.";

/** An element of the page, as far as the page's script uses one. */
interface Played {
    textContent: string;
    hidden: boolean;
    dataset: Record<string, string>;
    children: unknown[];
    onclick?: () => void;
    replaceChildren: (...children: unknown[]) => void;
    append: (...children: unknown[]) => void;
    addEventListener: () => void;
    focus: () => void;
}

/** An element the page's script makes (the form a secret key is typed in, and what is in it), as far as that script uses one. */
interface Made {
    tag: string;
    textContent: string;
    value: string;
    disabled: boolean;
    children: Made[];
    /** What the script set on it by name: its id among them. */
    attributes: Record<string, string>;
    listeners: Record<string, ((event: { preventDefault(): void }) => void)[]>;
    setAttribute: (name: string, value: string) => void;
    getAttribute: (name: string) => string | null;
    removeAttribute: () => void;
    addEventListener: (kind: string, run: (event: { preventDefault(): void }) => void) => void;
    append: (...children: Made[]) => void;
    /** The first element inside it, however deep, of that tag, or (`#id`) of that id. */
    querySelector: (wanted: string) => Made | undefined;
    focus: () => void;
    /** What a person's typing or press sets off: what listens for it, and the element's own handler (`oninput`, `onsubmit`). */
    fire: (kind: string) => void;
}

/** Everything this browser keeps for the vault's origin, and its cookies. */
let rows: Map<string, unknown>;
let jar: Jar;
let elements: Map<string, Played>;
/** What the played node keeps in transit, by the path it was left at. */
let transit: Map<string, string>;
/** Where the page sent the tab, in turn. */
let went: string[];
/** How often the device was asked to make a passkey. */
let prompts: number;
/** What happens elsewhere in this browser while the device's sheet is up. */
let whileAsked: (() => unknown) | undefined;
/** What the node answers when it is asked whether a name is an account's (`/common/account-exists`): "no" unless a row says otherwise. */
let nameSaid: () => Response;
/** What was asked, in the order it was asked: the node about a name (the address it was asked at), and the device for a passkey. */
let asked: string[];
/** The passkeys the password manager was told are of no further use, by their ids. */
let dropped: string[];
/** How many pages this tab has opened. */
let loads: number;

// ALICE'S RECORD CANNOT BE READ JUST NOW (the node fails): the pages' one reader of it ends so. (It is stood in for:
// ../cli-login/chain-record.ts `readRecord`; what the node's answers come to there is held in its own test.)
vi.mock("../cli-login/chain-record", async (original) => ({
    ...(await original<typeof import("../cli-login/chain-record")>()),
    readRecord: async () => {
        throw new Error("the account could not be read");
    },
}));

const played = (): Played => {
    const el: Played = {
        textContent: "",
        hidden: false,
        dataset: {},
        children: [],
        replaceChildren: (...children) => void (el.children = children),
        append: (...children) => void el.children.push(...children),
        addEventListener: () => undefined,
        focus: () => undefined,
    };
    return el;
};
const made = (tag: string): Made => {
    const inside = (of: Made): Made[] => of.children.flatMap((child) => [child, ...inside(child)]);
    const el: Made = {
        tag,
        textContent: "",
        value: "",
        disabled: false,
        children: [],
        attributes: {},
        listeners: {},
        setAttribute: (name, value) => void (el.attributes[name] = value),
        getAttribute: (name) => el.attributes[name] ?? null,
        removeAttribute: () => undefined,
        addEventListener: (kind, run) => void (el.listeners[kind] ??= []).push(run),
        append: (...children) => void el.children.push(...children),
        querySelector: (wanted) => inside(el).find((child) => (wanted.startsWith("#") ? child.attributes.id === wanted.slice(1) : child.tag === wanted)),
        focus: () => undefined,
        fire: (kind) => {
            const event = { preventDefault: () => undefined };
            (el.listeners[kind] ?? []).forEach((run) => run(event));
            (el as unknown as Record<string, ((event: { preventDefault(): void }) => void) | undefined>)[`on${kind}`]?.(event);
        },
    };
    return el;
};

beforeEach(() => {
    vi.resetModules();
    rows = new Map();
    jar = fakeJar();
    elements = new Map();
    transit = new Map();
    went = [];
    prompts = 0;
    whileAsked = undefined;
    nameSaid = () => new Response("false", { headers: { "Content-Type": "application/json" } });
    asked = [];
    dropped = [];
    loads = 0;
    // (What the page writes to the console where a visit fails is not this file's to show.)
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(rows));
    const tab = new Map<string, string>();
    const window: Record<string, unknown> = {
        sessionStorage: { setItem: (name: string, value: string) => void tab.set(name, value), getItem: (name: string) => tab.get(name) ?? null, removeItem: (name: string) => void tab.delete(name) },
        // THE PASSWORD MANAGER, as far as it can be told that a passkey is of no further use.
        PublicKeyCredential: { signalUnknownCredential: async (told: { credentialId: string }) => void dropped.push(told.credentialId) },
        addEventListener: () => undefined,
    };
    // (The vault's own page: it is the top of its tab.)
    window.top = window;
    // (Its address is the page's own, as each visit sets it: what names the vault's host to the password manager.)
    Object.defineProperty(window, "location", { get: () => (globalThis as { location?: unknown }).location });
    vi.stubGlobal("window", window);
    // THE DEVICE: asked to make a passkey, it makes one at once, which answers the one input it is asked with 32 bytes.
    vi.stubGlobal("navigator", {
        credentials: {
            create: async () => {
                prompts += 1;
                asked.push("device");
                await whileAsked?.();
                return {
                    rawId: new Uint8Array(16).fill(MADE_NOW.id).buffer,
                    response: {},
                    getClientExtensionResults: () => ({ prf: { enabled: true, results: { first: new Uint8Array(32).fill(MADE_NOW.answers) } } }),
                };
            },
        },
    });
    vi.stubGlobal(
        "document",
        Object.assign(jar.document(), {
            title: "",
            getElementById: (id: string) => elements.get(id) ?? elements.set(id, played()).get(id),
            createElement: made,
            querySelectorAll: () => [],
        }),
    );
    // THE NODE, as this page's own host: the chain's id, the list of the code that checks a key, and what is left in
    // transit (kept until it is taken, once). (Alice's record, which cannot be read just now: `readRecord`, above.)
    vi.stubGlobal("fetch", async (path: string, init?: { method?: string; body?: unknown }) => {
        const method = init?.method ?? "GET";
        if (path === "/common/chainid") return new Response(JSON.stringify(bytesToHex(CHAIN)));
        if (path === "/common/checkers") return new Response(packCheckers(HOST_CHECKERS) as BodyInit, { headers: { "Content-Type": "application/octet-stream" } });
        if (path.startsWith("/common/account-exists")) {
            asked.push(path);
            return nameSaid();
        }
        if (path.startsWith("/common/transit/") && method === "PUT") {
            transit.set(path, String(init?.body));
            return new Response(null, { status: 204 });
        }
        if (path.startsWith("/common/transit/") && method === "POST" && path.endsWith("/take")) {
            const at = path.slice(0, -"/take".length);
            const value = transit.get(at);
            transit.delete(at);
            return value === undefined ? new Response("", { status: 404 }) : new Response(value);
        }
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
const text = (id: string) => elements.get(id)?.textContent ?? "";
/** Whether an element is on the screen. */
const up = (id: string) => elements.get(id)?.hidden === false;
/** How many holds of what a passkey unlocked this browser was given a secret for. */
const holds = () => jar.names().filter((name) => name.startsWith(HOLD)).length;

/** What the passkey `of` unlocks on this chain; whoever asks wipes it. */
const unlockedBy = async (of: typeof MADE_NOW) => {
    const passkeys = await import("./passkey");
    return passkeys.unlockWith({ credentialId: new Uint8Array(16).fill(of.id), secret: passkeys.passkeyAnswer({ first: new Uint8Array(32).fill(of.answers) })!, secretIs: "answer" });
};
/** Alice's own vault in this browser, made with what the passkey `of` makes for her (`ANOTHER`, where none is said), and open: no mark. */
const ownVaultHere = async (of: typeof MADE_NOW = ANOTHER) => {
    const ops = await import("./ops");
    const kept = await unlockedBy(of);
    try {
        await ops.openVaultWith(kept, "alice", false, await ops.unlockBegins("alice"), false, false, false, true);
    } finally {
        kept.wipe();
    }
    // (Her vault IS here, and it carries no mark: what every row that begins here leans on.)
    expect([record() !== undefined, record()?.provisional]).toEqual([true, undefined]);
};
/** Alice's signing key, kept at her present epoch, with no vault of hers beside it (an account signed in here from a key file). */
const keyHere = async () => {
    const { keepAccountKey } = await import("../keystore");
    const { presentEpoch } = await import("../enter/epoch");
    await keepAccountKey("alice", { curve: "k1", secret: randomBytes(32) }, presentEpoch("alice"));
};
/**
 * WHAT A SIGN-UP WITH AN INVITATION LEAVES HERE where it made its vault with the secret key `TYPED` (page.ts `signUp`):
 * alice's vault with the mark of a new account's making, and her signing key kept beside it.
 */
const signUpLeftHere = async () => {
    const ops = await import("./ops");
    const passkeys = await import("./passkey");
    const { inPlaceOfPasskey, secretKeyOf } = await import("./secret-key");
    const kept = await passkeys.unlockWith(inPlaceOfPasskey(secretKeyOf(TYPED)!));
    try {
        const begun = await ops.unlockBegins("alice");
        await ops.openVaultWith(kept, "alice", false, begun, true, true);
        await ops.keepActiveKey(kept, "alice", 0n, 0n, begun);
    } finally {
        kept.wipe();
    }
};

/** Once the form a secret key is typed in is on the screen, `typed` is typed into its field and the form is sent. (A page that sends the tab on without asking for a key is typed nothing: the row says where it went.) */
const typeKey = async (typed: string) => {
    const shown = () => (up("sk") ? (elements.get("sk")?.children[0] as Made | undefined) : undefined);
    await vi.waitFor(() => expect(shown() !== undefined || went.length > 0, `the page says "${text("title")}: ${text("lede")}"`).toBe(true), { timeout: 20_000, interval: 5 });
    const form = shown();
    // (The key's own field: the account's name has the one before it.)
    const field = form?.querySelector("#sk-field");
    if (!form || !field) return;
    field.value = typed;
    field.fire("input");
    form.fire("submit");
};

/**
 * The sign-in page sends the visitor to the passkey page for alice: its frame of the vault leaves the note for this
 * very address, and the page is opened by it and runs until it has sent the tab on. `isNew`: for a NEW account
 * (`new=1`); else to take her account over (`fresh=1`). `typed`: whoever sent the visitor says they chose the secret
 * key, and this one is typed where the page asks for it.
 */
const visit = async (isNew: boolean, typed?: string) => {
    const params = { do: "create", account: "alice", ...(isNew ? { new: "1" } : { fresh: "1" }), ...(typed ? { other: "1" } : {}), return: SIGN_IN };
    await (await import("./intent")).noteIntent(params);
    const url = new URL(`${HERE}/passkey.html?${new URLSearchParams(params)}`);
    elements = new Map();
    vi.stubGlobal("location", {
        protocol: url.protocol,
        host: url.host,
        hostname: url.hostname,
        origin: url.origin,
        pathname: url.pathname,
        search: url.search,
        href: url.href,
        assign: (to: string) => void went.push(new URL(to, url).href),
        replace: (to: string) => void went.push(new URL(to, url).href),
    });
    vi.stubGlobal("history", { state: null, replaceState: () => undefined });
    await import(/* @vite-ignore */ `./page?load=${++loads}`);
    if (typed) await typeKey(typed);
    await vi.waitFor(() => expect(went.length, `the page says "${text("title")}: ${text("lede")}"`).toBeGreaterThan(0), { timeout: 20_000, interval: 5 });
};
/**
 * WHERE THE TAB WAS SENT, EVERY TIME: the page it went to, each mark of its address, and its fragment. (The sign-in
 * page's own two, `app` and `pk_state`, are in every one as they came.)
 */
const left = () =>
    went.map((address) => {
        const to = new URL(address);
        return { page: `${to.origin}${to.pathname}`, marks: Object.fromEntries(to.searchParams), fragment: to.hash };
    });
const BACK = { page: `https://supervisor.${NETWORK}/sign-in.html`, fragment: "" };
const AS_IT_CAME = { app: "notes", pk_state: "0123" };
/** Back with the handle of what the passkey unlocked, and nothing beside it. */
const WITH_A_HANDLE = [{ ...BACK, marks: { ...AS_IT_CAME, pk: expect.stringMatching(/^[0-9a-f]{48}$/) } }];
/** What the sign-in page is told of the handle the tab came back with (the frame's `pk/describe`). */
const described = async () => (await (await import("./ops")).passkeyOp({ op: "pk/describe", handle: new URL(went[0]).searchParams.get("pk") ?? "" })) as Described;

describe("a NEW account (`new=1`), and nothing of the name in this browser", () => {
    it("THE VAULT IS MADE IN THIS VISIT: the device is asked once, the tab goes back once with the handle, what is held under it says the passkey was made for alice with her two public keys, and her vault is here with the mark of a new account's making", { timeout: 60_000 }, async () => {
        await visit(true);
        const ops = await import("./ops");
        const kept = await unlockedBy(MADE_NOW);
        const keys = ops.publicKeys(kept, "alice", 0n, 0n);
        kept.wipe();
        expect({ left: left(), prompts, holds: holds(), dropped }).toEqual({ left: WITH_A_HANDLE, prompts: 1, holds: 1, dropped: [] });
        expect((await described()).made).toEqual({ account: "alice", ...keys });
        expect(record()?.provisional).toBe(true);
    });

    it("THE CHAIN IS ASKED ABOUT THE NAME FIRST, ONCE, AND THE DEVICE AFTER IT: at this page's own host, by the name, and it said the name is no account's", { timeout: 60_000 }, async () => {
        await visit(true);
        expect(asked).toEqual(["/common/account-exists?name=alice", "device"]);
    });

    it("THE MAKING FAILS (alice is signed out of this browser while the device's sheet is up): no address carries a handle, nothing is held, the tab goes back once with the failure mark and the making's own words, AND THE PASSWORD MANAGER IS TOLD THAT THE PASSKEY MADE HERE IS OF NO USE", { timeout: 60_000 }, async () => {
        // (What a sign-out leaves where she had no epoch: an odd number, one above the clock's. ../enter/epoch.ts
        // `raiseEpoch`.)
        whileAsked = () => jar.rewrite(EPOCH, String(RAISED_FIRST));
        await visit(true);
        // (`prompts`: the device WAS asked. This is the making's end, not the look before it.)
        expect({ left: left(), prompts, holds: holds(), dropped }).toEqual({
            left: [{ ...BACK, marks: { ...AS_IT_CAME, pk_error: "failed", pk_message: LOCKED_MEANWHILE } }],
            prompts: 1,
            holds: 0,
            dropped: [MADE_ID],
        });
    });
});

describe("a NEW account (`new=1`): THE CHAIN IS ASKED WHETHER THE NAME IS AN ACCOUNT'S BEFORE THE DEVICE IS, and only its plain \"no\" goes on", () => {
    it("THE NAME IS AN ACCOUNT'S: the device is never asked, no passkey and no vault is made, nothing is held, and the tab goes back once with the failure mark, why, and this page's words", { timeout: 60_000 }, async () => {
        nameSaid = () => new Response("true");
        await visit(true);
        expect({ left: left(), prompts, holds: holds(), vault: record() !== undefined, asked }).toEqual({
            left: [{ ...BACK, marks: { ...AS_IT_CAME, pk_error: "failed", pk_cause: "taken", pk_message: "alice is already an account." } }],
            prompts: 0,
            holds: 0,
            vault: false,
            asked: ["/common/account-exists?name=alice"],
        });
    });

    it.each([
        ["THE NODE HAS NO SUCH ADDRESS", () => new Response("", { status: 404 })],
        ["THE NODE REFUSES, and its refusal's body is the word false", () => new Response("false", { status: 401 })],
        ["THE ANSWER IS THE WORD IN QUOTES, not the plain word", () => new Response('"false"')],
        ["THE ANSWER IS EMPTY", () => new Response("")],
        ["THE ANSWER IS ANOTHER WORD", () => new Response("null")],
        [
            "NO ANSWER COMES",
            (): Response => {
                throw new Error("no answer");
            },
        ],
    ])("%s: that is not \"no such account\": the device is never asked, nothing is made or held, and the tab goes back once with the failure mark, that the chain did not say, and this page's words", { timeout: 60_000 }, async (_what, said) => {
        nameSaid = said;
        await visit(true);
        expect({ left: left(), prompts, holds: holds(), vault: record() !== undefined }).toEqual({
            left: [{ ...BACK, marks: { ...AS_IT_CAME, pk_error: "failed", pk_cause: "not-read", pk_message: "The network could not be asked about alice. No passkey was made." } }],
            prompts: 0,
            holds: 0,
            vault: false,
        });
    });
});

describe("a NEW account (`new=1`): ITS TWO PUBLIC KEYS ARE KEPT WITH THE VAULT WHILE IT CARRIES THE MARK, as the bytes the chain would hold", () => {
    /** The two public keys the passkey made in this visit gives alice, as bytes. */
    const madeNow = async () => {
        const kept = await unlockedBy(MADE_NOW);
        try {
            return (await import("./ops")).publicKeyBytes(kept, "alice", 0n, 0n);
        } finally {
            kept.wipe();
        }
    };
    const madeKeysAsked = async (service: string) => (await import("../answer")).answer(service, "host", { op: "ks/made-keys", account: "alice" });

    it("THE RECORD HOLDS THE TWO PUBLIC KEYS AND NOTHING ELSE UNDER THAT NAME, each the 56 bytes of a key as the chain holds one, and the vault's frame answers them to the supervisor's `host` as those bytes", { timeout: 60_000 }, async () => {
        await visit(true);
        const keys = await madeNow();
        expect(record()?.madeKeys).toStrictEqual({ owner: keys.owner, active: keys.active });
        expect([keys.owner.length, keys.active.length]).toEqual([56, 56]);
        expect(await madeKeysAsked("host")).toStrictEqual({ owner: keys.owner, active: keys.active });
    });

    it("ONLY THE SUPERVISOR'S `host` IS ANSWERED: an app that asks the same is refused in words, and is told nothing", { timeout: 60_000 }, async () => {
        await visit(true);
        await expect(madeKeysAsked("shop")).rejects.toThrow("not a request an app can make");
    });

    it("ONLY WHILE THE VAULT CARRIES THE MARK: once the vault is the account's own (`confirm`) the record holds the keys no more; and a record with no mark is answered neither key, whatever is written under that name in it", { timeout: 60_000 }, async () => {
        await visit(true);
        const keys = await madeNow();
        const store = await import("../store");
        await store.confirm(ID, store.locksOf(record()));
        expect([record()?.provisional, record()?.madeKeys]).toEqual([undefined, undefined]);
        // (Such a record is written by nothing: it is put into the browser's store as it lies, for this one question.)
        rows.set(ID, { ...record(), madeKeys: keys });
        expect(await madeKeysAsked("host")).toStrictEqual({});
    });

    it("A VAULT THAT IS THE ACCOUNT'S OWN IS WRITTEN NO KEYS: the writer that keeps them leaves such a record as it is", { timeout: 60_000 }, async () => {
        await ownVaultHere();
        const before = structuredClone(record());
        const store = await import("../store");
        await store.keepMadeKeys(ID, store.locksOf(record()), await madeNow());
        expect(record()).toStrictEqual(before);
    });

    it("THE VAULT'S COUNT MOVED BETWEEN THE MAKING AND THE KEEPING (stood in for: as the page is about to read the vault its making has just left open, the record is left as a lock elsewhere in this browser leaves it, locked and one lock more counted): such a record is written no keys, no address carries a handle, nothing is held, the tab goes back once with the failure mark and the words of a lock that overtook, AND THE PASSWORD MANAGER IS TOLD THAT THE PASSKEY MADE HERE IS OF NO USE", { timeout: 60_000 }, async () => {
        let moved = false;
        // (This document's own database, over the same rows, with the one thing that happens elsewhere: once, at the
        // first read of alice's record after this visit's making wrote its last, the opening, which is the read of
        // the writer that keeps the keys.)
        vi.stubGlobal(
            "indexedDB",
            fakeIndexedDBOver(rows, (id) => {
                const there = record();
                if (id !== ID || moved || !there?.provisional || there.cache === undefined) return;
                moved = true;
                const { cache: _open, proved: _proved, ...rest } = there;
                rows.set(ID, { ...rest, locks: (there.locks ?? 0) + 1 });
            }),
        );
        await visit(true);
        expect({ moved, keys: record()?.madeKeys, left: left(), prompts, holds: holds(), dropped }).toEqual({
            moved: true,
            keys: undefined,
            left: [{ ...BACK, marks: { ...AS_IT_CAME, pk_error: "failed", pk_message: LOCKED_MEANWHILE } }],
            prompts: 1,
            holds: 0,
            dropped: [MADE_ID],
        });
    });
});

describe("a NEW account (`new=1`), and a vault of the name here that this visit does not make", () => {
    it("WHAT A SIGN-UP WITH AN INVITATION LEFT HERE (alice's vault with the mark, and her signing key beside it; her record cannot be read) GOES, because the chain said the name is no account's: the vault is made anew in this visit, the tab goes back once with the handle, and the key that sign-up kept is here no more", { timeout: 60_000 }, async () => {
        await signUpLeftHere();
        await visit(true, TYPED);
        expect({ left: left(), holds: holds(), mark: record()?.provisional, keys: ofAlice().filter(([id]) => id.startsWith("key:")) }).toEqual({ left: WITH_A_HANDLE, holds: 1, mark: true, keys: [] });
    });

    it("THE MAKING ANSWERS THAT IT OPENED A VAULT, not that it made one (stood in for: a vault of hers with no mark, which what this passkey unlocks opens, is put here while the device's sheet is up): no address carries a handle, nothing is held, the tab goes back once with the failure mark, that this browser holds the name, and this page's words, AND THE PASSWORD MANAGER IS TOLD THAT THE PASSKEY MADE HERE IS OF NO USE", { timeout: 60_000 }, async () => {
        whileAsked = () => ownVaultHere(MADE_NOW);
        await visit(true);
        expect({ left: left(), prompts, holds: holds(), dropped }).toEqual({
            left: [{ ...BACK, marks: { ...AS_IT_CAME, pk_error: "failed", pk_cause: "held", pk_message: "This browser already has a vault for alice." } }],
            prompts: 1,
            holds: 0,
            dropped: [MADE_ID],
        });
    });
});

describe("a NEW account (`new=1`) for a name THIS BROWSER ALREADY HOLDS: the visit ends before the device is asked", () => {
    it.each([
        ["HER OWN VAULT IS HERE", ownVaultHere, true],
        ["NO VAULT OF HERS IS HERE, AND HER SIGNING KEY IS", keyHere, false],
    ])("%s: the device is never asked, no passkey is made, nothing is held, what is kept here is as it was, and the tab goes back once with the failure mark and that this browser holds the name, with no words", { timeout: 60_000 }, async (_what, kept, vault) => {
        await kept();
        const before = structuredClone(ofAlice());
        await visit(true);
        // (Byte for byte: `toStrictEqual` looks into what a row keeps sealed.)
        expect({ left: left(), prompts, holds: holds(), vault: record() !== undefined, kept: ofAlice() }).toStrictEqual({
            left: [{ ...BACK, marks: { ...AS_IT_CAME, pk_error: "failed", pk_cause: "held" } }],
            prompts: 0,
            holds: 0,
            vault,
            kept: before,
        });
    });
});

describe("a passkey to take an EXISTING account over (`do=create` without `new`) is held to none of it", () => {
    it("ALICE'S OWN VAULT IS HERE, and the passkey made now opens none of its wrappers: the device is asked once, the tab goes back once with the handle, what is held under it says nothing of an account made, AND THE CHAIN IS ASKED NOTHING ABOUT THE NAME", { timeout: 60_000 }, async () => {
        await ownVaultHere();
        await visit(false);
        expect({ left: left(), prompts, holds: holds() }).toEqual({ left: WITH_A_HANDLE, prompts: 1, holds: 1 });
        expect((await described()).made).toBeUndefined();
        expect(asked).toEqual(["device"]);
    });
});
