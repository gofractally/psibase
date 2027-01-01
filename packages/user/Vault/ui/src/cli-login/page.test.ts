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
// for the name, and where the page stops before it compares anything: the node does not say which network it is (the
// first thing an approval asks, before the vault is looked for: page.ts `sealFor`); this browser keeps no vault for the
// name; the account's record could not be read (the node does not know this browser, or the read failed any other
// way); the account is not in use. There the first screen also offers the one way on, a link to where the account is
// signed in, where signing in here is what mends it, and no link where it is not; AND THE DEVICE WAS ASKED NOTHING: the
// page stops before it asks for a passkey. NOR IS A DEVICE ASKED WHERE THE SECRET KEY IS TYPED in a passkey's place:
// each case that types one, refused or taken, holds that the device was asked nothing. And the other way round, so that
// none of this is held by a page that refuses everything: the passkey that makes both keys is taken, and the terminal
// opens what was posted to it; once for the account's first keys, and once where the chain's numbers for its two keys
// are others, and not the same for the two. AND WHAT IS TYPED IS TAKEN where it makes both keys: her secret key typed
// in a passkey's place, and the password her keys are made of, typed for a passkey that gives no secret. Each holds
// what the terminal opens, what this browser keeps, and the page's words after the hand-over, which call what the
// terminal was handed by what the approval was given with (words.ts).
//
// AND WHAT THE PAGE REFUSES BEFORE AN APPROVAL BEGINS, WHILE IT IS GIVEN, AND AFTER IT HANDED OVER (page.ts `start`,
// `wire`). IT DOES NOT START, and says why on a screen of its own, with the form not there to press: inside another
// page, for a page that opened it, from a link that is no terminal's of this version, and in a browser that offers no
// passkeys. ON ITS FIRST SCREEN it takes no name that no account can have and no code but the terminal's for the
// account, and A PRESS THAT IS REFUSED SO SETS OFF NO READ: between the press and the sentence the page asks the node
// for nothing, does not ask for the account's record, and does not ask the device (page.ts `approve` tests the name
// and the code before it calls `sealFor`; the three cases count what the two stand-ins, the node's and the record's
// reader, were asked from the press on). That is not "before the page reads anything": as it starts, every page of the
// vault looks over what is kept here and the accounts' epochs (../own-page.ts), and as a name is typed on the first
// screen this page looks up that name's vault in this browser, which takes the network's id (page.ts `what`;
// ../session.ts `idOf`). Both come before the press; the cases put the name in its field with no keystroke, so the
// second does not happen in them. AN APPROVAL THAT IS NOT GIVEN hands nothing over: the device's prompt is left or
// fails, the screen that asks for a passkey's password is left by its Cancel (which the page tells from a prompt that
// was left: there a passkey was used, and no password given), or the screen that asks for the secret key is left by
// its Back; and a second press while one approval is under way sets nothing off. AN APPROVAL IS UNDER WAY FROM THE
// PRESS THAT BEGINS IT, before the page compares the code (so a second press with no turn between the two finds it
// under way), UNTIL IT ENDS: once a code was refused, the next press is taken. NOR ONE THAT THE OPENING OF THE VAULT
// ENDS: the account's epoch was raised from elsewhere while the device asked (a sign-out made where the vault's own
// storage is not reached); this browser keeps no cookie of the vault's. AFTER A HAND-OVER the text to paste is shown
// for the approved account's name and for no other; five minutes on the approval is forgotten, and what sent it and
// showed it does nothing more; and a clipboard that takes no text is said.
//
// WHAT "THIS BROWSER KEEPS" IS, IN THIS FILE: the rows of the vault's object store (the vaults, the signing keys and
// the notes beside them: ../store.ts), what the window's own storage holds, and the cookies of the vault's host that
// live, each by its name and its value (not by how long it is kept). Not looked at: what a passkey unlocked a moment
// ago, which is in an object store of its own (../passkey/held.ts). ONE REFUSAL LEAVES SOMETHING OF THE PAGE'S BEHIND,
// and it is no key: where a passkey gave no secret and a password was typed for it, the window's own storage has the
// note that this passkey works with a password, written as the password is taken and before any key is compared
// (../passkey/fallback.ts `secretWithoutPrf`, ../passkey/hints.ts).
//
// OF THE COOKIES. The page writes one, the account's epoch (../enter/epoch.ts `presentEpoch`: begun at the clock where
// the account has none, written again as it is where it has one), and in one place: where the opening of the vault and
// the signing key it keeps are stamped (../passkey/ops.ts `stampOf`, by way of `adopt`), which is after both keys were
// compared. Of the approvals refused here one comes to that write, in the browser that keeps no cookie of the vault's,
// which keeps nothing of it; every other stops before it. Each holds the cookies as they were before the press. Where
// the account's epoch is raised while the device asks, they are left with that raise, which is not the page's. What
// the page refuses after `adopt` (the key is not the one that was checked; the code is refused at the sealing) would
// leave the epoch written; no case here comes to either.
//
// THE PAGE ITSELF IS RUN: page.ts and its own modules, over the stand-in for the browser's database that the vault's
// tests share (../browser.testkit.ts), a played document (an element for every id that is asked for; the form a secret
// key is typed in and the form that is posted, as the page's script makes them), a played window with a storage of its
// own (what the page asks it to run later is kept, and runs only where a case runs it), a played device (its one
// passkey answers the input it is asked with 32 bytes of its own, or with nothing where the row has it give no secret,
// and says the account it is for where the row has it say one; its prompt ends with no answer where the row has it end
// so; how often it was asked is counted; its clipboard takes no text), the cookie jar of the vault's host
// (../browser.testkit.ts `fakeJar`), the node's answer for the chain's id, or none where the row has it give none, and
// the account's record as the page's one reader of it ends (chain-record.ts `readRecord`, stood in for here; what the
// node's answers come to there is held on the service's own bytes in chain-record.test.ts). What the node is asked for,
// address by address, and how often the record's reader is asked, are counted.
//
// THE TERMINAL IS PLAYED TOO: a one-time key of the test's own, a link as a terminal writes one and the code it shows
// for the account (cli-login-link.ts reads the one and makes the other; cli-login-link.test.ts holds both to the
// specification's vector). Nothing listens anywhere: what the page posts is what its form was sent with.
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { CLOCK_MS, type Jar, RAISED_FIRST, fakeIndexedDBOver, fakeJar } from "../browser.testkit";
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
/** What the browser ends the device's prompt with where the row has it end with no answer. Nothing: the passkey answers. */
let ends: DOMException | undefined;
/** What happens while the device's prompt is up, where the row has something happen then. */
let meanwhile: (() => void) | undefined;
/** Whether the node says which network it is. */
let network: boolean;
/** What the node was asked for, each address in turn; and how often the page's reader of an account's record was asked (`readRecord`, stood in for below). */
let fetched: string[];
let recordReads: number;
/** How much of both had been asked when the first screen was last pressed (`presses`). */
let pressedAt: { fetched: number; recordReads: number };
/** What the page asked its window to run later, and after how many milliseconds. */
let later: { run: () => void; ms: number }[];
/** The cookie jar of the vault's host: the played document reads and writes it. */
let jar: Jar;
/** The played tab's window, and the address it is at: a row changes them before the page is opened. */
let tab: { window: Record<string, unknown>; location: { hash: string } };
/** The terminal: its one-time key, the nonce and the fragment of its link, and the code it shows for alice; and the code it shows for bob. */
let terminal: { privateKey: CryptoKey; point: Uint8Array; nonce: Uint8Array; fragment: string; code: string; codeForBob: string };

