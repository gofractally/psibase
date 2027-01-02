// A NEW ACCOUNT'S FIRST TRANSACTION ON THE SIGN-IN PAGE (activate-round.ts): what the page does for an address that
// names a round and carries what the app asked, with its hands stood in for: the note it takes, the end of the tab's
// note of a quiet round, what the vault still holds, the visit to the vault's page, the guest session, the passkey's
// keys, the chain's record, the send, the page's own log-in, the words it sets on the round's outcome or takes off
// it, the outcome it ends a round with, the outcome kept for the round as its reader hands it on, and the way back to
// the dock.
import { describe, expect, it, vi } from "vitest";

import { activateAddress } from "../../../../Home/ui/src/key-round";
import { activationDigest } from "../activation-digest";
import type { ActivationNote, EnrollOutcome } from "../enroll-note";
import { type ActivateHands, type ActivateNamed, activateNamed, activateStep } from "./activate-round";
import type { Activation } from "./activation-tx";
import type { ChainKey, Network } from "./device";
import { hexToBytes } from "./key-format";
import { type AccountKeys, Cancelled, Gone, type Returned, type Unlocked } from "./passkey";
import { NotKnown } from "./push-reply";

// (The vault's frame is not loaded for this: the page's passkey module is taken for its classes.)
vi.mock("../vault-client", () => ({ shareVaultFrame: () => undefined, warmVault: () => undefined, vaultRequest: async () => ({ ok: false, code: "unavailable" }) }));

/** Two rounds' words, made up here. */
const WORD = "a".repeat(32);
const OTHER = "b".repeat(32);
const PATH = "/@shop/new";
/** The app's arguments: sixteen bytes. */
const DATA = Uint8Array.from({ length: 16 }, (_, i) => 0xa0 + i);
const DATA_HEX = "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";
const ROUND: ActivateNamed = { word: WORD, name: "alice", app: "shop", method: "confirm", data: DATA };
const DIGEST = activationDigest(ROUND);
const NOTE: ActivationNote = { word: WORD, name: "alice", path: PATH, app: "shop", digest: DIGEST };
/** What the step kept, in order: a round ended as cancelled, or the words it set on the round's outcome (`words: null`: it took them off). */
type KeptByStep = { word: string; name: string; is: "cancelled"; cause: "other-keys" } | { word: string; name: string; words: string | null };
const NO_WORDS: KeptByStep = { word: WORD, name: "alice", words: null };
const worded = (words: string): KeptByStep => ({ word: WORD, name: "alice", words });
// Two secp256k1 keys as the vault answers them (hex DER): the owner key, and the key the account's devices sign with.
const KEY = "3036301006072a8648ce3d020106052b8104000a0322000279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
const ACTIVE_KEY = "3036301006072a8648ce3d020106052b8104000a03220002c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
const KEYS: AccountKeys = { owner: { key: KEY, seq: "0" }, active: { key: ACTIVE_KEY, seq: "0" }, signAsOwner: async () => "ab".repeat(64) };
const NET: Network = { siblingOrigin: (service) => `https://${service}.net.example`, token: "the passkey's guest" };
type Held = { owner: ChainKey; active: ChainKey };
/** The chain's record with both of the passkey's keys, each the first of its kind. */
const BOTH: Held = { owner: { key: KEY, seq: 0n }, active: { key: ACTIVE_KEY, seq: 0n } };
/** An outcome as its reader hands one on (../enroll-note.ts `outcomeOf`). */
type KeptOutcome = EnrollOutcome<Uint8Array, string>;
/** The page's own record of this sign-up: a vault was made for the round's word and name, for the app the address carries, with the passkey's two keys. */
const MADE_HERE: KeptOutcome = { word: WORD, name: "alice", is: "made", app: "shop", owner: hexToBytes(KEY), active: hexToBytes(ACTIVE_KEY) };
/** What the log-in is told where the account is one the person made in this sign-up. */
const AS_THEIR_CHOICE = ", as the account they made here";
/** The app's arguments with one byte of them another. */
const changed = (at: number) => DATA.map((byte, i) => (i === at ? 0 : byte));

