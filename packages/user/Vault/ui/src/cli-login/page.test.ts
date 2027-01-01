// @vitest-environment node
// WHAT THE PAGE THAT SIGNS A TERMINAL IN REFUSES OF WHAT IT IS GIVEN, AND WHAT IT HAS THEN NOT DONE (page.ts `sealFor`,
// `adopted`).
//
// The page hands a terminal the account's signing key, sealed for that terminal, only where what the approval is given
// with (the account's passkey, or its secret key typed in a passkey's place) makes BOTH keys the chain's record names
// for the account now: its owner key and its signing key. Where it makes neither, or one of the two, the page says
// which in words on its first screen, and NOTHING WAS DONE: nothing is posted to the terminal and the page is not on
// the screen that holds a sealed record, this browser keeps no signing key of the account, the record of its vault here
// is as it was, and the note that a terminal was handed the key is not written. So too where the chain has no record
// for the name, and where the page stops before it compares anything: this browser keeps no vault for the name; the
// account's record could not be read (the node does not know this browser, or the read failed any other way); the
// account is not in use. There the first screen also offers the one way on, a link to where the account is signed in,
// where signing in here is what mends it, and no link where it is not; AND THE DEVICE WAS ASKED NOTHING: the page stops
// before it asks for a passkey. And the other way round, so that none of this is held by a page that refuses
// everything: the passkey that makes both keys is taken, and the terminal opens what was posted to it; once for the
// account's first keys, and once where the chain's numbers for its two keys are others, and not the same for the two.
//
// WHAT "THIS BROWSER KEEPS" IS, IN THIS FILE: the rows of the vault's object store (the vaults, the signing keys and
// the notes beside them: ../store.ts) and what the window's own storage holds. Not looked at: what a passkey unlocked a
// moment ago, which is in an object store of its own (../passkey/held.ts), and the cookies. ONE REFUSAL LEAVES
// SOMETHING BEHIND, and it is no key: where a passkey gave no secret and a password was typed for it, the window's own
// storage has the note that this passkey works with a password, written as the password is taken and before any key is
// compared (../passkey/fallback.ts `secretWithoutPrf`, ../passkey/hints.ts).
//
// THE PAGE ITSELF IS RUN: page.ts and its own modules, over the stand-in for the browser's database that the vault's
// tests share (../browser.testkit.ts), a played document (an element for every id that is asked for; the form a secret
// key is typed in and the form that is posted, as the page's script makes them), a played window with a storage of its
// own, a played device (its one passkey answers the input it is asked with 32 bytes of its own, or with nothing where
// the row has it give no secret, and says the account it is for where the row has it say one; how often it was asked is
// counted), the node's answer for the chain's id, and the account's record as the page's one reader of it ends
// (chain-record.ts `readRecord`, stood in for here; what the node's answers come to there is held on the service's own
// bytes in chain-record.test.ts).
//
// THE TERMINAL IS PLAYED TOO: a one-time key of the test's own, a link as a terminal writes one and the code it shows
// for the account (cli-login-link.ts reads the one and makes the other; cli-login-link.test.ts holds both to the
// specification's vector). Nothing listens anywhere: what the page posts is what its form was sent with.
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { CLOCK_MS, fakeIndexedDBOver, fakeJar } from "../browser.testkit";
import { accountNumber } from "../derive";
import { idOfPublic } from "../keystore-codec";
import { activeSecret, ownerSecret, publicKeyHex, rootOfSeed, seedOf, vaultSecretOf, vaultWrapKey } from "../passkey/account-keys";
import { wifEncode } from "../passkey/common-lib";
import { fromB64Url, userIdFor } from "../passkey/labels";
import { exportedSecretKey, standInId } from "../passkey/secret-key";
import { openVault } from "../vault.testkit";
import { codeOf, parseLink, toB64Url } from "./cli-login-link";
import { newEphemeral, open } from "./hpke";

