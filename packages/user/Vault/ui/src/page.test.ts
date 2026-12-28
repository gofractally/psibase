// @vitest-environment node
// WHAT THE VAULT'S OWN PAGE DRAWS OF AN ACCOUNT'S VAULT (page.ts `render`, `act`), by what this browser keeps under the
// account's name: no record, the account's own vault open or locked, and a vault that carries the mark of a new
// account's making (store.ts `VaultRecord.provisional`).
//
// A VAULT THAT CARRIES THE MARK IS NOBODY'S YET, AND THE PAGE SAYS OF IT WHAT AN APP IS TOLD (session.ts
// `ownStateOf`): open or locked, it is drawn as where the name has no vault, and a request of an app's that is on the
// page is carried no further than it is there. ONE THING DIFFERS: a backup file is asked for only where no record is
// kept, since where one is kept the form takes a file only as that record's own (session.ts `restoreVault`).
//
// THE PAGE ITSELF IS RUN: page.ts and its own modules, over the stand-in for the browser's database that the vault's
// tests share (browser.testkit.ts), a played document (an element for every id that is asked for), and the node's
// answer for the chain's id.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import { accountNumber } from "./derive";
import { vaultPageWords } from "./opened-with-words";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import type { VaultRecord } from "./store";
import { type OpenedHow, openVault } from "./vault.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const ID = `${bytesToHex(CHAIN)}:alice`;
const HERE = "https://vault.net.example";
/** The app's page the visit came from, and goes back to. */
const APP = "https://notes.net.example/";

/** An element of the page, as far as the page's script uses one. */
interface Played {
    textContent: string;
    hidden: boolean;
    dataset: Record<string, string>;
    href: string;
    replaceChildren: (...children: (string | { textContent: string })[]) => void;
    addEventListener: (type: string, heard: () => void) => void;
}

/** Everything this browser keeps for the vault's origin, as its storage keeps it. */
let rows: Map<string, unknown>;
let elements: Map<string, Played>;
/** What the page listens with, by the element's id and the event. */
let heard: Map<string, () => void>;
/** Where the page sent the visit, in turn. */
let went: string[];
/** How often the page asked for its buttons: twice for each action it runs, as the action begins and as it is through (page.ts `busy`). */
let looked: number;
let page: { title: string };

const played = (id: string): Played => {
    const el: Played = {
        textContent: "",
        hidden: false,
        dataset: {},
        href: "",
        replaceChildren: (...children) => {
            el.textContent = children.map((child) => (typeof child === "string" ? child : child.textContent)).join("");
        },
        addEventListener: (type, listener) => void heard.set(`${id} ${type}`, listener),
    };
    return el;
};

beforeEach(() => {
    vi.resetModules();
    rows = new Map();
    elements = new Map();
    heard = new Map();
    went = [];
    looked = 0;
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(rows));
    const kept = new Map<string, string>();
    // (The vault's own storage: its window is the top one.)
    const window: Record<string, unknown> = {
        sessionStorage: { setItem: (name: string, value: string) => void kept.set(name, value), getItem: (name: string) => kept.get(name) ?? null, removeItem: (name: string) => void kept.delete(name) },
    };
    window.top = window;
    vi.stubGlobal("window", window);
    page = Object.assign(fakeJar().document(), {
        title: "",
        getElementById: (id: string) => elements.get(id) ?? elements.set(id, played(id)).get(id),
        createElement: () => ({ textContent: "" }),
        querySelectorAll: () => {
            looked += 1;
            return [];
        },
    });
    vi.stubGlobal("document", page);
    vi.stubGlobal("fetch", async (url: string) => (url === "/common/chainid" ? new Response(JSON.stringify(bytesToHex(CHAIN))) : new Response("", { status: 404 })));
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

const record = () => rows.get(ID) as VaultRecord | undefined;
/**
 * A vault under alice's name, made as `how` says by what a passkey makes for her (passkey/ops.ts `openVaultWith`), open,
 * its opening stamped with her present epoch as an unlock stamps it (a page of the vault locks, as it starts, a vault
 * that was opened before that: own-page.ts); `locked`: locked since.
 */
const made = async (how: OpenedHow, locked: boolean) => {
    const session = await import("./session");
    const store = await import("./store");
    const { presentEpoch } = await import("./enter/epoch");
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(0x2a));
    const n = accountNumber("alice");
    const stamp = presentEpoch("alice");
    expect(await openVault(session, store, "alice", vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(0x2a), { ...how, derived: vaultSecretOf(CHAIN, root, n), stamp })).toBe("created");
    if (locked) await store.lock(ID, false);
};
/** The account's own vault, from its making: by a passkey that was found to be the account's. */
const own = async (locked: boolean) => {
    await made({ foundOwn: true }, locked);
    expect(record()?.provisional).toBeUndefined();
};
/** A vault as a new account's making leaves it: the mark standing. */
const marked = async (locked: boolean, byKey = false) => {
    await made({ forNewAccount: true, byKey }, locked);
    expect(record()).toMatchObject({ provisional: true, ...(byKey ? { byKey: true } : {}) });
};
/** A request of the app `notes` to destroy keys of alice's in it, as the vault's door keeps one for the page; its id. */
const request = async () => (await import("./store")).putTicket({ kind: "destroy", vault: ID, account: "alice", service: "notes", seed: "main" });

const el = (id: string) => elements.get(id);
const text = (id: string) => el(id)?.textContent ?? "";
/** The words of an element that is on the screen; none where it is hidden. */
const shown = (id: string) => (el(id)?.hidden === false ? text(id) : "");