/**
 * What a passkey unlocked, as far as the step uses it, and where the step has it from (`from`). At its `wipe` the
 * vault is told to forget it ("given up").
 */
const unlocked = (did: string[], from: string): Unlocked => ({ from, wipe: () => void did.push("given up") }) as unknown as Unlocked;

/**
 * The page's hands, and what was done with them, in order. `note`: what lies for the page to take. `held`: whether
 * the vault still holds what the passkey unlocked for this tab. `visit`: whether the visit to the vault's page begins.
 * `record`: what the chain holds of the name (nothing given: no record), or the error of a read that failed. `session`,
 * `keys`, `send`: what that hand fails with, where it fails. `enters`: whether the page's log-in enters the person.
 * `outcome`: what the outcome's reader hands the step, whatever word and name it is asked by (`askedFor` has those).
 * `quietEnded`: each time the tab's note of a quiet round was ended, after which of the things done (`did`).
 */
const hands = (
    at: { note?: ActivationNote; app?: string; held?: boolean; visit?: boolean; record?: Held | Error; session?: Error; keys?: Error; send?: Error; enters?: boolean; outcome?: KeptOutcome } = {},
) => {
    const did: string[] = [];
    const askedFor: [word: string, name: string][] = [];
    const kept: KeptByStep[] = [];
    const sent: Activation[] = [];
    const presses: (() => void)[] = [];
    const quietEnded: string[] = [];
    let note = at.note;
    const own: ActivateHands = {
        going: { app: at.app ?? "home", path: PATH },
        note: () => {
            did.push("note");
            const taken = note;
            note = undefined;
            return taken;
        },
        endQuiet: () => void quietEnded.push(`after ${did.at(-1) ?? "nothing"}`),
        held: async () => {
            did.push("held");
            return at.held ? unlocked(did, "the vault's hold") : undefined;
        },
        ask: (named, digest) => {
            did.push(`ask ${named.name} ${named.word === WORD ? "this round" : "another round"} ${digest === DIGEST ? "this digest" : "another digest"}`);
            // (Sent: the page is left, and this never answers. Not sent: it fails, in the page's own words.)
            return at.visit === false ? Promise.reject(new Error("The vault did not answer, so nothing was started.")) : new Promise<never>(() => undefined);
        },
        working: (name) => void did.push(`working ${name}`),
        needsPasskey: (name, press) => {
            did.push(`needs ${name}`);
            presses.push(press);
        },
        session: async (given) => {
            did.push(`session of ${(given as unknown as { from: string }).from}`);
            if (at.session) throw at.session;
            return NET;
        },
        keys: async (_given, name) => {
            did.push(`keys ${name}`);
            if (at.keys) throw at.keys;
            return KEYS;
        },
        record: async (net, name) => {
            did.push(`record ${name} as ${net.token}`);
            if (at.record instanceof Error) throw at.record;
            return at.record;
        },
        send: async (net, what, keys) => {
            did.push(`send as ${net.token} with ${keys === KEYS ? "the passkey's keys" : "other keys"}`);
            sent.push(what);
            if (at.send) throw at.send;
        },
        enter: async (given, name, madeHere) => {
            did.push(`enter ${name} with ${(given as unknown as { from: string }).from}${madeHere ? AS_THEIR_CHOICE : ""}`);
            return at.enters !== false;
        },
        outcome: (word, name) => {
            askedFor.push([word, name]);
            return at.outcome;
        },
        keep: (outcome) => {
            did.push("keep");
            kept.push(outcome);
        },
        keepWords: (word, name, words) => {
            did.push("words");
            kept.push({ word, name, words: words ?? null });
        },
        home: () => void did.push("home"),
    };
    return { own, did, kept, sent, presses, askedFor, quietEnded };
};
const back = (over: Partial<Returned> = {}): Returned => ({ resume: { kind: "activate", name: "alice", word: WORD, digest: DIGEST }, ...over });
/** What the step does from the guest session to the chain's record, for a hold of the vault's. */
const READ = ["working alice", "session of the vault's hold", "keys alice", "record alice as the passkey's guest"];
const SEND = "send as the passkey's guest with the passkey's keys";