const CHAIN = new Uint8Array(32).fill(7);
const CHAIN_HEX = bytesToHex(CHAIN);
const NETWORK = "net.example";
const ID = `${CHAIN_HEX}:alice`;
const N = accountNumber("alice");
/** The note that a terminal was handed alice's signing key, as the vault files it (../store.ts `terminalNoteId`). WRITTEN OUT. */
const NOTE = `terminal:${CHAIN_HEX}:alice`;
/** Where on this computer the terminal listens, by its link; and where the page posts to for it. WRITTEN OUT. */
const PORT = 40123;
const TERMINAL = `http://127.0.0.1:${PORT}/cli-login`;
/** The device's clock, in seconds; a sealed record is taken by the terminal for five minutes from it. */
const NOW_S = CLOCK_MS / 1000;

/** The device's one passkey: the number its id is made of, and the number its answer is made of. */
const PASSKEY = { id: 0x09, answers: 0x2a };
/** What another passkey answers: its keys are the ones the chain names where the account's keys were replaced elsewhere. */
const ANOTHER = 0x3c;
/** 32 bytes as a secret key holds them, and as a passkey's password does: alice's, and ones that are nobody's. */
const HERS = 0x61;
const NOBODYS = 0x5a;
const held = (of: number) => new Uint8Array(32).fill(of);
/** The 32 bytes as they are typed: a secret key's 52 characters. */
const typed = (of: number) => exportedSecretKey(held(of));

/** This network's root of what a passkey answers, and of what a secret key (or a passkey's password) holds. */
const rootOfPasskey = (answers: number) => rootOfSeed(CHAIN, seedOf(CHAIN, held(answers)));
const rootOfKey = (of: number) => rootOfSeed(CHAIN, held(of));
/** The chain's numbers for alice's two keys: which owner key, and which signing key under it. Her first keys have 0 and 0. */
interface Seq {
    owner: bigint;
    active: bigint;
}
const FIRST: Seq = { owner: 0n, active: 0n };
/** Alice's two keys as `root` makes them for the numbers `seq`, each as the chain's record writes a key. */
interface Keys {
    owner: string;
    active: string;
}
const keysOf = (root: Uint8Array, seq = FIRST): Keys => ({ owner: publicKeyHex(ownerSecret(CHAIN, root, N, seq.owner)), active: publicKeyHex(activeSecret(CHAIN, root, N, seq.owner, seq.active)) });

/** What a press or a keystroke hands whoever listens for it. */
interface Happened {
    preventDefault(): void;
}
/**
 * An element of the page, as far as the page's script uses one: one it finds by its id, or one it makes (the form a
 * secret key is typed in and what is in it; the form that is posted to the terminal, and its fields).
 */
interface Played {
    tag: string;
    textContent: string;
    hidden: boolean;
    disabled: boolean;
    value: string;
    /** A field's name, where a form is posted to, and where a link leads: the page's script sets them. */
    name: string;
    action: string;
    href: string;
    children: Played[];
    /** What the script set on it by name: its id among them. */
    attributes: Record<string, string>;
    listeners: Record<string, ((event: Happened) => void)[]>;
    setAttribute: (name: string, value: string) => void;
    getAttribute: (name: string) => string | null;
    addEventListener: (kind: string, run: (event: Happened) => void) => void;
    append: (...children: Played[]) => void;
    replaceChildren: (...children: Played[]) => void;
    /** The first element inside it, however deep, of that id (`#id`). */
    querySelector: (wanted: string) => Played | undefined;
    focus: () => void;
    /** A form is sent: where to, and its fields by name (`posted`). */
    submit: () => void;
    remove: () => void;
    /** What a person's typing or press sets off: what listens for it, and the element's own handler (`oninput`, `onsubmit`). */
    fire: (kind: string) => void;
}

/**
 * How the read of alice's record ends: the chain has no record for the name; the node does not know this browser (it is
 * signed in to nothing on the network) and answers it nothing; the read fails any other way; or her two keys, with the
 * chain's numbers for them where they are not her first, and with what stops her account being used where the chain
 * says it is not in use.
 */
