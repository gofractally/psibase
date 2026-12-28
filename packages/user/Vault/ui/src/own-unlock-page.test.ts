// @vitest-environment node
// WHAT THE VAULT'S OWN UNLOCK SAYS AND OFFERS WHERE IT NEEDS THE ACCOUNT'S RECORD AND DOES NOT GET IT (passkey/page.ts
// `openVault`; opened-with-words.ts `ownUnlockSays`), by which way the read failed.
//
// The unlock reads the account's record through the vault's own host where the vault has something to give a passkey
// that opens none of its wrappers, and at a vault that carries the mark of a new account's making. A read that fails is
// one of two things. THE NODE REFUSED IT, not knowing this browser: the page says that this browser is not signed in to
// the network, and its ONE control is the way to signing in: no other try, which would ask the same and be refused the
// same, and no way back beside it. Or IT COULD NOT BE ASKED: the page says so, and the passkey may be used again.
//
// WHERE NO VAULT OF THE ACCOUNT IS KEPT IN THIS BROWSER the page reads the record once what is used is in hand. The
// record names the key that what was used makes: the vault is made. It names another key, and what was used does not
// say the account: nothing is made, and that is said. A SECRET KEY THAT WAS TYPED says nothing of whose it is, so
// where the record is not read nothing is known of it: the same two screens, by which way the read failed, and no
// vault.
//
// THE PAGE ITSELF IS RUN: passkey/page.ts and its own modules, loaded by an address of its own, over the stand-in for
// the browser's database that the vault's tests share, one tab's storage, a played document (with the form a secret
// key is typed in, as the page's script makes it), a played device (its one passkey answers the input it is asked
// with 32 bytes of its own) and the node's answers for the chain's id and for the account's record.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import type { KeySpec } from "./passkey/wire";
import type { VaultRecord } from "./store";

const CHAIN = new Uint8Array(32).fill(7);
const NETWORK = "net.example";
const HERE = `https://vault.${NETWORK}`;
/** The app's page the visit came from, which the address names as its way back. */
const APP = `https://notes.${NETWORK}/`;
const ID = `${bytesToHex(CHAIN)}:alice`;
/** The device's one passkey, and another that is not on it: the number each one's id is made of, and the number its answer is made of. */
const ON_DEVICE = { id: 0x09, answers: 0x2a };
const ANOTHER = { id: 0x0b, answers: 0x3c };

/** A secret key as it is typed: 128 hex characters, of no account. */
const TYPED = "5a".repeat(64);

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
    listeners: Record<string, ((event: { preventDefault(): void }) => void)[]>;
    setAttribute: () => void;
    removeAttribute: () => void;
    addEventListener: (kind: string, run: (event: { preventDefault(): void }) => void) => void;
    append: (...children: Made[]) => void;
    querySelector: (tag: string) => Made | undefined;
    focus: () => void;
    /** What a person's typing or press sets off. */
    fire: (kind: string) => void;
}

/**
 * What the node answers of alice's record: it refuses the read, not knowing this browser; it fails; or her two keys
 * with their numbers.
 */
type Node = "refuses" | "fails" | { owner: KeySpec; active: KeySpec };

/** Everything this browser keeps for the vault's origin. */
let rows: Map<string, unknown>;
let elements: Map<string, Played>;
/** Where the page sent the tab, in turn. */
let went: string[];
/** How often the device was asked for its passkey, and the node for alice's record. */
let prompts: number;
let chainAsked: number;
let node: Node;
/** How many pages this tab has opened. */
let loads: number;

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
    const el: Made = {
        tag,
        textContent: "",
        value: "",
        disabled: false,
        children: [],
        listeners: {},
        setAttribute: () => undefined,
        removeAttribute: () => undefined,
        addEventListener: (kind, run) => void (el.listeners[kind] ??= []).push(run),
        append: (...children) => void el.children.push(...children),
        querySelector: (wanted) => el.children.find((child) => child.tag === wanted),
        focus: () => undefined,
        fire: (kind) => (el.listeners[kind] ?? []).forEach((run) => run({ preventDefault: () => undefined })),
    };
    return el;
};