vi.mock("./chain-record", async (original) => {
    const real = await original<typeof import("./chain-record")>();
    const readRecord: typeof real.readRecord = async () => {
        recordReads += 1;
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
    ends = undefined;
    meanwhile = undefined;
    network = true;
    fetched = [];
    recordReads = 0;
    pressedAt = { fetched: 0, recordReads: 0 };
    later = [];
    jar = fakeJar();
    vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS);
    const { privateKey, publicPoint } = await newEphemeral();
    const nonce = new Uint8Array(16).fill(0x4e);
    const fragment = `#v=3&k=${toB64Url(publicPoint)}&p=${PORT}&n=${toB64Url(nonce)}&m=box`;
    const link = await parseLink(fragment);
    if (!link) throw new Error("the fragment made here is no terminal's link");
    terminal = { privateKey, point: publicPoint, nonce, fragment, code: await codeOf(link, "alice"), codeForBob: await codeOf(link, "bob") };

    vi.stubGlobal("indexedDB", fakeIndexedDBOver(rows));
    const location = { protocol: "https:", host: `vault.${NETWORK}`, hostname: `vault.${NETWORK}`, hash: fragment, reload: () => undefined };
    vi.stubGlobal("location", location);
    // (The vault's own page, opened by the person: it is the top of its tab, and no page opened it. The five minutes
    // after which the page forgets an approval pass only where a case has them pass: the page asks its window for them,
    // and what it asked is kept in `later`.)
    const window: Record<string, unknown> = { location, PublicKeyCredential: {}, opener: null, addEventListener: () => undefined, setTimeout: (run: () => void, ms: number) => later.push({ run, ms }) };
    window.top = window;
    // (The window's own storage, as far as the vault's code uses one: it is read and written by name.)
    window.localStorage = { getItem: (name: string) => local.get(name) ?? null, setItem: (name: string, value: string) => void local.set(name, value) };
    vi.stubGlobal("window", window);
    tab = { window, location };
    vi.stubGlobal("navigator", {
        // (The press that approves is a person's own, a moment ago: the page may open a tab for the terminal.)
        userActivation: { isActive: true },
        credentials: {
            get: async () => {
                asked += 1;
                meanwhile?.();
                if (ends) throw ends;
                return {
                    rawId: new Uint8Array(16).fill(PASSKEY.id).buffer,
                    response: says ? { userHandle: says } : {},
                    getClientExtensionResults: () => (answers ? { prf: { results: { first: held(PASSKEY.answers) } } } : {}),
                };
            },
        },
        // (This browser's clipboard takes no text from a page: it ends the write as one that was not allowed.)
        clipboard: { writeText: () => Promise.reject(new DOMException("Write permission denied.", "NotAllowedError")) },
    });
    vi.stubGlobal("document", Object.assign(jar.document(), { title: "", getElementById: byId, createElement: played, body: { append: () => undefined } }));
    vi.stubGlobal("fetch", async (url: string) => {
        fetched.push(url);
        if (url === "/common/chainid") return network ? new Response(JSON.stringify(CHAIN_HEX)) : new Response("", { status: 503 });
        return new Response("", { status: 404 });
    });
    // (As the page's markup has them before its script runs: the first screen's button off, and the small link under it
    // hidden. WRITTEN OUT.)
    byId("cl-approve").disabled = true;
    byId("cl-other").hidden = true;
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
 * record of alice's vault among them, what the window's own storage holds, by name, and the cookies of the vault's
 * host that live, each by its name and its value.
 */
const kept = () => structuredClone({ ids: [...rows.keys()].sort(), vault: rows.get(ID), local: Object.fromEntries(local), cookies: Object.fromEntries(jar.names().map((name) => [name, jar.value(name)])) });
/** What a person is shown, what went to the terminal, and what this browser is left with (`kept`). */
const seen = () => ({ screen: screen(), says: up("notice") ? text("notice") : "", posted, kept: kept() });

/** The page is opened at the tab's address, and runs until it shows a screen: the first one it shows is where its start ends. */
const opens = async () => {
    vi.resetModules();
    await import("./page");
    await vi.waitFor(() => expect(screen()).not.toBe(""), WAIT);
};
/** What is typed on the first screen where it is not alice's name and the terminal's code for her. */
interface Typed {
    name?: string;
    code?: string;
}
/** The first screen is filled in, and its button is pressed, or (`"link"`) the small link under it. What the node and the record's reader had been asked by then is noted (`askedSincePress`). */
const presses = (control: "button" | "link" = "button", typed: Typed = {}) => {
    byId("cl-name").value = typed.name ?? "alice";
    byId("cl-code").value = typed.code ?? terminal.code;
    pressedAt = { fetched: fetched.length, recordReads };
    if (control === "button") byId("start-form").fire("submit");
    else byId("cl-other-way").fire("click");
};
/** What the page asked for since the first screen was last pressed: of the node, each address in turn, and how often of the reader of an account's record. */
const askedSincePress = () => ({ node: fetched.slice(pressedAt.fetched), record: recordReads - pressedAt.recordReads });
/** The page is opened from the terminal's link and shows its first screen. What this browser keeps then (`kept`). */
const opened = async () => {
    await opens();
    expect(screen(), `the page says "${text("bad-title")}: ${text("bad-text")}"`).toBe("start");
    return kept();
};
/**
 * The page is opened from the terminal's link; alice is named, the terminal's code is typed (or what `typed` has in
 * their place), and the first screen's button is pressed, or (`"link"`) the small link under it; `then`: what the
 * person does on the screen that follows. It runs until the page has come to rest: on its first screen with why
 * nothing was handed over, or on the screen that holds what was approved. What was kept before the press (`before`),
 * and what is seen at rest (`rest`).
 */
const approve = async (control: "button" | "link" = "button", then?: () => Promise<void>, typed?: Typed) => {
    const before = await opened();
    presses(control, typed);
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
 * NOTHING WAS DONE: the first screen says why, nothing went to the terminal, and the rows of the vault's object store,
 * the window's own storage and the cookies of the vault's host are as they were (`kept`).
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

    it("A SECRET KEY THAT IS NOT HERS, TYPED where the vault here is opened with her secret key and the button asks for it: that secret key does not open alice, and no device was asked for anything", { timeout: 60_000 }, async () => {
        await vaultOfKey();
        chain = keysOf(rootOfKey(HERS));
        const { before, rest } = await approve("button", typesKey(typed(NOBODYS)));
        expect({ ...rest, asked }).toEqual({ ...refused("That secret key does not open alice.", before), asked: 0 });
    });

    it("A PASSKEY THAT GIVES NO SECRET, AND A PASSWORD TYPED FOR IT THAT IS NOT THE ONE HER KEYS ARE MADE OF: that password does not open alice with this passkey; and the window's own storage is left with one note, that this passkey works with a password", { timeout: 60_000 }, async () => {
        await vaultOf(rootOfKey(HERS), new Uint8Array(16).fill(PASSKEY.id));
        chain = keysOf(rootOfKey(HERS));
        answers = false;
        const { before, rest } = await approve("button", typesPassword(typed(NOBODYS)));
        // (The note's name, and the passkey's id in it: WRITTEN OUT. It is the one thing the page itself leaves behind at a
        // refusal of this file: the rows and the cookies are as before.)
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

    it("HER SECRET KEY, TYPED, MAKES THE SIGNING KEY THE CHAIN NAMES, AND NOT THE OWNER KEY: the same is said of the secret key, and nothing of a passkey; no device was asked for anything", { timeout: 60_000 }, async () => {
        await vaultOfKey();
        chain = { owner: keysOf(rootOfKey(NOBODYS)).owner, active: keysOf(rootOfKey(HERS)).active };
        const { before, rest } = await approve("button", typesKey(typed(HERS)));
        expect({ ...rest, asked }).toEqual({ ...refused("This secret key does not hold the owner key of alice, so it cannot hand its signing key to a terminal.", before), asked: 0 });
    });

    it("HER SECRET KEY, TYPED, MAKES THE OWNER KEY THE CHAIN NAMES, AND NOT THE SIGNING KEY: the same is said of the secret key, and nothing of a passkey; no device was asked for anything", { timeout: 60_000 }, async () => {
        await vaultOfKey();
        chain = { owner: keysOf(rootOfKey(HERS)).owner, active: keysOf(rootOfKey(NOBODYS)).active };
        const { before, rest } = await approve("button", typesKey(typed(HERS)));
        expect({ ...rest, asked }).toEqual({ ...refused("The signing key alice has on the network is not one this secret key makes, so there is nothing here to hand over.", before), asked: 0 });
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

    it("HER ACCOUNT IS NOT IN USE (the chain says it is paused), though the passkey makes both keys the chain names: the same is said of an account that is paused", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = { ...keysOf(rootOfPasskey(PASSKEY.answers)), state: "paused" };
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual(stopped("alice is paused: nothing can be done as it for now, in a terminal or here.", before, []));
    });

    it("THE NODE DOES NOT SAY WHICH NETWORK IT IS, so the page does not know which vault to look for: the network could not be reached, and no link is offered", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        network = false;
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual(stopped("Could not reach the network.", before, []));
    });
});

describe("THE PAGE DOES NOT START, though this browser keeps alice's vault and the device has the passkey that makes both keys the chain names: it says why on a screen of its own, and the form is not there to press: its button stays off and the small link under it hidden, nothing listens for a press of either, nothing is posted, and the device is asked nothing", () => {
    /** What is seen where the page's start ended: its screen and what that says, the first screen's button and the small link under it, what listens for a press of either, what was posted, and how often the device was asked. */
    const seenAtStart = () => ({
        screen: screen(),
        title: text("bad-title"),
        says: text("bad-text"),
        button: byId("cl-approve").disabled ? "off" : "on",
        link: byId("cl-other").hidden ? "hidden" : "shown",
        listens: [byId("start-form"), byId("cl-other-way")].flatMap((control) => Object.keys(control.listeners)),
        posted,
        asked,
    });
    const notStarted = (title: string, says: string) => ({ screen: "bad", title, says, button: "off", link: "hidden", listens: [], posted: [], asked: 0 });

    it.each<[string, () => void, string, string]>([
        ["INSIDE ANOTHER PAGE (its window is not the top of its tab)", () => void (tab.window.top = {}), "Open this page in a tab of its own", "Signing a terminal in is not done inside another page."],
        [
            "BY ANOTHER PAGE THAT STILL HOLDS IT",
            () => void (tab.window.opener = {}),
            "Open the link from your terminal yourself",
            "Another page opened this one. Signing a terminal in starts from the link your terminal shows: copy it from the terminal into the address bar of a new tab. If you did not start a terminal, close this page.",
        ],
        [
            "FROM A LINK OF ANOTHER VERSION OF THE SIGN-IN (2, where the page speaks 3)",
            () => void (tab.location.hash = terminal.fragment.replace("v=3", "v=2")),
            "The terminal and this page are of different versions",
            "This link was made by a psicl that speaks version 2 of the sign-in, and this page speaks version 3. Update the older one (psicl, or the network's node). Nothing was handed over.",
        ],
        [
            "FROM A LINK THAT LOST A PART ON THE WAY (its port)",
            () => void (tab.location.hash = terminal.fragment.replace(`&p=${PORT}`, "")),
            "This is not a terminal's link",
            "The link is incomplete or was changed on the way. Start the sign-in again in your terminal and open the link it shows. If the link came from anywhere else, close this page.",
        ],
        ["WITH NO LINK", () => void (tab.location.hash = ""), "Nothing to sign in", "This page signs a terminal in, from the link the terminal shows. Start the sign-in in your terminal and open that link."],
        [
            "IN A BROWSER THAT OFFERS NO PASSKEYS",
            () => void (tab.window.PublicKeyCredential = undefined),
            "This browser cannot do this",
            "Signing a terminal in is approved with the account's passkey, and this browser doesn't offer passkeys.",
        ],
    ])("THE PAGE IS OPENED %s", { timeout: 60_000 }, async (_how, change, title, says) => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        change();
        await opens();
        expect(seenAtStart()).toEqual(notStarted(title, says));
    });
});

describe("WHAT IS TYPED ON THE FIRST SCREEN IS NOT AN ACCOUNT'S NAME AND THE TERMINAL'S CODE FOR IT, though this browser keeps alice's vault and the device has the passkey that makes both keys the chain names: the page says which on that screen, and between the press and the sentence it asks the node for nothing and does not ask for the account's record: no link is offered, the device is asked nothing, and nothing was done, as above", () => {
    /** The first screen is sent with what `typed` has in the place of alice's name or of the terminal's code for her. What is seen at rest, and what the page asked for from the press until then (`askedSincePress`). */
    const sent = async (typed: Typed) => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        const { before, rest } = await approve("button", undefined, typed);
        return { before, rest: { ...atRest(rest), sincePress: askedSincePress() } };
    };
    /** THE PAGE SAID WHY AND STOPPED (`stopped`, with no link), AND THE PRESS SET OFF NO READ: the node was asked for nothing and the account's record was not asked for. */
    const notTaken = (why: string, before: ReturnType<typeof kept>) => ({ ...stopped(why, before, []), sincePress: { node: [], record: 0 } });

    it("A NAME NO ACCOUNT CAN HAVE (alice!): the page asks for the name of the account the terminal should act as", { timeout: 60_000 }, async () => {
        const { before, rest } = await sent({ name: "alice!" });
        expect(rest).toEqual(notTaken("Enter the name of the account the terminal should act as.", before));
    });

    it("THE CODE THE TERMINAL SHOWS FOR ANOTHER ACCOUNT (bob), typed for alice: that is not the code of the terminal this link is from, for alice", { timeout: 60_000 }, async () => {
        const { before, rest } = await sent({ code: terminal.codeForBob });
        expect(rest).toEqual(
            notTaken(
                "That is not the code of the terminal this link is from, for alice. Look at the terminal you started: it shows its code under the link, for the account you told it. If its code is a different one, this link was not made by your terminal: close this page. Nothing was handed over.",
                before,
            ),
        );
    });

    it("NO CODE: the page asks for the code the terminal shows for alice", { timeout: 60_000 }, async () => {
        const { before, rest } = await sent({ code: "" });
        expect(rest).toEqual(notTaken("Type the code your terminal shows for alice. It shows it under the link, after you told it the account.", before));
    });
});

describe("THE APPROVAL IS NOT GIVEN, though what would be given makes both keys the chain names: the first screen again, with what the page says of it where it says anything, no link, and nothing was done, as above", () => {
    /** What a browser ends the device's prompt with where it is left with no passkey chosen: a request that was not allowed. */
    const LEFT = new DOMException("The operation either timed out or was not allowed.", "NotAllowedError");
    /** The screen that asks for the passkey's password is up, and its Cancel is pressed. */
    const leavesPassword = async () => {
        await vi.waitFor(() => expect(screen()).toBe("password"), WAIT);
        byId("pw-cancel").fire("click");
    };

    it("THE DEVICE'S PROMPT IS LEFT WITH NO PASSKEY CHOSEN (the browser ends it as a request that was not allowed): no passkey was used, so nothing was handed over", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        ends = LEFT;
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual({ ...stopped("No passkey was used, so nothing was handed over.", before, []), asked: 1 });
    });

    it("THE DEVICE'S PROMPT FAILS WITH AN ERROR THAT HAS NO WORDS: something went wrong, and nothing was handed over", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        ends = new DOMException("", "UnknownError");
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual({ ...stopped("Something went wrong. Nothing was handed over.", before, []), asked: 1 });
    });

    it("THE PASSKEY GIVES NO SECRET, AND THE SCREEN THAT ASKS FOR ITS PASSWORD IS LEFT BY ITS CANCEL: no password was given for that passkey, so nothing was handed over; the device was asked once, and the window's own storage has no note of this passkey", { timeout: 60_000 }, async () => {
        await vaultOf(rootOfKey(HERS), new Uint8Array(16).fill(PASSKEY.id));
        chain = keysOf(rootOfKey(HERS));
        answers = false;
        const { before, rest } = await approve("button", leavesPassword);
        expect(atRest(rest)).toEqual({ ...stopped("No password was given for that passkey, so nothing was handed over.", before, []), asked: 1 });
    });

    it("IN ONE PAGE'S LIFE, THREE APPROVALS THAT ARE NOT GIVEN: the device's prompt is left, then the passkey gives no secret and its password's screen is left by its Cancel, then the device's prompt is left again: each time the page says which was left, and of the prompt left last it says nothing of a password", { timeout: 60_000 }, async () => {
        await vaultOf(rootOfKey(HERS), new Uint8Array(16).fill(PASSKEY.id));
        chain = keysOf(rootOfKey(HERS));
        const before = await opened();
        /** The first screen is pressed, `then` is done on the screen that follows, and the page is on its first screen again: what it says there. */
        const pressed = async (then?: () => Promise<void>) => {
            presses();
            await then?.();
            await vi.waitFor(() => expect(screen() === "start" && up("notice"), `the page is on "${screen()}"`).toBe(true), WAIT);
            return text("notice");
        };
        const said: string[] = [];
        ends = LEFT;
        said.push(await pressed());
        ends = undefined;
        answers = false;
        said.push(await pressed(leavesPassword));
        ends = LEFT;
        said.push(await pressed());
        expect({ said, ...atRest(seen()) }).toEqual({
            said: ["No passkey was used, so nothing was handed over.", "No password was given for that passkey, so nothing was handed over.", "No passkey was used, so nothing was handed over."],
            ...stopped("No passkey was used, so nothing was handed over.", before, []),
            asked: 3,
        });
    });

    it("THE SCREEN THAT ASKS FOR HER SECRET KEY IS LEFT BY ITS BACK: the first screen again, and nothing is said on it; the device was asked nothing", { timeout: 60_000 }, async () => {
        await vaultOfKey();
        chain = keysOf(rootOfKey(HERS));
        const before = await opened();
        presses();
        await vi.waitFor(() => expect(screen()).toBe("key"), WAIT);
        // (The way back is the one thing in the key's form that says "Back".)
        byId("cl-sk")
            .children[0].children.find((control) => control.textContent === "Back")!
            .fire("click");
        await vi.waitFor(() => expect(screen()).toBe("start"), WAIT);
        expect(atRest(seen())).toEqual(stopped("", before, []));
    });
});