type Chain = "no such account" | "not signed in" | "not read" | (Keys & { seq?: Seq; state?: string });

/**
 * THE ROWS OF THE VAULT'S OBJECT STORE (`vaults`: the vaults, and the signing keys and notes beside them, ../store.ts),
 * as the stand-in for the browser's database keeps them (../browser.testkit.ts `fakeIndexedDBOver`). Not everything a
 * browser keeps for the vault's origin: see the head of this file.
 */
let rows: Map<string, unknown>;
/** What the window's own storage (`localStorage`) holds, by name. */
let local: Map<string, string>;
/** How often the device was asked for a passkey. */
let asked: number;
let elements: Map<string, Played>;
/** What the page posted, in turn: where to, and the fields by name. */
let posted: { to: string; fields: Record<string, string> }[];
let chain: Chain;
/** The account the device's passkey says it is for (its user id, as a device hands it back); it says nothing where none is given. */
let says: Uint8Array | undefined;
/** Whether the device's passkey answers the input it is asked. Where it does not, it works together with a password. */
let answers: boolean;
/** The terminal: its one-time key, the nonce and the fragment of its link, and the code it shows for alice. */
let terminal: { privateKey: CryptoKey; point: Uint8Array; nonce: Uint8Array; fragment: string; code: string };

vi.mock("./chain-record", async (original) => {
    const real = await original<typeof import("./chain-record")>();
    const readRecord: typeof real.readRecord = async () => {
        if (chain === "no such account") return undefined;
        // (As the reader itself ends where the node answers 401, and where it answers any other status that is no answer.)
        if (chain === "not signed in") throw new real.NotSignedIn();
        if (chain === "not read") throw new Error("the account could not be read");
        return { state: chain.state ?? "normal", owner: { key: chain.owner, seq: chain.seq?.owner ?? 0n }, active: { key: chain.active, seq: chain.seq?.active ?? 0n } };
    };
    return { ...real, readRecord };
});

const played = (tag: string): Played => {
    const inside = (of: Played): Played[] => of.children.flatMap((child) => [child, ...inside(child)]);
    const el: Played = {
        tag,
        textContent: "",
        hidden: false,
        disabled: false,
        value: "",
        name: "",
        action: "",
        href: "",
        children: [],
        attributes: {},
        listeners: {},
        setAttribute: (name, value) => void (el.attributes[name] = value),
        getAttribute: (name) => el.attributes[name] ?? null,
        addEventListener: (kind, run) => void (el.listeners[kind] ??= []).push(run),
        append: (...children) => void el.children.push(...children),
        replaceChildren: (...children) => void (el.children = children),
        querySelector: (wanted) => inside(el).find((child) => child.attributes.id === wanted.slice(1)),
        focus: () => undefined,
        submit: () => void posted.push({ to: el.action, fields: Object.fromEntries(el.children.map((field) => [field.name, field.value])) }),
        remove: () => undefined,
        fire: (kind) => {
            const event = { preventDefault: () => undefined };
            (el.listeners[kind] ?? []).forEach((run) => run(event));
            (el as unknown as Record<string, ((event: Happened) => void) | undefined>)[`on${kind}`]?.(event);
        },
    };
    return el;
};
/** The element of that id: there for every id that is asked for. */
const byId = (id: string): Played => elements.get(id) ?? elements.set(id, played("")).get(id)!;