beforeEach(() => {
    vi.resetModules();
    rows = new Map();
    elements = new Map();
    went = [];
    prompts = 0;
    chainAsked = 0;
    node = "refuses";
    loads = 0;
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(rows));
    const tab = new Map<string, string>();
    const window: Record<string, unknown> = {
        sessionStorage: { setItem: (name: string, value: string) => void tab.set(name, value), getItem: (name: string) => tab.get(name) ?? null, removeItem: (name: string) => void tab.delete(name) },
        PublicKeyCredential: {},
        addEventListener: () => undefined,
    };
    // (The vault's own page: it is the top of its tab.)
    window.top = window;
    vi.stubGlobal("window", window);
    vi.stubGlobal("navigator", {
        credentials: {
            get: async () => {
                prompts += 1;
                return {
                    rawId: new Uint8Array(16).fill(ON_DEVICE.id).buffer,
                    response: {},
                    getClientExtensionResults: () => ({ prf: { results: { first: new Uint8Array(32).fill(ON_DEVICE.answers) } } }),
                };
            },
        },
    });
    vi.stubGlobal(
        "document",
        Object.assign(fakeJar().document(), {
            title: "",
            getElementById: (id: string) => elements.get(id) ?? elements.set(id, played()).get(id),
            createElement: made,
            querySelectorAll: () => [],
        }),
    );
    vi.stubGlobal("fetch", async (url: string) => {
        if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(CHAIN)));
        if (url !== "/proxy/auth-sig/graphql") return new Response("", { status: 404 });
        ++chainAsked;
        if (typeof node === "string") return new Response("", { status: node === "refuses" ? 401 : 503 });
        return new Response(JSON.stringify({ data: { account: { state: "Normal", ...node } } }));
    });
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const record = () => rows.get(ID) as VaultRecord | undefined;
const text = (id: string) => elements.get(id)?.textContent ?? "";
/** Whether an element is on the screen. */
const up = (id: string) => elements.get(id)?.hidden === false;

/**
 * Alice's vault in this browser, made with what the passkey `maker` makes for her, and open. `marked`: as a new
 * account's making leaves it, the mark standing; else as it is made for a passkey that was found to be hers.
 */
const vaultOf = async (maker: typeof ON_DEVICE, marked: boolean) => {
    const ops = await import("./passkey/ops");
    const kept = await unlockedBy(maker);
    try {
        expect(await ops.openVaultWith(kept, "alice", false, await ops.unlockBegins("alice"), marked, marked, false, !marked)).toBe("created");
    } finally {
        kept.wipe();
    }
    expect(record()?.provisional).toBe(marked ? true : undefined);
};
/** What the passkey `of` unlocks on this chain; whoever asks wipes it. */
const unlockedBy = async (of: typeof ON_DEVICE) => {
    const passkeys = await import("./passkey/passkey");
    return passkeys.unlockWith({ credentialId: new Uint8Array(16).fill(of.id), secret: passkeys.passkeySecret({ first: new Uint8Array(32).fill(of.answers) })!, secretIs: "passkey" });
};
/** Alice's record as the chain has it where her keys are those the passkey `of` makes. */
const naming = async (of: typeof ON_DEVICE): Promise<Node> => {
    const ops = await import("./passkey/ops");
    const kept = await unlockedBy(of);
    try {
        return ops.publicKeys(kept, "alice", 0n, 0n);
    } finally {
        kept.wipe();
    }
};

/** The form a secret key is typed in is on the screen: `typed` is typed into its field, and the form is sent. */
const typeKey = async (typed: string) => {
    const shown = () => (up("sk") ? (elements.get("sk")?.children[0] as Made | undefined) : undefined);
    await vi.waitFor(() => expect(shown(), `the page says "${text("title")}: ${text("lede")}"`).toBeDefined(), { timeout: 20_000, interval: 5 });
    const form = shown()!;
    const field = form.querySelector("input")!;
    field.value = typed;
    field.fire("input");
    form.fire("submit");
};

/**
 * The passkey page is opened for the unlock of alice's vault, with the app's page as its way back, and runs until it
 * has come to rest on a screen with a control or has sent the tab on. `typed`: whoever sent the visitor says they chose
 * the secret key, and this one is typed where the page asks for it.
 */
const unlockPage = async (typed?: string) => {
    const url = new URL(`${HERE}/passkey.html?${new URLSearchParams({ do: "vault", account: "alice", return: APP, ...(typed ? { other: "1" } : {}) })}`);
    elements = new Map();
    const location = {
        protocol: url.protocol,
        host: url.host,
        hostname: url.hostname,
        origin: url.origin,
        pathname: url.pathname,
        search: url.search,
        href: url.href,
        assign: (to: string) => void went.push(new URL(to, url).href),
        replace: (to: string) => void went.push(new URL(to, url).href),
    };
    vi.stubGlobal("location", location);
    vi.stubGlobal("history", { state: null, replaceState: () => undefined });
    await import(/* @vite-ignore */ `./passkey/page?load=${++loads}`);
    if (typed) await typeKey(typed);
    await vi.waitFor(() => expect(up("act") || went.length > 0, `the page says "${text("title")}: ${text("lede")}"`).toBe(true), { timeout: 20_000, interval: 5 });
};
/** What a person is shown: the words, the one control's, and whether a way back is beside it; and how often the passkey and the node were asked. */
const seen = () => ({ title: text("title"), lede: text("lede"), act: text("act"), wayBack: up("cancel"), prompts, chainAsked, went });
/** The page's control is pressed; where the tab is sent. */
const pressed = async () => {
    elements.get("act")?.onclick?.();
    await vi.waitFor(() => expect(went).toHaveLength(1), { timeout: 5000, interval: 5 });
    return went;
};

