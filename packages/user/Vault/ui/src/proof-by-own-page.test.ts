// @vitest-environment node
// WHERE THE PROOF THAT A PASSKEY WAS JUST USED IS LEFT (store.ts `proved`): at the vault's unlock on the passkey page
// (passkey/page.ts `openVault`), ONLY WHERE THE VAULT'S OWN PAGE ASKED FOR IT, by its note (page.ts `hereWith`;
// go-mark.ts `takeAsked`).
//
// The vault's own page does one thing at a time that needs the passkey used anew (a recovery phrase shown or brought
// in, an app's keys destroyed, a backup file made): the visitor presses for it there, goes to use the passkey, and
// comes back. The page's own sentence says the passkey will be asked for. So the use of a passkey counts for that one
// thing only where it followed the press: for the account the page is for, on the way back to the page's own address
// for that very thing, once. An address says nothing of who wrote it.
//
// BOTH PAGES ARE RUN, in one tab: page.ts and passkey/page.ts with their own modules, each loaded by an address of its
// own, over one stand-in for the browser's database, one tab's storage, a played document, a played device (its one
// passkey answers the input it is asked with 32 bytes of its own) and the node's answer for the chain's id.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "./browser.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const NETWORK = "net.example";
const HERE = `https://vault.${NETWORK}`;
/** The app's page the visit came from. */
const APP = `https://notes.${NETWORK}/`;
const idOf = (account: string) => `${bytesToHex(CHAIN)}:${account}`;
/** The device's one passkey: the number its id is made of, and the number its answer is made of. */
const PASSKEY = { id: 0x09, answers: 0x2a };

/** An element of a page, as far as the pages' scripts use one. */
interface Played {
    textContent: string;
    hidden: boolean;
    dataset: Record<string, string>;
    href: string;
    children: unknown[];
    replaceChildren: (...children: unknown[]) => void;
    addEventListener: (type: string, heard: () => void) => void;
    focus: () => void;
}

/** Everything this browser keeps for the vault's origin. */
let rows: Map<string, unknown>;
/** What this tab keeps for the vault's origin (its sessionStorage). */
let tab: Map<string, string>;
/** The document of the page that is open, and what that page listens with (by the element's id and the event). */
let elements: Map<string, Played>;
let heard: Map<string, () => void>;
/** Where a page sent the tab, in turn. */
let went: string[];
/** How often the device was asked for its passkey. */
let prompts: number;
/** How many pages this tab has opened. */
let loads: number;

const played = (id: string): Played => {
    const el: Played = {
        textContent: "",
        hidden: false,
        dataset: {},
        href: "",
        children: [],
        replaceChildren: (...children) => void (el.children = children),
        addEventListener: (type, listener) => void heard.set(`${id} ${type}`, listener),
        focus: () => undefined,
    };
    return el;
};