beforeEach(async () => {
    vi.resetModules();
    rows = new Map();
    local = new Map();
    asked = 0;
    elements = new Map();
    posted = [];
    chain = "no such account";
    says = undefined;
    answers = true;
    vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS);
    const { privateKey, publicPoint } = await newEphemeral();
    const nonce = new Uint8Array(16).fill(0x4e);
    const fragment = `#v=3&k=${toB64Url(publicPoint)}&p=${PORT}&n=${toB64Url(nonce)}&m=box`;
    const link = await parseLink(fragment);
    if (!link) throw new Error("the fragment made here is no terminal's link");
    terminal = { privateKey, point: publicPoint, nonce, fragment, code: await codeOf(link, "alice") };

    vi.stubGlobal("indexedDB", fakeIndexedDBOver(rows));
    const location = { protocol: "https:", host: `vault.${NETWORK}`, hostname: `vault.${NETWORK}`, hash: fragment, reload: () => undefined };
    vi.stubGlobal("location", location);
    // (The vault's own page, opened by the person: it is the top of its tab, and no page opened it. The five minutes
    // after which the page forgets an approval never pass here: the page asks its window for them.)
    const window: Record<string, unknown> = { location, PublicKeyCredential: {}, opener: null, addEventListener: () => undefined, setTimeout: () => 0 };
    window.top = window;
    // (The window's own storage, as far as the vault's code uses one: it is read and written by name.)
    window.localStorage = { getItem: (name: string) => local.get(name) ?? null, setItem: (name: string, value: string) => void local.set(name, value) };
    vi.stubGlobal("window", window);
    vi.stubGlobal("navigator", {
        // (The press that approves is a person's own, a moment ago: the page may open a tab for the terminal.)
        userActivation: { isActive: true },
        credentials: {
            get: async () => {
                asked += 1;
                return {
                    rawId: new Uint8Array(16).fill(PASSKEY.id).buffer,
                    response: says ? { userHandle: says } : {},
                    getClientExtensionResults: () => (answers ? { prf: { results: { first: held(PASSKEY.answers) } } } : {}),
                };
            },
        },
    });
    vi.stubGlobal("document", Object.assign(fakeJar().document(), { title: "", getElementById: byId, createElement: played, body: { append: () => undefined } }));
    vi.stubGlobal("fetch", async (url: string) => {
        if (url === "/common/chainid") return new Response(JSON.stringify(CHAIN_HEX));
        return new Response("", { status: 404 });
    });
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/**
 * Alice's vault in this browser, open, with NO signing key of hers beside it: made with what makes `root`, under the
 * id `credentialId`, by a passkey that was found to be hers or (`byKey`) by her secret key, typed.
 */
const vaultOf = async (root: Uint8Array, credentialId: Uint8Array, byKey = false) => {
    const session = await import("../session");
    const store = await import("../store");
    const { presentEpoch } = await import("../enter/epoch");
    expect(await openVault(session, store, "alice", vaultWrapKey(CHAIN, root, N), credentialId, { foundOwn: true, byKey, derived: vaultSecretOf(CHAIN, root, N), stamp: presentEpoch("alice") })).toBe("created");
};
/** Her vault as the device's passkey made it. */
const vaultOfPasskey = () => vaultOf(rootOfPasskey(PASSKEY.answers), new Uint8Array(16).fill(PASSKEY.id));
/** Her vault as her secret key made it: the page asks for the key first there, and its small link asks for a passkey. */
const vaultOfKey = () => vaultOf(rootOfKey(HERS), standInId(held(HERS)), true);

const WAIT = { timeout: 20_000, interval: 5 };
const text = (id: string) => elements.get(id)?.textContent ?? "";
/** Whether an element is on the screen. */
const up = (id: string) => elements.get(id)?.hidden === false;
/** The page's screens (page.ts `VIEWS`), and the one that is up. */
const VIEWS = ["bad", "start", "password", "key", "working", "send", "paste", "expired"];
const screen = () => VIEWS.filter((view) => up(`view-${view}`)).join(" and ");

/**
 * What this browser is left with, as far as this file looks: the ids of all rows of the vault's object store, the
 * record of alice's vault among them, and what the window's own storage holds, by name.
 */
const kept = () => structuredClone({ ids: [...rows.keys()].sort(), vault: rows.get(ID), local: Object.fromEntries(local) });
/** What a person is shown, what went to the terminal, and what this browser is left with (`kept`). */
const seen = () => ({ screen: screen(), says: up("notice") ? text("notice") : "", posted, kept: kept() });

/**
 * The page is opened from the terminal's link; alice is named, the terminal's code is typed, and the first screen's
 * button is pressed, or (`"link"`) the small link under it; `then`: what the person does on the screen that follows.
 * It runs until the page has come to rest: on its first screen with why nothing was handed over, or on the screen that
 * holds what was approved. What was kept before the press (`before`), and what is seen at rest (`rest`).
 */
const approve = async (control: "button" | "link" = "button", then?: () => Promise<void>) => {
    vi.resetModules();
    await import("./page");
    await vi.waitFor(() => expect(screen(), `the page says "${text("bad-title")}: ${text("bad-text")}"`).toBe("start"), WAIT);
    const before = kept();
    byId("cl-name").value = "alice";
    byId("cl-code").value = terminal.code;
    if (control === "button") byId("start-form").fire("submit");
    else byId("cl-other-way").fire("click");
    await then?.();
    await vi.waitFor(() => expect(screen() === "send" || (screen() === "start" && up("notice")), `the page is on "${screen()}" and says "${text("notice")}"`).toBe(true), WAIT);
    return { before, rest: seen() };
};
/** The screen that asks for the secret key is up: `key` is typed into the key's field, and the form is sent. */
const typesKey = (key: string) => async () => {
    await vi.waitFor(() => expect(screen()).toBe("key"), WAIT);
    const form = byId("cl-sk").children[0];
    const field = form.querySelector("#sk-field")!;
    field.value = key;
    field.fire("input");
    form.fire("submit");
};
/** The screen that asks for the passkey's password is up: `password` is typed, and the form is sent. */
const typesPassword = (password: string) => async () => {
    await vi.waitFor(() => expect(screen()).toBe("password"), WAIT);
    byId("pw-input").value = password;
    byId("pw-input").fire("input");
    byId("pw-form").fire("submit");
};
/**
 * NOTHING WAS DONE: the first screen says why, nothing went to the terminal, and the rows of the vault's object store
 * and the window's own storage are as they were (`kept`).
 */
const refused = (why: string, before: ReturnType<typeof kept>) => ({ screen: "start", says: why, posted: [], kept: before });
/** THE WAY ON the first screen offers under why nothing was handed over: what each link there says and where it leads. None where that line is not up. */
const wayOn = () => (up("notice-link") ? byId("notice-link").children.map(({ textContent, href }) => ({ says: textContent, href })) : []);
/** The link to where alice is signed in, in this browser: the Supervisor's page on this network. WRITTEN OUT. */
const SIGN_IN = { says: "Sign in to alice", href: `https://supervisor.${NETWORK}/sign-in.html` };
/**
 * THE PAGE STOPPED BEFORE IT COMPARED ANYTHING: nothing was done (`refused`), the way on under the sentence is `way`,
 * and THE DEVICE WAS ASKED NOTHING. And the same of what is seen at rest.
 */
const stopped = (why: string, before: ReturnType<typeof kept>, way: (typeof SIGN_IN)[]) => ({ ...refused(why, before), way, asked: 0 });
const atRest = (rest: ReturnType<typeof seen>) => ({ ...rest, way: wayOn(), asked });

describe("WHAT IS GIVEN MAKES NEITHER OF THE TWO KEYS THE CHAIN NAMES FOR THE ACCOUNT: the page says so on its first screen, nothing goes to the terminal, this browser keeps no signing key of the account, the record of its vault is as it was, and the note that a terminal was handed the key is not written", () => {
    it.each([
        ["nothing of itself", undefined],
        ["that it is alice's", "alice"],
    ])("A PASSKEY (it says %s), the vault here made with it, and the chain naming the keys another passkey makes: that passkey does not open alice", { timeout: 60_000 }, async (_what, account) => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(ANOTHER));
        says = account ? userIdFor(account, CHAIN_HEX) : undefined;
        const { before, rest } = await approve();
        expect(rest).toEqual(refused("That passkey does not open alice.", before));
    });

    it("A PASSKEY THAT SAYS IT IS ANOTHER ACCOUNT'S ON THIS NETWORK, chosen where the vault here is opened with the secret key and the small link asks for a passkey: the page names the account the passkey is for, and the one to choose", { timeout: 60_000 }, async () => {
        await vaultOfKey();
        chain = keysOf(rootOfKey(HERS));
        says = userIdFor("bob", CHAIN_HEX);
        const { before, rest } = await approve("link");
        expect(rest).toEqual(refused("That is the passkey for bob. Choose the one named alice.", before));
    });

    it("A PASSKEY THAT SAYS IT IS ANOTHER ACCOUNT'S ON ANOTHER NETWORK, chosen the same way: what it says of itself is of no network here, and the page says only that it does not open alice", { timeout: 60_000 }, async () => {
        await vaultOfKey();
        chain = keysOf(rootOfKey(HERS));
        says = userIdFor("bob", bytesToHex(new Uint8Array(32).fill(8)));
        const { before, rest } = await approve("link");
        expect(rest).toEqual(refused("That passkey does not open alice.", before));
    });

    it("A SECRET KEY THAT IS NOT HERS, TYPED where the vault here is opened with her secret key and the button asks for it: that secret key does not open alice", { timeout: 60_000 }, async () => {
        await vaultOfKey();
        chain = keysOf(rootOfKey(HERS));
        const { before, rest } = await approve("button", typesKey(typed(NOBODYS)));
        expect(rest).toEqual(refused("That secret key does not open alice.", before));
    });

    it("A PASSKEY THAT GIVES NO SECRET, AND A PASSWORD TYPED FOR IT THAT IS NOT THE ONE HER KEYS ARE MADE OF: that password does not open alice with this passkey; and the window's own storage is left with one note, that this passkey works with a password", { timeout: 60_000 }, async () => {
        await vaultOf(rootOfKey(HERS), new Uint8Array(16).fill(PASSKEY.id));
        chain = keysOf(rootOfKey(HERS));
        answers = false;
        const { before, rest } = await approve("button", typesPassword(typed(NOBODYS)));
        // (The note's name, and the passkey's id in it: WRITTEN OUT. It is the one thing a refusal of this file leaves behind.)
        const note = { "psibase.passkey-fallback.v1": '{"09090909090909090909090909090909":true}' };
        expect(rest).toEqual(refused("That password does not open alice with this passkey. Check the entry for alice in your password manager.", { ...before, local: note }));
    });
});