describe("the round an address names, and what it carries", () => {
    const named = (search: string) => activateNamed(new URLSearchParams(search));
    const WHOLE = `app=home&path=%2F&activate=${WORD}&account=alice&service=shop&method=confirm&data=${DATA_HEX}`;

    it("A WORD, A NAME, A SERVICE, AN ACTION AND THE ARGUMENTS IN HEX: the round, with the arguments as their bytes", () => {
        expect(named(WHOLE)).toEqual(ROUND);
    });

    it("NO ARGUMENTS (`data=` with nothing after it) is a round too, with no bytes", () => {
        expect(named(WHOLE.replace(DATA_HEX, ""))).toEqual({ ...ROUND, data: new Uint8Array(0) });
    });

    it.each([
        ["arguments of every byte value", Uint8Array.from({ length: 256 }, (_, i) => i)],
        ["no arguments", new Uint8Array(0)],
    ])("THE ADDRESS THE DOCK WRITES FOR A FIRST TRANSACTION (Home ui key-round.ts `activateAddress`) IS READ AS IT WAS WRITTEN, with %s: the round's word and name, the app, the action as it was given, and the arguments as their bytes", (_what, data) => {
        const asked: ActivateNamed = { word: WORD, name: "alice", app: "shop", method: "Confirm_2", data };
        const address = new URL(activateAddress("https://supervisor.net.example", PATH, asked.word, asked.name, asked.app, asked.method, asked.data));
        expect(activateNamed(address.searchParams)).toEqual(asked);
    });

    it.each([
        ["no word", WHOLE.replace(`activate=${WORD}&`, "")],
        ["a word that is none", WHOLE.replace(WORD, "a-word")],
        ["no name", WHOLE.replace("account=alice&", "")],
        ["a name that is no account's", WHOLE.replace("account=alice", "account=Alice%21")],
        ["no service", WHOLE.replace("service=shop&", "")],
        ["no action", WHOLE.replace("method=confirm&", "")],
        ["no arguments member", WHOLE.replace(`&data=${DATA_HEX}`, "")],
        ["half a byte", WHOLE.replace(DATA_HEX, "a0a")],
        ["letters that are no hex", WHOLE.replace(DATA_HEX, "zz")],
        ["hex in capitals", WHOLE.replace(DATA_HEX, "A0A1")],
    ])("%s: no round", (_what, search) => {
        expect(named(search)).toBeUndefined();
    });
});

describe("the tab arrives from the dock", () => {
    it("THE NOTE IS THIS ROUND'S AND ITS DIGEST IS THAT OF WHAT THE ADDRESS CARRIES, the vault still holds what the passkey unlocked, and the chain has no record: the page says it is at work, logs the guest in, reads the record, SENDS WHAT THE ADDRESS CARRIES for the name, takes the words off the round's outcome AND WRITES NO OUTCOME OF ITS OWN, and enters by its own log-in. The tab is not sent back", async () => {
        const h = hands({ note: NOTE, held: true });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.sent, h.kept]).toEqual([["note", "held", ...READ, SEND, "words", "enter alice with the vault's hold"], [{ name: "alice", app: "shop", method: "confirm", data: DATA }], [NO_WORDS]]);
    });

    it("NO NOTE (an address names values and has nothing signed for them by itself): the vault is not asked, nothing is read, sent or kept; the tab goes back to the dock", async () => {
        const h = hands({ held: true });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.sent, h.kept]).toEqual([["note", "home"], [], []]);
    });

    it.each([
        ["another round's word", { ...NOTE, word: OTHER }],
        ["another name", { ...NOTE, name: "bob" }],
        ["another path", { ...NOTE, path: "/@shop/other" }],
        ["the digest of arguments that differ in one byte", { ...NOTE, digest: activationDigest({ ...ROUND, data: changed(15) }) }],
        ["the digest of another action", { ...NOTE, digest: activationDigest({ ...ROUND, method: "refund" }) }],
        ["the digest of another service", { ...NOTE, digest: activationDigest({ ...ROUND, app: "market" }) }],
    ])("THE NOTE THAT LIES THERE HAS %s: it is taken, the vault is not asked, nothing is sent or kept; the tab goes back", async (_what, note) => {
        const h = hands({ note, held: true });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.sent, h.kept]).toEqual([["note", "home"], [], []]);
    });

    it("THE ADDRESS NAMES ANOTHER APP THAN THE DOCK: no round. The note is not taken, nothing is sent, and the tab goes where the address says", async () => {
        const h = hands({ note: NOTE, held: true, app: "shop" });
        await activateStep(ROUND, undefined, h.own);
        expect(h.did).toEqual(["home"]);
    });

    it("THE ADDRESS NAMES NO ROUND WHOLE: the note is not taken, nothing is sent, and the tab goes back", async () => {
        const h = hands({ note: NOTE, held: true });
        await activateStep(undefined, undefined, h.own);
        expect(h.did).toEqual(["home"]);
    });
});