describe("THE OPENING OF THE VAULT ENDS THE APPROVAL, though the passkey makes both keys the chain names: the page says what the opening ended with on its first screen, with no link, and nothing was done, as above", () => {
    it("ALICE'S EPOCH IS RAISED WHILE THE DEVICE ASKS FOR HER PASSKEY (she is signed out meanwhile, in a place of this browser that does not reach the vault's own storage): the page says the vault was locked while it was being opened, and to use the passkey again", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        // (What such a sign-out does that crosses to here: ../enter/epoch.ts `raiseEpoch`.)
        const { raiseEpoch } = await import("../enter/epoch");
        meanwhile = () => void raiseEpoch("alice");
        const { before, rest } = await approve();
        // (The cookies are left with that raise and nothing else: the cookie's name WRITTEN OUT, ../enter/epoch.ts.)
        const raised = { ...before, cookies: { "__Host-VE-alice": String(RAISED_FIRST) } };
        expect(atRest(rest)).toEqual({ ...stopped("The vault was locked while it was being opened. Use the passkey again.", raised, []), asked: 1 });
    });

    it("THIS BROWSER KEEPS NO COOKIE OF THE VAULT'S (the cookie of alice's epoch is gone, and none that is written is kept): the vault was not opened here", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        // (The cookie's name: WRITTEN OUT. ../enter/epoch.ts.)
        jar.remove("__Host-VE-alice");
        jar.refuses = "writes";
        const { before, rest } = await approve();
        expect(atRest(rest)).toEqual({ ...stopped("This browser did not keep what the vault has to remember about alice, so the vault was not opened here.", before, []), asked: 1 });
    });
});

