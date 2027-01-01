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
// WHERE NO VAULT OF THE ACCOUNT IS KEPT IN THIS BROWSER, A VAULT IS MADE ONLY WITH WHAT MAKES THE KEY THE RECORD NAMES,
// and the record is asked for twice. ONCE BEFORE ANYTHING IS ASKED OF THE PERSON, where nothing is held from the
// vault's backup file either: the node refuses, and the page says so at once, asking for no passkey and no key, under
// a title that names neither (opened-with-words.ts `ownUnlockNotAsked`). That first answer decides nothing else. AND
// AGAIN ONCE WHAT IS USED IS IN HAND, which is the read that decides: the record names the key that what was used
// makes, and the vault is made; it names another key, or no key for the name, or is not read, and nothing is made,
// whatever a passkey says of itself. Each has its screen.
//
// THE PAGE ITSELF IS RUN: passkey/page.ts and its own modules, loaded by an address of its own, over the stand-in for
// the browser's database that the vault's tests share, one tab's storage, a played document (with the form a secret
// key is typed in, as the page's script makes it), a played device (its one passkey answers the input it is asked
// with 32 bytes of its own, and says the account it is for where the row has it say one), the node's answer for the
// chain's id, and the account's record as the page's one reader of it ends (cli-login/chain-record.ts `readRecord`,
// stood in for here; what the node's answers come to there is held on the service's own bytes in
// cli-login/chain-record.test.ts).
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import { userIdFor } from "./passkey/labels";
import { exportedSecretKey } from "./passkey/secret-key";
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

/** A secret key as it is typed: its 52 characters, of no account. */
const TYPED = exportedSecretKey(new Uint8Array(32).fill(0x5a));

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

/**
 * How the read of alice's record ends: the node refuses it, not knowing this browser; it fails; it has no key
 * record for the name; or her two keys with their numbers.
 */
type Node = "refuses" | "fails" | "no key record" | { owner: KeySpec; active: KeySpec };

/** Everything this browser keeps for the vault's origin. */
let rows: Map<string, unknown>;
let elements: Map<string, Played>;
/** Where the page sent the tab, in turn. */
let went: string[];
/** How often the device was asked for its passkey, and the node for alice's record. */
let prompts: number;
let chainAsked: number;
/** What the node answers; a list: what it answers each time it is asked, in turn, and its last from then on. */
let node: Node | Node[];
/** The account the device's passkey says it is for (its user id); it says nothing where none is given. */
let says: string | undefined;
/** How many pages this tab has opened. */
let loads: number;

vi.mock("./cli-login/chain-record", async (original) => {
    const real = await original<typeof import("./cli-login/chain-record")>();
    const readRecord: typeof real.readRecord = async () => {
        ++chainAsked;
        const now = Array.isArray(node) ? node[Math.min(chainAsked, node.length) - 1] : node;
        if (now === "refuses") throw new real.NotSignedIn();
        if (now === "fails") throw new Error("the account could not be read");
        if (now === "no key record") return undefined;
        return { state: "normal", owner: { key: now.owner.key, seq: BigInt(now.owner.seq) }, active: { key: now.active.key, seq: BigInt(now.active.seq) } };
    };
    return { ...real, readRecord };
});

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
    elements = new Map();
    went = [];
    prompts = 0;
    chainAsked = 0;
    node = "refuses";
    says = undefined;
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
                    response: says ? { userHandle: userIdFor(says, bytesToHex(CHAIN)) } : {},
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
        return new Response("", { status: 404 });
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
    return passkeys.unlockWith({ credentialId: new Uint8Array(16).fill(of.id), secret: passkeys.passkeyAnswer({ first: new Uint8Array(32).fill(of.answers) })!, secretIs: "answer" });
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
    // (The key's own field: the account's name has the one before it.)
    const field = form.querySelector("#sk-field")!;
    field.value = typed;
    field.fire("input");
    form.fire("submit");
};