describe("the vault holds what the passkey unlocked no more", () => {
    it("AS THE TAB ARRIVES: the page asks for the passkey BY ITSELF, for this name, round and digest, and does nothing more: nothing is read, sent or kept, and no sentence is shown", async () => {
        const h = hands({ note: NOTE });
        void activateStep(ROUND, undefined, h.own);
        await vi.waitFor(() => expect(h.did).toEqual(["note", "held", "ask alice this round this digest"]));
    });

    it("AND THE VISITOR WAS NOT SENT TO THE VAULT'S PAGE: the one sentence, for the name. ITS PRESS ASKS AGAIN, and where that is not sent either, says the same again. Nothing is kept and the tab stays", async () => {
        const h = hands({ note: NOTE, visit: false });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.kept]).toEqual([["note", "held", "ask alice this round this digest", "needs alice"], []]);
        h.presses[0]();
        await vi.waitFor(() => expect(h.did.slice(4)).toEqual(["ask alice this round this digest", "needs alice"]));
    });

    it("WHILE THE PAGE WAS AT WORK, on the arrival from the dock (the owner key's signing answers that the hold is gone): the page asks for the passkey by itself, once; the failure is kept as no outcome and is said nowhere", async () => {
        const h = hands({ note: NOTE, held: true, send: new Gone("The passkey has to be used again.") });
        void activateStep(ROUND, undefined, h.own);
        await vi.waitFor(() => expect(h.did).toEqual(["note", "held", ...READ, SEND, "ask alice this round this digest"]));
    });

    it("WHILE THE PAGE WAS AT WORK, ON THE WAY BACK FROM THE VAULT'S PAGE: the page does NOT ask by itself a second time. The one sentence, and its press asks", async () => {
        const h = hands({ keys: new Gone("The passkey has to be used again.") });
        await activateStep(ROUND, back({ unlocked: unlocked(h.did, "the return") }), h.own);
        expect([h.did, h.kept]).toEqual([["working alice", "session of the return", "keys alice", "needs alice"], []]);
        h.presses[0]();
        expect(h.did.slice(4)).toEqual(["ask alice this round this digest"]);
    });
});