/** The terminal opens what was posted to it, with its own key and for this sign-in: the record, read. */
const openedByTerminal = async (b: string) => {
    const info = new Uint8Array([...new TextEncoder().encode("psibase cli-login v2"), ...terminal.nonce]);
    return JSON.parse(new TextDecoder().decode(await open(terminal.privateKey, terminal.point, info, fromB64Url(b)))) as unknown;
};

describe("THE PASSKEY MAKES BOTH KEYS THE CHAIN NAMES FOR THE ACCOUNT, for the numbers the chain has for them: the terminal is handed her signing key for those numbers", () => {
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

    it("THE FIRST SCREEN'S BUTTON IS PRESSED ONCE MORE WHILE THE DEVICE ASKS FOR THE PASSKEY: the second press sets nothing off: the device is asked once, and one form is posted", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        meanwhile = () => {
            meanwhile = undefined;
            presses();
        };
        await approve();
        expect({ posted: posted.length, asked }).toEqual({ posted: 1, asked: 1 });
    });

    it("THE FIRST SCREEN'S BUTTON IS PRESSED TWICE WITH NO TURN BETWEEN THE TWO PRESSES (the second comes while the page compares the code for the first): the second press sets nothing off: the device is asked once, and one form is posted", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        await opened();
        presses();
        presses();
        await vi.waitFor(() => expect(screen(), `the page is on "${screen()}" and says "${text("notice")}"`).toBe("send"), WAIT);
        expect({ posted: posted.length, asked }).toEqual({ posted: 1, asked: 1 });
    });

    it("A CODE THAT IS NOT THE TERMINAL'S FOR ALICE IS TYPED AND REFUSED, THEN THE TERMINAL'S: the approval that was refused is over, and the next press is taken: the device is asked once, and one form is posted", { timeout: 60_000 }, async () => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        await opened();
        presses("button", { code: terminal.codeForBob });
        await vi.waitFor(() => expect(screen() === "start" && up("notice"), `the page is on "${screen()}"`).toBe(true), WAIT);
        presses();
        await vi.waitFor(() => expect(screen(), `the page is on "${screen()}" and says "${text("notice")}"`).toBe("send"), WAIT);
        expect({ posted: posted.length, asked }).toEqual({ posted: 1, asked: 1 });
    });
});