/** The page is opened for alice, from the app's page, and runs until it has drawn. The address it was opened at. */
const opened = async (params: Record<string, string> = {}) => {
    const search = `?${new URLSearchParams({ account: "alice", return: APP, ...params })}`;
    const href = `${HERE}/${search}`;
    vi.stubGlobal("location", {
        protocol: "https:",
        host: "vault.net.example",
        hostname: "vault.net.example",
        origin: HERE,
        pathname: "/",
        search,
        href,
        assign: (to: string) => void went.push(to),
        replace: (to: string) => void went.push(to),
    });
    vi.resetModules();
    await import("./page");
    await vi.waitFor(() => expect(text("title")).not.toBe(""), { timeout: 5000, interval: 5 });
    return href;
};
/**
 * The page's main button is pressed, and the page is through with it: the action it ran has given the buttons back
 * (page.ts `run`), and where the page draws itself again after an action it has drawn (a drawing begins with the
 * host's name and ends past the title: both are taken away first).
 */
const pressed = async () => {
    for (const id of ["host", "title"]) el(id)!.textContent = "";
    const before = looked;
    heard.get("act click")!();
    await vi.waitFor(() => expect(looked).toBe(before + 2), { timeout: 5000, interval: 5 });
    if (text("host")) await vi.waitFor(() => expect(text("title")).not.toBe(""), { timeout: 5000, interval: 5 });
};

/** The buttons under the state, by the ids the page's file gives them (index.html). */
const OFFERS = ["show-backup", "show-open", "show-restore", "lock"];
/** What a person is shown. */
const drawn = () => ({
    tab: page.title,
    title: text("title"),
    state: [el("state")?.dataset.state, text("state-text")],
    lede: shown("lede"),
    notice: text("notice"),
    act: shown("act"),
    offered: OFFERS.filter((id) => el(id)?.hidden === false),
    back: shown("back"),
    list: [text("opened-with"), text("lost")],
});

/** The page's words where what opens the vault is a passkey (opened-with-words.ts). */
const said = vaultPageWords(false);
const LIST = [said.openedWith, said.lost];
const NO_VAULT = {
    tab: "Vault · No vault yet",
    title: "Vault",
    state: ["none", "No vault yet"],
    lede: "This account's vault is made with its passkey, the one you sign in with. It holds the keys apps use for you.",
    notice: "",
    act: "Continue with your passkey",
    offered: ["show-restore"],
    back: "Back",
    list: LIST,
};
/** As no vault is drawn, and no backup file asked for. */
const NOBODYS_YET = { ...NO_VAULT, offered: [] };
const OWN_OPEN = {
    tab: "Vault · Unlocked",
    title: "Vault",
    state: ["unlocked", "Unlocked"],
    lede: "Apps you use on this browser can ask this vault for signatures with their own keys. It stays unlocked until you lock it or sign out.",
    notice: "",
    act: "",
    offered: ["show-backup", "lock"],
    back: "Continue to notes.net.example",
    list: LIST,
};
const OWN_LOCKED = {
    tab: "Vault · Locked",
    title: "Vault",
    state: ["locked", "Locked"],
    lede: said.locked.lede,
    notice: "",
    act: said.locked.act,
    offered: ["show-backup", "show-open"],
    back: "Back",
    list: LIST,
};

describe("NO VAULT, AND THE ACCOUNT'S OWN VAULT: each is drawn as itself", () => {
    it("NO RECORD under the name: \"No vault yet\", the passkey's button, and a backup file is asked for", async () => {
        await opened();
        expect(drawn()).toEqual(NO_VAULT);
    });

    it("THE ACCOUNT'S OWN VAULT, OPEN: \"Unlocked\", its backup and its lock, and the way back says where it goes on to", async () => {
        await own(false);
        await opened();
        expect(drawn()).toEqual(OWN_OPEN);
    });

    it("THE ACCOUNT'S OWN VAULT, LOCKED: \"Locked\", the unlock's button, its backup, and its backup file opens it", async () => {
        await own(true);
        await opened();
        expect(drawn()).toEqual(OWN_LOCKED);
    });
});

describe("A VAULT THAT CARRIES THE MARK IS DRAWN AS NO VAULT IS, word for word, EXCEPT THAT NO BACKUP FILE IS ASKED FOR", () => {
    it.each<[string, () => Promise<void>]>([
        ["OPEN", () => marked(false)],
        ["LOCKED", () => marked(true)],
        ["OPEN, and its record says the account's secret key opened it last: the page's list says \"passkey\" all the same", () => marked(false, true)],
    ])("the marked vault %s", async (_what, kept) => {
        await kept();
        await opened();
        expect(drawn()).toEqual(NOBODYS_YET);
    });
});

describe("A REQUEST OF AN APP'S THAT IS ON THE PAGE (here: to destroy keys)", () => {
    it("THE ACCOUNT'S OWN VAULT, OPEN: the page is the request's, with its own button", async () => {
        await own(false);
        await opened({ destroy: await request() });
        expect(drawn()).toEqual({ ...OWN_OPEN, title: "Destroy keys", lede: said.destroy("notes", "main"), act: "Destroy these keys", offered: [], back: "Back" });
    });

    it.each<[string, () => Promise<void>, string[]]>([
        ["NO RECORD under the name", async () => undefined, NO_VAULT.offered],
        ["A VAULT THAT CARRIES THE MARK, OPEN", () => marked(false), []],
        ["A VAULT THAT CARRIES THE MARK, LOCKED", () => marked(true), []],
    ])("%s: the page is drawn as with no request, and its button goes to the passkey as it does where there is no vault, to come back to this address", async (_what, kept, offered) => {
        await kept();
        const here = await opened({ destroy: await request() });
        expect(drawn()).toEqual({ ...NO_VAULT, offered });
        await pressed();
        expect(went).toEqual([`/passkey.html?${new URLSearchParams({ do: "vault", account: "alice", return: here })}`]);
    });
});