describe("the chain's record of the name, read before anything is signed", () => {
    it("BOTH KEYS OF THE PASSKEY, EACH THE FIRST OF ITS KIND: the account is under them already. Nothing is sent; the words are taken off the round's outcome, and the page enters", async () => {
        const h = hands({ note: NOTE, held: true, record: BOTH });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.sent, h.kept]).toEqual([["note", "held", ...READ, "words", "enter alice with the vault's hold"], [], [NO_WORDS]]);
    });

    it.each([
        ["another owner key", { ...BOTH, owner: { key: ACTIVE_KEY, seq: 0n } }],
        ["another signing key", { ...BOTH, active: { key: KEY, seq: 0n } }],
        ["the passkey's owner key as a later one of its kind", { ...BOTH, owner: { key: KEY, seq: 1n } }],
        ["the passkey's signing key as a later one of its kind", { ...BOTH, active: { key: ACTIVE_KEY, seq: 1n } }],
    ])("THE RECORD HOLDS %s: nothing is sent and nobody is entered. The round is kept as cancelled, cause `other-keys`, what the passkey unlocked is given up, and the tab goes back", async (_what, record) => {
        const h = hands({ note: NOTE, held: true, record });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.sent, h.kept]).toEqual([["note", "held", ...READ, "given up", "keep", "home"], [], [{ word: WORD, name: "alice", is: "cancelled", cause: "other-keys" }]]);
    });

    it.each([
        ["the record could not be read", { record: new Error("Could not read the account.") }, READ, "Could not read the account."],
        ["the node did not take the guest login", { session: new Error("The network did not accept the sign-in. Try again.") }, READ.slice(0, 2), "The network did not accept the sign-in. Try again."],
    ])("NOTHING IS SIGNED WHERE THE CHAIN WAS NOT READ (%s): THE WORDS AS THEY WERE SAID ARE SET ON THE ROUND'S OUTCOME, bare; nobody is entered, what the passkey unlocked stays with the vault, and the tab goes back", async (_what, fails, done, words) => {
        const h = hands({ note: NOTE, held: true, ...fails });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.sent, h.kept]).toEqual([["note", "held", ...done, "words", "home"], [], [worded(words)]]);
    });
});

describe("after the send", () => {
    it("IN A BLOCK, AND THE LOG-IN'S ONE READ DOES NOT SHOW THE PASSKEY'S KEYS: nothing failed. The round's outcome is left with no words, NO SENTENCE IS SHOWN, what the passkey unlocked is not given up, and the tab goes back to the dock. Nothing is read or sent a second time", async () => {
        const h = hands({ note: NOTE, held: true, enters: false });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.sent.length, h.kept, h.presses.length]).toEqual([["note", "held", ...READ, SEND, "words", "enter alice with the vault's hold", "home"], 1, [NO_WORDS], 0]);
    });

    it.each([
        [true, ["words", "enter alice with the vault's hold"]],
        [false, ["words", "enter alice with the vault's hold", "home"]],
    ])("AN OUTCOME THAT IS NOT KNOWN (no answer came) is no failure: no words are set on the round's outcome, and the page's log-in, with its one read, says which it was (it enters: %s)", async (enters, then) => {
        const h = hands({ note: NOTE, held: true, enters, send: new NotKnown("The network did not answer.") });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.kept]).toEqual([["note", "held", ...READ, SEND, ...then], [NO_WORDS]]);
    });

    it.each([
        ["the node refused it", "shop: alice has nothing to confirm"],
        ["it was turned down twice for its time", "The network turned this down twice because of its timing. Try again."],
        ["the owner key did not sign, for another cause than a hold that is gone", "The vault did not answer."],
    ])("NOT APPLIED (%s): THOSE WORDS ARE SET ON THE ROUND'S OUTCOME, bare, and nothing before or after them; nobody is entered, what the passkey unlocked stays with the vault, and the tab goes back", async (_what, words) => {
        const h = hands({ note: NOTE, held: true, send: new Error(words) });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.kept]).toEqual([["note", "held", ...READ, SEND, "words", "home"], [worded(words)]]);
    });
});