describe("WHAT IS TYPED MAKES BOTH KEYS THE CHAIN NAMES FOR THE ACCOUNT (her first keys): the terminal is handed her signing key and her vault secret as it is by a passkey that answers, and the page says what the terminal was handed in the words of what the approval was given with", () => {
    /**
     * WHAT A HAND-OVER COMES TO, once the page is at rest, all that this file looks at: the screen and the first
     * screen's sentence; how often the device was asked; where the page posted to, and with which nonce; what the
     * terminal opens that to; which rows this browser gained, whom the signing key's row is for, and the note that a
     * terminal was handed it; what the window's own storage holds; and WHAT THE PAGE SAYS AFTER IT: the screen's title
     * and text, and, the text to paste being asked for, what the warning over it begins with.
     */
    const handed = async (before: ReturnType<typeof kept>, rest: ReturnType<typeof seen>, keys: Keys) => {
        const key = `key:${idOfPublic(hexToBytes(keys.active))}`;
        const [title, says] = [text("send-title"), text("send-text")];
        byId("cl-paste").fire("click");
        return {
            screen: rest.screen,
            notice: rest.says,
            asked,
            posted: posted.map(({ to, fields }) => ({ to, n: fields.n })),
            opens: posted.length === 1 ? await openedByTerminal(posted[0].fields.b) : "not one form was posted",
            added: rest.kept.ids.filter((id) => !before.ids.includes(id)),
            keptFor: (rows.get(key) as { account?: string } | undefined)?.account,
            note: rows.get(NOTE),
            local: rest.kept.local,
            title,
            says,
            overText: byId("paste-warning").children[0]?.textContent,
        };
    };
    /**
     * THE HAND-OVER OF HER FIRST KEYS AS `root` MAKES THEM: one form to the terminal's port on this computer, with the
     * link's nonce; the terminal opens it to her signing key and her vault secret on this network, good for five minutes;
     * this browser keeps that signing key for alice, and the note that a terminal was handed it. And the page's words
     * after it, which call what the terminal was handed `secret`: WRITTEN OUT (words.ts).
     */
    const handedOver = (root: Uint8Array, secret: string) => {
        const keys = keysOf(root);
        return {
            screen: "send",
            notice: "",
            posted: [{ to: TERMINAL, n: toB64Url(terminal.nonce) }],
            opens: { v: 3, chain: CHAIN_HEX, account: "alice", keyType: "secp256k1", privateKey: wifEncode(activeSecret(CHAIN, root, N, 0n, 0n)), expires: NOW_S + 300, secret: bytesToHex(vaultSecretOf(CHAIN, root, N)) },
            added: [`key:${idOfPublic(hexToBytes(keys.active))}`, NOTE],
            keptFor: "alice",
            note: { id: NOTE, at: NOW_S, publicKey: keys.active },
            title: "Look at your terminal",
            says: `A new tab was opened to tell your terminal. If the terminal now says it is signed in as alice, you can close this page. It can then act as alice until you replace the account's signing key. It will also be able to read everything sealed to alice on this network, in every app, including apps you have not opened yet: what was sealed before today and what is sealed later. It is handed ${secret}: while the terminal's vault is unlocked it can open your apps' sealed data and settings, and your wallets could be derived from that secret. Replacing the signing key does not take that back. The terminal's vault keeps that secret in its memory only, never in a file: it is gone when that vault stops or you sign the terminal out. ("Sign out other devices" in the account's settings replaces the signing key.)`,
            overText: `This text lets whoever has it act as alice until its signing key is replaced, and read everything sealed to alice, in every app, which cannot be taken back. It carries ${secret}: your apps' sealed data opens with it, and your wallets could be derived from it.`,
        };
    };

    it("HER SECRET KEY, TYPED where the vault here is opened with her secret key and the button asks for it: the device is asked nothing, the terminal is handed her keys, and the page calls what it was handed alice's vault secret, with no word of a passkey", { timeout: 60_000 }, async () => {
        const root = rootOfKey(HERS);
        await vaultOfKey();
        chain = keysOf(root);
        const { before, rest } = await approve("button", typesKey(typed(HERS)));
        expect(await handed(before, rest, keysOf(root))).toEqual({ ...handedOver(root, "alice's vault secret"), asked: 0, local: before.local });
    });

    it("A PASSKEY THAT GIVES NO SECRET, AND THE PASSWORD HER KEYS ARE MADE OF, TYPED FOR IT: the device is asked once, the terminal is handed her keys, the page calls what it was handed her passkey's secret, and the window's own storage has the note that this passkey works with a password", { timeout: 60_000 }, async () => {
        const root = rootOfKey(HERS);
        await vaultOf(root, new Uint8Array(16).fill(PASSKEY.id));
        chain = keysOf(root);
        answers = false;
        const { before, rest } = await approve("button", typesPassword(typed(HERS)));
        // (The note's name, and the passkey's id in it: WRITTEN OUT.)
        const note = { "psibase.passkey-fallback.v1": '{"09090909090909090909090909090909":true}' };
        expect(await handed(before, rest, keysOf(root))).toEqual({ ...handedOver(root, "your passkey's secret for alice"), asked: 1, local: { ...before.local, ...note } });
    });
});