describe("WHAT IS GIVEN MAKES ONE OF THE TWO KEYS THE CHAIN NAMES AND NOT THE OTHER: the page says which it does not make, and nothing was done, as above", () => {
    it("THE PASSKEY MAKES THE SIGNING KEY THE CHAIN NAMES, AND NOT THE OWNER KEY: it does not hold the owner key of alice, and hands no signing key to a terminal", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = { owner: keysOf(rootOfPasskey(ANOTHER)).owner, active: keysOf(rootOfPasskey(PASSKEY.answers)).active };
        const { before, rest } = await approve();
        expect(rest).toEqual(refused("This passkey does not hold the owner key of alice, so it cannot hand its signing key to a terminal.", before));
    });

    it("THE PASSKEY MAKES THE OWNER KEY THE CHAIN NAMES, AND NOT THE SIGNING KEY: the signing key alice has on the network is not one it makes, and the one it makes is not handed over", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = { owner: keysOf(rootOfPasskey(PASSKEY.answers)).owner, active: keysOf(rootOfPasskey(ANOTHER)).active };
        const { before, rest } = await approve();
        expect(rest).toEqual(refused("The signing key alice has on the network is not one this passkey makes, so there is nothing here to hand over.", before));
    });
});

describe("THE PAGE STOPS BEFORE IT COMPARES ANYTHING: it says why on its first screen, with a link to where alice is signed in where signing in here is what mends it and no link where it is not; the device is asked nothing; and nothing was done, as above", () => {
    it("THIS BROWSER KEEPS NO VAULT FOR THE NAME, though the device has the passkey that makes both keys the chain names: this vault keeps nothing for alice, and the way on is to sign in to her here", { timeout: 60_000 }, async () => {
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual(
            stopped(
                "This vault keeps nothing for an account named alice on net.example. Sign in to it in this browser first, then come back to this page. (An account that is signed in here from a key file is not handed on: give the terminal the key file itself.)",
                before,
                [SIGN_IN],
            ),
        );
    });

    it("THE NODE DOES NOT KNOW THIS BROWSER, so her record is not read: this browser is not signed in to the network, and the way on is to sign in to her here", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = "not signed in";
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual(
            stopped("This browser is not signed in to net.example, so alice cannot be checked with the network and nothing was handed over. Sign in to alice in this browser first, then come back to this page.", before, [SIGN_IN]),
        );
    });

    it("THE READ OF HER RECORD FAILS ANY OTHER WAY: she could not be checked with the network, and the page offers nothing but to try again", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = "not read";
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual(stopped("Could not check alice with the network, so nothing was handed over. Try again.", before, []));
    });

    it("THE CHAIN HAS NO RECORD FOR THE NAME, and this browser keeps a vault under it: there is no account of that name on the network, and no link is offered", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = "no such account";
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual(stopped("There is no account named alice on net.example.", before, []));
    });

    it("HER ACCOUNT IS NOT IN USE (the chain says it is frozen), though the passkey makes both keys the chain names: nothing can be done as it for now, and no link is offered", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = { ...keysOf(rootOfPasskey(PASSKEY.answers)), state: "frozen" };
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual(stopped("alice is frozen: nothing can be done as it for now, in a terminal or here.", before, []));
    });
});