const NOT_SIGNED_IN = {
    title: "This passkey could not be checked",
    lede: "This browser is not signed in to net.example, so alice cannot be checked with the network. Sign in to alice first.",
    act: "Sign in to alice",
    wayBack: false,
    prompts: 1,
    chainAsked: 1,
    went: [],
};
const SIGN_IN = [`https://supervisor.${NETWORK}/sign-in.html`];

describe("AN OPEN VAULT THAT THE PASSKEY AT HAND OPENS NO WRAPPER OF: the unlock needs the account's record to tell whose the passkey is", () => {
    it("THE NODE REFUSES THE READ: the page says that this browser is not signed in to the network; ITS ONE CONTROL IS THE WAY TO SIGNING IN, with no way back beside it and no other try; the vault's record is as it was; and the press goes to the sign-in page and to nothing else of an address", { timeout: 60_000 }, async () => {
        await vaultOf(ANOTHER, false);
        const before = structuredClone(record());
        await unlockPage();
        expect([seen(), record()]).toEqual([NOT_SIGNED_IN, before]);
        expect(await pressed()).toEqual(SIGN_IN);
    });

    it("THE NODE FAILS, which is no refusal: the page says that the account's keys could not be read just now, and the passkey may be used again, with the way back beside it, as before", { timeout: 60_000 }, async () => {
        await vaultOf(ANOTHER, false);
        node = "fails";
        await unlockPage();
        expect(seen()).toEqual({
            title: "This passkey could not be checked",
            lede: "alice's keys could not be read from the network just now, so the vault was not opened.",
            act: "Use your passkey",
            wayBack: true,
            prompts: 1,
            chainAsked: 1,
            went: [],
        });
    });
});

describe("NO VAULT OF THE ACCOUNT IS KEPT IN THIS BROWSER: the page reads the account's record once what is used is in hand", () => {
    it("A SECRET KEY WAS TYPED, AND THE NODE REFUSES THE READ: nothing is known of the key but that; the page says that this browser is not signed in to the network, its one control the way to signing in; no passkey was asked for, and no vault is made", { timeout: 60_000 }, async () => {
        await unlockPage(TYPED);
        expect([seen(), record()]).toEqual([{ ...NOT_SIGNED_IN, title: "This secret key could not be checked", prompts: 0 }, undefined]);
        expect(await pressed()).toEqual(SIGN_IN);
    });

    it("A SECRET KEY WAS TYPED, AND THE NODE FAILS, which is no refusal: the page says that the account's keys could not be read just now, and the key may be typed again, with the way back beside it, as before; no vault is made", { timeout: 60_000 }, async () => {
        node = "fails";
        await unlockPage(TYPED);
        expect([seen(), record()]).toEqual([
            {
                title: "This secret key could not be checked",
                lede: "alice's keys could not be read from the network just now, so the vault was not opened.",
                act: "Use your secret key",
                wayBack: true,
                prompts: 0,
                chainAsked: 1,
                went: [],
            },
            undefined,
        ]);
    });

    it("THE RECORD NAMES THE KEY THE PASSKEY MAKES: the vault is made with it, nothing more is asked, and the tab goes back to the app's page, as before", { timeout: 60_000 }, async () => {
        node = await naming(ON_DEVICE);
        await unlockPage();
        expect({ went, prompts, chainAsked, made: record() !== undefined }).toEqual({ went: [APP], prompts: 1, chainAsked: 1, made: true });
    });

    it("THE RECORD NAMES ANOTHER KEY, and the passkey does not say the account: not this account's passkey, which may be used again, with the way back beside it, as before; no vault is made", { timeout: 60_000 }, async () => {
        node = await naming(ANOTHER);
        await unlockPage();
        expect([seen(), record()]).toEqual([{ title: "Not this account's passkey", lede: "That passkey is not alice's.", act: "Use your passkey", wayBack: true, prompts: 1, chainAsked: 1, went: [] }, undefined]);
    });
});

describe("A VAULT THAT CARRIES THE MARK OF A NEW ACCOUNT'S MAKING: the unlock asks for the account's record before it opens anything", () => {
    it("THE NODE REFUSES THE READ: the same screen, its one control the way to signing in; the mark stands", { timeout: 60_000 }, async () => {
        await vaultOf(ON_DEVICE, true);
        await unlockPage();
        expect([seen(), record()?.provisional]).toEqual([NOT_SIGNED_IN, true]);
        expect(await pressed()).toEqual(SIGN_IN);
    });
});