/**
 * The passkey page is opened for the unlock of alice's vault, with the app's page as its way back, and runs until it
 * has come to rest on a screen with a control or has sent the tab on. `typed`: whoever sent the visitor says they chose
 * the secret key, and this one is typed where the page asks for it. `keyChosen`: the sender says so (`other=1`); where
 * nothing is typed, the page comes to rest also where it has put up the form for the key.
 */
const unlockPage = async (typed?: string, keyChosen = typed !== undefined) => {
    const url = new URL(`${HERE}/passkey.html?${new URLSearchParams({ do: "vault", account: "alice", return: APP, ...(keyChosen ? { other: "1" } : {}) })}`);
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
    await vi.waitFor(() => expect(up("act") || went.length > 0 || (!typed && up("sk")), `the page says "${text("title")}: ${text("lede")}"`).toBe(true), { timeout: 20_000, interval: 5 });
};
/** What a person is shown: the words, the one control's, and whether a way back is beside it; and how often the passkey and the node were asked. */
const seen = () => ({ title: text("title"), lede: text("lede"), act: text("act"), wayBack: up("cancel"), prompts, chainAsked, went });
/** Whether the form a secret key is typed in is on the screen. */
const keyAsked = () => up("sk");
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

describe("NO VAULT OF THE ACCOUNT IS KEPT IN THIS BROWSER: the node is asked once before anything is asked of the person, and the record is read again once what is used is in hand. A vault is made only with what makes the key the record names", () => {
    /** The screens where the record was read after the passkey and names another key; and where that read failed, which is no refusal. */
    const NOT_ITS_KEY = {
        title: "Not a key this passkey makes",
        lede: "The signing key alice has on the network is not one this passkey makes. Sign in to alice the way it was set up.",
        act: "Use your passkey",
        wayBack: true,
        prompts: 1,
        chainAsked: 2,
        went: [],
    };
    const NOT_READ = {
        title: "This passkey could not be checked",
        lede: "alice's keys could not be read from the network just now, so the vault was not opened.",
        act: "Use your passkey",
        wayBack: true,
        prompts: 1,
        chainAsked: 2,
        went: [],
    };
    /** What the device's passkey says of itself in a row: that it is alice's, or nothing. */
    const SAYS = ["alice", undefined];
    /** A secret of alice's vault is held in this browser, as her vault's backup file leaves it once it is read here. */
    const fileHeld = async () => (await import("./store")).holdRestore(ID, new Uint8Array(32).fill(5));
    /** The screen where the node refuses before anything is asked of the person: nothing was used, and the title names neither a passkey nor a key. */
    const NOT_ASKED = { ...NOT_SIGNED_IN, title: "Could not check the account", prompts: 0 };

    it("THE NODE REFUSES THE READ: the page says so BEFORE ANYTHING IS ASKED OF THE PERSON, under a title that names neither a passkey nor a key. No passkey is asked for; its one control is the way to signing in, with no way back beside it; no vault is made; and the press goes to the sign-in page and to nothing else of an address", { timeout: 60_000 }, async () => {
        await unlockPage();
        expect([seen(), record()]).toEqual([NOT_ASKED, undefined]);
        expect(await pressed()).toEqual(SIGN_IN);
    });

    it("THE NODE REFUSES THE READ, AND THE SENDER SAYS THAT THE SECRET KEY WAS CHOSEN: the same screen, word for word. THE FORM FOR THE KEY IS NOT PUT UP, and no passkey is asked for", { timeout: 60_000 }, async () => {
        await unlockPage(undefined, true);
        expect([seen(), keyAsked(), record()]).toEqual([NOT_ASKED, false, undefined]);
    });

    it("A SECRET IS HELD FROM THE VAULT'S BACKUP FILE, AND THE NODE REFUSES EVERY READ: the node is not asked first. The passkey is asked for, and one that says alice makes the vault with what is held", { timeout: 60_000 }, async () => {
        await fileHeld();
        says = "alice";
        await unlockPage();
        expect({ went, prompts, chainAsked, made: record() !== undefined }).toEqual({ went: [APP], prompts: 1, chainAsked: 1, made: true });
    });

    it.each(SAYS)("THE RECORD NAMES THE KEY THE PASSKEY MAKES (the passkey says %s): the vault is made with it, the node having been asked before the passkey and again after it, and the tab goes back to the app's page", { timeout: 60_000 }, async (label) => {
        says = label;
        node = await naming(ON_DEVICE);
        await unlockPage();
        expect({ went, prompts, chainAsked, made: record() !== undefined }).toEqual({ went: [APP], prompts: 1, chainAsked: 2, made: true });
    });

    it.each(SAYS)("THE RECORD NAMES ANOTHER KEY (the passkey says %s): NO VAULT IS MADE. The page says that her signing key is not one this passkey makes; the passkey may be used again, with the way back beside it", { timeout: 60_000 }, async (label) => {
        says = label;
        node = await naming(ANOTHER);
        await unlockPage();
        expect([seen(), record()]).toEqual([NOT_ITS_KEY, undefined]);
    });

    it.each(SAYS)("THE CHAIN HAS NO KEY RECORD FOR THE NAME (the passkey says %s): NO VAULT IS MADE. The page says that no key controls the name, and nothing of the passkey; its one control is the way back, and no other try is offered", { timeout: 60_000 }, async (label) => {
        says = label;
        node = "no key record";
        await unlockPage();
        expect([seen(), record()]).toEqual([{ title: "No key controls alice", lede: "There is no account named alice that a key controls.", act: "Back", wayBack: false, prompts: 1, chainAsked: 2, went: [] }, undefined]);
        expect(await pressed()).toEqual([APP]);
    });

    it.each(SAYS)("THE NODE FAILS, which is no refusal (the passkey says %s): the passkey is asked for, and NO VAULT IS MADE. The page says that the account's keys could not be read just now, and the passkey may be used again, with the way back beside it", { timeout: 60_000 }, async (label) => {
        says = label;
        node = "fails";
        await unlockPage();
        expect([seen(), record()]).toEqual([NOT_READ, undefined]);
    });

    it("THE NODE ANSWERS THE FIRST READ WITH THE KEY THE PASSKEY MAKES, AND REFUSES THE READ AFTER THE PASSKEY: NO VAULT IS MADE. The first answer stands in for nothing: the page says that this browser is not signed in to the network, its one control the way to signing in", { timeout: 60_000 }, async () => {
        says = "alice";
        node = [await naming(ON_DEVICE), "refuses"];
        await unlockPage();
        expect([seen(), record()]).toEqual([{ ...NOT_SIGNED_IN, chainAsked: 2 }, undefined]);
    });

    it("A SECRET KEY WAS TYPED, AND THE NODE FAILS, which is no refusal: the page says that the account's keys could not be read just now, and the key may be typed again, with the way back beside it; no passkey was asked for, and no vault is made", { timeout: 60_000 }, async () => {
        node = "fails";
        await unlockPage(TYPED);
        expect([seen(), record()]).toEqual([{ ...NOT_READ, title: "This secret key could not be checked", act: "Use your secret key", prompts: 0 }, undefined]);
    });

    it("A SECRET KEY WAS TYPED, THE NODE HAVING FAILED AT THE FIRST READ, AND THE NODE REFUSES THE READ AFTER IT: nothing is known of the key but that; the page says that this browser is not signed in to the network, its one control the way to signing in; no vault is made", { timeout: 60_000 }, async () => {
        node = ["fails", "refuses"];
        await unlockPage(TYPED);
        expect([seen(), record()]).toEqual([{ ...NOT_SIGNED_IN, title: "This secret key could not be checked", prompts: 0, chainAsked: 2 }, undefined]);
        expect(await pressed()).toEqual(SIGN_IN);
    });

    it("A SECRET KEY WAS TYPED, AND THE RECORD NAMES ANOTHER KEY: it is not this account's secret key, and that is said; the key may be typed again, with the way back beside it; no vault is made", { timeout: 60_000 }, async () => {
        node = await naming(ANOTHER);
        await unlockPage(TYPED);
        expect([seen(), record()]).toEqual([{ title: "Not this account's secret key", lede: "That secret key is not alice's.", act: "Use your secret key", wayBack: true, prompts: 0, chainAsked: 2, went: [] }, undefined]);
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