beforeEach(() => {
    vi.resetModules();
    rows = new Map();
    tab = new Map();
    elements = new Map();
    heard = new Map();
    went = [];
    prompts = 0;
    loads = 0;
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(rows));
    const window: Record<string, unknown> = {
        sessionStorage: { setItem: (name: string, value: string) => void tab.set(name, value), getItem: (name: string) => tab.get(name) ?? null, removeItem: (name: string) => void tab.delete(name) },
        PublicKeyCredential: {},
        addEventListener: () => undefined,
    };
    // (The vault's own pages: each is the top of its tab.)
    window.top = window;
    vi.stubGlobal("window", window);
    vi.stubGlobal("navigator", {
        credentials: {
            get: async () => {
                prompts += 1;
                return {
                    rawId: new Uint8Array(16).fill(PASSKEY.id).buffer,
                    response: {},
                    getClientExtensionResults: () => ({ prf: { results: { first: new Uint8Array(32).fill(PASSKEY.answers) } } }),
                };
            },
        },
    });
    vi.stubGlobal(
        "document",
        // (Its cookies are the jar the vault's tests share, browser.testkit.ts.)
        Object.assign(fakeJar().document(), {
            title: "",
            getElementById: (id: string) => elements.get(id) ?? elements.set(id, played(id)).get(id),
            createElement: () => ({ textContent: "" }),
            querySelectorAll: () => [],
        }),
    );
    vi.stubGlobal("fetch", async (url: string) => (url === "/common/chainid" ? new Response(JSON.stringify(bytesToHex(CHAIN))) : new Response("", { status: 404 })));
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** The tab is at `address`, with a new document: what a page that is loaded there finds. */
const at = (address: string) => {
    const url = new URL(address);
    elements = new Map();
    heard = new Map();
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
    // (A page that takes a word out of its own address: the address is then the one it wrote.)
    vi.stubGlobal("history", { state: null, replaceState: (_state: unknown, _title: string, to: URL | string) => void Object.assign(location, { href: new URL(String(to), url).href, search: new URL(String(to), url).search }) });
};

const text = (id: string) => elements.get(id)?.textContent ?? "";
/** What the page that is open shows of its one thing: its title, its notice, and how many words of a phrase. */
const shown = () => ({ title: text("title"), notice: text("notice"), words: elements.get("words")?.children.length ?? 0 });

/** The vault's own page is opened at `address` and runs until it has drawn. */
const vaultPage = async (address: string) => {
    at(address);
    await import(/* @vite-ignore */ `./page?load=${++loads}`);
    await vi.waitFor(() => expect(text("title")).not.toBe(""), { timeout: 5000, interval: 5 });
};
/** The page's main button is pressed. */
const pressed = () => heard.get("act click")!();
/** The passkey page is opened at `address` and runs until it has sent the tab on; where to. */
const passkeyPage = async (address: string) => {
    at(address);
    const before = went.length;
    await import(/* @vite-ignore */ `./passkey/page?load=${++loads}`);
    await vi.waitFor(() => expect(went.length, `the passkey page says "${text("title")}: ${text("lede")}"`).toBe(before + 1), { timeout: 20_000, interval: 5 });
    return went[before];
};

/**
 * The account's own vault in this browser, made with the device's passkey as it is made for a passkey that was found
 * to be the account's (passkey/ops.ts `openVaultWith`), and open; `locked`: locked since.
 */
const vaultOf = async (account: string, locked: boolean) => {
    const passkeys = await import("./passkey/passkey");
    const ops = await import("./passkey/ops");
    const kept = await passkeys.unlockWith({ credentialId: new Uint8Array(16).fill(PASSKEY.id), secret: passkeys.passkeySecret({ first: new Uint8Array(32).fill(PASSKEY.answers) })!, secretIs: "passkey" });
    try {
        expect(await ops.openVaultWith(kept, account, false, await ops.unlockBegins(account), false, false, false, true)).toBe("created");
    } finally {
        kept.wipe();
    }
    if (locked) await (await import("./store")).lock(idOf(account), false);
};
/** Whether the account's vault is open here, and whether the proof that its passkey was just used is there. */
const vault = async (account: string) => {
    const store = await import("./store");
    const v = await store.recall(idOf(account));
    v?.fill(0);
    return { open: v !== undefined, proved: await store.isProved(idOf(account)) };
};
/**
 * The address of the vault's own page for alice, with a request of the app `notes` on it to show the recovery phrase
 * of its keys "main", as the vault's door keeps such a request for the page (store.ts `putTicket`).
 */
const askedToShow = async () =>
    `${HERE}/?${new URLSearchParams({ account: "alice", export: await (await import("./store")).putTicket({ kind: "export", vault: idOf("alice"), account: "alice", service: "notes", seed: "main" }), return: APP })}`;
/** The address of the passkey page for the vault's unlock. */
const unlockAt = (params: Record<string, string>) => `${HERE}/passkey.html?${new URLSearchParams({ do: "vault", ...params })}`;

describe("THE VAULT'S OWN PAGE ASKS: the visitor pressed there for a recovery phrase to be shown", () => {
    it("the passkey is used once on the way; its use is the proof; and the page, come back to, shows the phrase with no second passkey", { timeout: 60_000 }, async () => {
        await vaultOf("alice", false);
        const page = await askedToShow();
        await vaultPage(page);
        pressed();
        await vi.waitFor(() => expect(went).toHaveLength(1), { timeout: 5000, interval: 5 });

        const back = await passkeyPage(went[0]);
        expect({ prompts, back, ...(await vault("alice")) }).toEqual({ prompts: 1, back: `${page}&go=show`, open: true, proved: true });

        await vaultPage(back);
        await vi.waitFor(() => expect({ ...shown(), went: went.length, prompts }).toEqual({ title: "Recovery phrase", notice: "", words: 24, went: 2, prompts: 1 }), { timeout: 5000, interval: 5 });
    });
});

describe("AN ADDRESS ALONE ASKS FOR NO PROOF: `fresh=1` in the passkey page's address, and no note of the vault's own page", () => {
    it("the passkey opens the vault, as by an address that says nothing, AND NO PROOF IS LEFT", { timeout: 60_000 }, async () => {
        await vaultOf("alice", true);
        const page = await askedToShow();
        const back = await passkeyPage(unlockAt({ account: "alice", fresh: "1", return: `${page}&go=show` }));
        expect({ prompts, back, ...(await vault("alice")) }).toEqual({ prompts: 1, back: `${page}&go=show`, open: true, proved: false });
    });

    it("AND THE VAULT'S OWN PAGE, come to from there, shows nothing at the press: it asks for the passkey, as its sentence says", { timeout: 60_000 }, async () => {
        await vaultOf("alice", true);
        const page = await askedToShow();
        await vaultPage(await passkeyPage(unlockAt({ account: "alice", fresh: "1", return: `${page}&go=show` })));
        pressed();
        await vi.waitFor(() => expect({ ...shown(), went: went.slice(1) }).toEqual({ title: "Show a recovery phrase", notice: "", words: 0, went: [unlockAt({ account: "alice", return: `${page}&go=show`, fresh: "1" })] }), { timeout: 5000, interval: 5 });
    });
});

describe("THE VAULT'S OWN PAGE ASKED FOR ONE THING, AND THE ADDRESS IS FOR ANOTHER: no proof", () => {
    it("THE WAY BACK NAMES ANOTHER ACTION than the one the visitor pressed for", { timeout: 60_000 }, async () => {
        await vaultOf("alice", false);
        await vaultPage(await askedToShow());
        pressed();
        await vi.waitFor(() => expect(went).toHaveLength(1), { timeout: 5000, interval: 5 });

        await passkeyPage(unlockAt({ account: "alice", fresh: "1", return: `${HERE}/?${new URLSearchParams({ account: "alice", return: APP, go: "backup" })}` }));
        expect(await vault("alice")).toEqual({ open: true, proved: false });
    });

    it("THE ADDRESS NAMES ANOTHER ACCOUNT than the one the visitor pressed for: that account's vault is opened, and no proof is left at either", { timeout: 60_000 }, async () => {
        await vaultOf("alice", false);
        await vaultOf("bob", true);
        await vaultPage(await askedToShow());
        pressed();
        await vi.waitFor(() => expect(went).toHaveLength(1), { timeout: 5000, interval: 5 });

        await passkeyPage(unlockAt({ account: "bob", fresh: "1", return: new URL(went[0]).searchParams.get("return")! }));
        expect({ alice: await vault("alice"), bob: await vault("bob") }).toEqual({ alice: { open: true, proved: false }, bob: { open: true, proved: false } });
    });
});

describe("THE VAULT'S OWN PAGE ASKED, AND THE ADDRESS DOES NOT SAY `fresh=1`", () => {
    it("the vault is opened as by any address that does not say it: no proof, with the page's note there", { timeout: 60_000 }, async () => {
        await vaultOf("alice", true);
        await vaultPage(await askedToShow());
        pressed();
        await vi.waitFor(() => expect(went).toHaveLength(1), { timeout: 5000, interval: 5 });

        await passkeyPage(unlockAt({ account: "alice", return: new URL(went[0]).searchParams.get("return")! }));
        expect(await vault("alice")).toEqual({ open: true, proved: false });
    });
});

describe("ASKED ONCE", () => {
    it("the address the vault's own page wrote, opened a second time once the proof was used, leaves no proof", { timeout: 60_000 }, async () => {
        await vaultOf("alice", false);
        await vaultPage(await askedToShow());
        pressed();
        await vi.waitFor(() => expect(went).toHaveLength(1), { timeout: 5000, interval: 5 });
        await passkeyPage(went[0]);
        // (The proof is used, as the page's one thing uses it: store.ts `takeProved`.)
        expect(await (await import("./store")).takeProved(idOf("alice"))).toBe(true);

        await passkeyPage(went[0]);
        expect({ prompts, ...(await vault("alice")) }).toEqual({ prompts: 2, open: true, proved: false });
    });
});