describe("AFTER THE TERMINAL WAS HANDED THE KEY: the page shows the sealed record as a text to paste for the approved account's name and for no other; five minutes on it has forgotten the approval; and it says where the text could not be copied", () => {
    /** Alice's sign-in is approved with her passkey, and the page is on the screen that holds what was approved. */
    const handedOver = async () => {
        await vaultOfPasskey();
        chain = keysOf(rootOfPasskey(PASSKEY.answers));
        await approve();
    };
    /** The text to paste is asked for: the page asks for the account's name once more. */
    const asksForText = () => byId("cl-paste").fire("click");
    /** `name` is typed there and the form is sent: the screen that is up, what it says is wrong, and the text it shows. */
    const typesToSee = (name: string) => {
        byId("cl-confirm").value = name;
        byId("paste-form").fire("submit");
        return { screen: screen(), says: up("paste-bad") ? text("paste-bad") : "", shows: up("paste-shown") ? text("cl-text") : "" };
    };

    it("ANOTHER NAME THAN THE ONE APPROVED IS TYPED TO SEE THE TEXT (bob): that is not the account that was approved, and no text is shown; alice's name shows the sealed record that was posted", { timeout: 60_000 }, async () => {
        await handedOver();
        asksForText();
        expect(typesToSee("bob")).toEqual({ screen: "paste", says: "That is not the account you approved.", shows: "" });
        expect(typesToSee("alice")).toEqual({ screen: "paste", says: "", shows: posted[0].fields.b });
    });

    it("FIVE MINUTES PASS WITH THE TEXT SHOWN: the page says the approval was good for five minutes, the text is gone from it, and a press of what sent the record, asked for the text, showed it or copied it sets nothing off", { timeout: 60_000 }, async () => {
        await handedOver();
        asksForText();
        typesToSee("alice");
        // (What the page asked its window to run later: one thing, after five minutes. WRITTEN OUT.)
        expect(later.map(({ ms }) => ms)).toEqual([300_000]);
        later[0].run();
        for (const control of ["cl-send", "cl-send-again", "cl-paste", "cl-copy"]) byId(control).fire("click");
        byId("cl-confirm").value = "alice";
        byId("paste-form").fire("submit");
        expect({ screen: screen(), says: text("expired-text"), text: text("cl-text"), posted: posted.length }).toEqual({
            screen: "expired",
            says: "The approval for alice was good for five minutes. If your terminal is signed in as alice, close this page. If it is not, start the sign-in again in the terminal: it shows a new link.",
            text: "",
            posted: 1,
        });
    });

    it("THE TEXT IS COPIED, AND THIS BROWSER'S CLIPBOARD TAKES NO TEXT: the button says that it could not copy, and to select the text", { timeout: 60_000 }, async () => {
        await handedOver();
        asksForText();
        typesToSee("alice");
        byId("cl-copy").fire("click");
        await vi.waitFor(() => expect(text("cl-copy")).not.toBe(""), WAIT);
        expect(text("cl-copy")).toBe("Could not copy: select the text above");
    });
});