describe("THE PASSKEY MAKES BOTH KEYS THE CHAIN NAMES FOR THE ACCOUNT, for the numbers the chain has for them: the terminal is handed her signing key for those numbers", () => {
    /** The terminal opens what was posted to it, with its own key and for this sign-in: the record, read. */
    const openedByTerminal = async (b: string) => {
        const info = new Uint8Array([...new TextEncoder().encode("psibase cli-login v2"), ...terminal.nonce]);
        return JSON.parse(new TextDecoder().decode(await open(terminal.privateKey, terminal.point, info, fromB64Url(b)))) as unknown;
    };

    it.each<[string, Seq]>([
        ["HER FIRST KEYS (the numbers 0 and 0)", FIRST],
        ["KEYS OF OTHER NUMBERS, NOT THE SAME FOR THE TWO (the owner key's 3, the signing key's 5)", { owner: 3n, active: 5n }],
    ])("THE CHAIN NAMES %s: one form is posted to the terminal's port on this computer, with the link's nonce; the terminal opens it to alice's signing key for those numbers and her vault secret on this network, good for five minutes; this browser keeps that signing key for alice from then on; and the note that a terminal was handed it is written", { timeout: 60_000 }, async (_which, seq) => {
        const root = rootOfPasskey(PASSKEY.answers);
        const keys = keysOf(root, seq);
        await vaultOfPasskey();
        chain = { ...keys, seq };
        const { before, rest } = await approve();
        expect([rest.screen, rest.says, posted.map(({ to, fields }) => ({ to, n: fields.n }))]).toEqual(["send", "", [{ to: TERMINAL, n: toB64Url(terminal.nonce) }]]);
        expect(await openedByTerminal(posted[0].fields.b)).toEqual({
            v: 3,
            chain: CHAIN_HEX,
            account: "alice",
            keyType: "secp256k1",
            privateKey: wifEncode(activeSecret(CHAIN, root, N, seq.owner, seq.active)),
            expires: NOW_S + 300,
            secret: bytesToHex(vaultSecretOf(CHAIN, root, N)),
        });
        const key = `key:${idOfPublic(hexToBytes(keys.active))}`;
        expect({ added: rest.kept.ids.filter((id) => !before.ids.includes(id)), keptFor: (rows.get(key) as { account?: string } | undefined)?.account, note: rows.get(NOTE) }).toEqual({
            added: [key, NOTE],
            keptFor: "alice",
            note: { id: NOTE, at: NOW_S, publicKey: keys.active },
        });
    });
});