describe("the entry, and this page's own record of the sign-up", () => {
    it.each([
        ["the transaction is sent", {}, [SEND]],
        ["the chain's record holds both keys already, and nothing is sent", { record: BOTH }, []],
    ])("THE OUTCOME KEPT FOR THE ROUND'S WORD AND NAME SAYS A VAULT WAS MADE, FOR THE APP THE ADDRESS CARRIES, WITH THE PASSKEY'S TWO KEYS (%s): the log-in is told that the account is one the person made here. The outcome is asked for once, by the round's word and name", async (_what, at, sends) => {
        const h = hands({ note: NOTE, held: true, outcome: MADE_HERE, ...at });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.askedFor]).toEqual([["note", "held", ...READ, ...sends, "words", `enter alice with the vault's hold${AS_THEIR_CHOICE}`], [[WORD, "alice"]]]);
    });

    it.each<[string, KeptOutcome | undefined]>([
        ["no outcome is kept", undefined],
        ["the outcome names another app than the address carries", { ...MADE_HERE, app: "market" }],
        ["the outcome's owner key is not the one the log-in uses", { ...MADE_HERE, owner: hexToBytes(ACTIVE_KEY) }],
        ["the outcome's signing key is not the one the log-in uses", { ...MADE_HERE, active: hexToBytes(KEY) }],
        ["the outcome is another round's", { ...MADE_HERE, word: OTHER }],
        ["the outcome is another name's", { ...MADE_HERE, name: "bob" }],
        ["the outcome says no vault was made (an app and keys that lie beside it count for nothing)", { ...MADE_HERE, is: "cancelled", cause: "not-made" } as unknown as KeptOutcome],
    ])("NOT TOLD WHERE %s: the log-in goes on as one nobody pressed for, AND NOTHING ELSE CHANGES: the transaction is sent, the words are taken off, the person is entered, and no sentence is shown", async (_what, outcome) => {
        const h = hands({ note: NOTE, held: true, outcome });
        await activateStep(ROUND, undefined, h.own);
        expect([h.did, h.sent.length, h.presses.length]).toEqual([["note", "held", ...READ, SEND, "words", "enter alice with the vault's hold"], 1, 0]);
    });

    it("ON THE WAY BACK FROM THE VAULT'S PAGE the same record says it, of the keys the passkey unlocked there", async () => {
        const h = hands({ outcome: MADE_HERE });
        await activateStep(ROUND, back({ unlocked: unlocked(h.did, "the return") }), h.own);
        expect(h.did.at(-1)).toBe(`enter alice with the return${AS_THEIR_CHOICE}`);
    });
});

describe("the tab is back from the vault's page", () => {
    it("WITH WHAT IT ASKED FOR THERE, FOR THIS ROUND, NAME AND DIGEST: the step goes on with what the passkey unlocked, and takes no note", async () => {
        const h = hands({ note: NOTE });
        await activateStep(ROUND, back({ unlocked: unlocked(h.did, "the return") }), h.own);
        expect([h.did, h.sent.length, h.kept]).toEqual([["working alice", "session of the return", "keys alice", "record alice as the passkey's guest", SEND, "words", "enter alice with the return"], 1, [NO_WORDS]]);
    });

    it.each([
        ["for another round's word", back({ resume: { kind: "activate", name: "alice", word: OTHER, digest: DIGEST } })],
        ["for another name", back({ resume: { kind: "activate", name: "bob", word: WORD, digest: DIGEST } })],
        ["for values with another digest", back({ resume: { kind: "activate", name: "alice", word: WORD, digest: activationDigest({ ...ROUND, data: changed(0) }) } })],
        ["as a sign-in, not this step", back({ resume: { kind: "signin", name: "alice" } })],
        ["as an enrollment's round", back({ resume: { kind: "enroll", name: "alice", word: WORD, app: "shop" } })],
    ])("WHAT THIS TAB ASKED FOR THERE WAS %s: nothing is read, sent or kept; what the passkey unlocked is given up, and the tab goes back", async (_what, returned) => {
        const h = hands({ note: NOTE });
        await activateStep(ROUND, { ...returned, unlocked: unlocked(h.did, "the return") }, h.own);
        expect([h.did, h.sent, h.kept]).toEqual([["given up", "home"], [], []]);
    });

    it("WITH NOTHING (the person gave the passkey up): the one sentence, for the name, and the tab stays. Nothing is read, sent or kept; THE PRESS asks for the passkey for this name, round and digest", async () => {
        const h = hands({ note: NOTE });
        await activateStep(ROUND, back({ error: new Cancelled() }), h.own);
        expect([h.did, h.sent, h.kept]).toEqual([["needs alice"], [], []]);
        h.presses[0]();
        expect(h.did.slice(1)).toEqual(["ask alice this round this digest"]);
    });

    it("AT AN ADDRESS THAT NAMES ANOTHER APP THAN THE DOCK: no round, whatever the tab came back with. What the passkey unlocked is given up, and nothing is read, sent or kept", async () => {
        const h = hands({ app: "shop" });
        await activateStep(ROUND, back({ unlocked: unlocked(h.did, "the return") }), h.own);
        expect([h.did, h.kept]).toEqual([["given up", "home"], []]);
    });
});

describe("this tab's note of a quiet round", () => {
    it.each([
        ["the vault still holds what the passkey unlocked, and the step goes on to the log-in", { held: true }, "enter alice with the vault's hold"],
        ["the vault holds it no more, and the visitor was not sent to the vault's page", { visit: false }, "needs alice"],
    ])("ENDED ON A NOTE TAKEN THAT IS THIS ROUND'S (%s): once, as the note is taken, before the vault is asked for anything", async (_what, at, last) => {
        const h = hands({ note: NOTE, ...at });
        await activateStep(ROUND, undefined, h.own);
        expect([h.quietEnded, h.did.at(-1)]).toEqual([["after note"], last]);
    });

    it.each([
        ["with what the passkey unlocked there", (did: string[]) => back({ unlocked: unlocked(did, "the return") }), "enter alice with the return"],
        ["with nothing (the person gave the passkey up)", () => back({ error: new Cancelled() }), "needs alice"],
    ])("ENDED ON A RETURN FROM THE VAULT'S PAGE THAT IS THIS ROUND'S, %s: once, before anything else is done, and no note is taken", async (_what, returned, last) => {
        const h = hands({ note: NOTE });
        await activateStep(ROUND, returned(h.did), h.own);
        expect([h.quietEnded, h.did.at(-1), h.did.includes("note")]).toEqual([["after nothing"], last, false]);
    });

    it.each<[string, ActivateNamed | undefined, Returned | undefined, Parameters<typeof hands>[0]]>([
        ["the address names a round and no note lies there", ROUND, undefined, { held: true }],
        ["the note that lies there is another round's", ROUND, undefined, { held: true, note: { ...NOTE, word: OTHER } }],
        ["the note that lies there has the digest of other arguments", ROUND, undefined, { held: true, note: { ...NOTE, digest: activationDigest({ ...ROUND, data: changed(0) }) } }],
        ["the tab is back with what it asked for there for another round", ROUND, back({ resume: { kind: "activate", name: "alice", word: OTHER, digest: DIGEST } }), {}],
        ["the tab is back with what it asked for there as a sign-in", ROUND, back({ resume: { kind: "signin", name: "alice" } }), {}],
        ["the address names another app than the dock, though this round's note lies there", ROUND, undefined, { held: true, note: NOTE, app: "shop" }],
        ["the address names another app than the dock, and the tab is back as for this round", ROUND, back(), { app: "shop" }],
        ["the address names no round whole, though a note lies there", undefined, undefined, { held: true, note: NOTE }],
    ])("NOT ENDED WHERE %s: the tab's note stays as it lies, and the tab goes back", async (_what, named, returned, at) => {
        const h = hands(at);
        await activateStep(named, returned, h.own);
        expect([h.quietEnded, h.did.at(-1)]).toEqual([[], "home"]);
    });
});

// WHAT DOES NOT COMPILE. Held by the forced type check, which reads this file (the package's `typecheck`): the marked
// line below is an error, and a marked line that stops being one is itself an error there (an unused
// `@ts-expect-error`). NEVER RUN: a test run checks no types.
const _doesNotCompile = (own: ActivateHands): void => {
    // @ts-expect-error THE STEP HANDS THE OUTCOME'S WRITER A ROUND ENDED AS CANCELLED AND NOTHING ELSE: no outcome with a key. FAULT (`keep` takes any outcome): the type check is red at this line.
    own.keep({ word: WORD, name: "alice", is: "made", app: "shop", owner: KEY, active: ACTIVE_KEY });
};
