// AN ACCOUNT THAT SIGNS IN HERE WITH ITS SECRET KEY IS NEVER ASKED FOR A PASSKEY BY THE PAGES THEMSELVES
// (gofractally/psibase#3310): what this browser's record holds of it (device.ts), and what the vault's page is asked
// on each road that names no way of its own.
//
// Such an account was sent to the passkey question with the id that stands in for its key named as a passkey's; no
// device has a passkey of that id, and on an iPhone the system's own sheet then covered the way out.
//
// The vault's frame, the node and the plugins are stand-ins. A visit to the vault's page is seen as the address the
// page leaves for (`leave`): nothing is waited for by the clock.
//
// FOR A SIGN-IN THE CHAIN BEARS OUT (`claimByName`) THE NODE IS STOOD IN FOR AS device-record.test.ts STANDS IN FOR
// IT: the account signed in to is one of the auth service's own vectors
// (packages/system/AuthSig/test/vectors/record-pql.json, read, not copied: each answer was written by the running
// service). The node has ONE door, the service's `/pql`, and answers there the two prepared queries the pages ask of
// an account of the file, each for what it is: the record's, with the file's packed bytes for the account asked, and
// the one for the recovery requests that wait, with the file's packed answer for a record of which none waits. Any
// other question at that door is not answered (404), and the last test below holds the stand-in to that. A request to
// any other address fails with words that name the address, and is noted (`strays`): the accounts' check takes a read
// that failed as "could not ask" and leaves the entry, so every test also holds that no request went astray. The
// vault's frame says the account's keys under what was used are the two that record names, made with the record's two
// numbers.
//
// A SECOND DOOR, FOR THE PASSKEY'S LIST (`syncAccounts`; gofractally/psibase#3409): the service that keeps a passkey's
// list of accounts answers at the one place the vault's stand-in names for what was used (`LOCATOR`) with a sealed
// list, which the vault's stand-in opens as the accounts a test put on it (`onList`). Any other place at that service
// is no door. What the vault's frame was asked (its ops, in order) and what the plugins were told are recorded.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type PlainKey = { key: string; seq: number };
type Case = { account: string; answer: string; record: null | { owner: PlainKey; active: PlainKey } };
type RequestsCase = { ids: number[] | null; answer: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: Case[]; recovery: { requests: { cases: RequestsCase[] } } };
const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** The account the sign-ins are made to: one of the file's that is in use. */
const SIGNED = "alice";
const RECORD = file.cases.find((each) => each.account === SIGNED)!.record!;

/** The vault's frame: an account's keys under what was used are the keys the chain has; a visit to its page is begun. */
const KEYS = { owner: { key: RECORD.owner.key, seq: String(RECORD.owner.seq) }, active: { key: RECORD.active.key, seq: String(RECORD.active.seq) } };
/** Where the passkey's list is kept, as the vault says it for what was used; and the accounts the list opens as. */
const LOCATOR = "10ca7e";
let onList: { name: string; ownerSeq: string; activeSeq: string }[] = [];
/** What the vault's frame was asked, by its ops in order; and what the plugins were told, each as `<method> <what it was given>`. */
let vaultOps: string[] = [];
let pluginCalls: string[] = [];
vi.mock("../vault-client", () => ({
    shareVaultFrame: () => undefined,
    warmVault: () => undefined,
    vaultRequest: async (_service: string, _account: string, request: { op: string }) => {
        vaultOps.push(request.op);
        if (request.op === "pk/account-keys") return { ok: true, value: KEYS };
        if (request.op === "pk/open-vault") return { ok: true, value: { outcome: "unlocked" } };
        if (request.op === "pk/list-locator") return { ok: true, value: { locator: LOCATOR } };
        if (request.op === "pk/list-open") return { ok: true, value: { accounts: onList } };
        return { ok: true, value: {} };
    },
}));
/** The page leaves for the vault's page: the address it leaves for is handed to whoever waits for it. */
let gone: (href: string) => void = () => undefined;
vi.mock("./in-dock", () => ({
    leave: (href: string) => gone(href),
    topAddress: () => new URL("https://supervisor.net.test/sign-in.html?app=tokens"),
}));
/** The plugins take whatever they are told; but for the one method a test has them refuse (`refused`), with these words. */
let refused: { method: string; words: string } | undefined;
vi.mock("@psibase/common-lib", async (original) => ({
    ...(await original<typeof import("@psibase/common-lib")>()),
    getSupervisor: () => ({
        functionCall: async (call: { method: string; params: unknown[] }) => {
            pluginCalls.push([call.method, ...call.params].join(" "));
            if (call.method === refused?.method) throw new Error(refused.words);
        },
    }),
}));

import { recordRequest } from "../../../../Vault/ui/src/auth-record";
import { requestsRequest } from "../auth-requests";
import { noteLeft, noteSignedOut, takeLeft, takeSignedOut } from "../left-list";
import { chooserRow } from "./chooser-row";
import {
    type Network,
    chooseWayFor,
    claimByName,
    credentialFor,
    fetchRecord,
    inHere,
    keptKeyReplaced,
    loadDevice,
    loginFor,
    openedHereBy,
    recheckDevice,
    rememberOnDevice,
    settleWayFor,
    signedInAs,
    signsInHere,
    syncAccounts,
    vaultStepSentOn,
    wayBackHere,
    withWayFor,
} from "./device";
import { vaultPageAddress } from "./enter";
import { replacedWords } from "./once-more";
import { type Unlocked, chooseOtherWay, leaveWayToVault, readPasskey, toExportKeyPage } from "./passkey";

const DEVICE = "psibase.accounts.v1";
/** Ids as the vault says them (base64url): what stands in for a typed secret key, and a passkey's own. */
const STAND_IN = "c3RhbmQtaW4taWQ";
const PASSKEY = "cGFzc2tleS1pZA";
const keep = (accounts: object[]) => window.localStorage.setItem(DEVICE, JSON.stringify({ accounts }));
const entryOf = (name: string) => loadDevice().accounts.find((a) => a.name === name);
const listed = (name: string, more: object = {}) => ({ name, ownerSeq: "0", activeSeq: "0", held: true, ...more });
/** `SIGNED`'s entry as a sign-in the chain bears out writes it: with the two numbers its keys are made with. */
const signedIn = (more: object) => listed(SIGNED, { ownerSeq: KEYS.owner.seq, activeSeq: KEYS.active.seq, ...more });

const AUTH = "https://auth-sig.net.test";
/** The service that keeps a passkey's list of accounts. */
const LIST = "https://x-signup.net.test";
const net: Network = { siblingOrigin: (service) => `https://${service}.net.test`, token: "t" };
/** What the vault says of what was just used: `byKey`, a secret key typed in a passkey's place. */
const used = (credentialId: string, byKey: boolean): Unlocked => ({
    handle: "h",
    chainId: new Uint8Array(32),
    guest: { publicKey: "g", sign: async () => "" },
    credentialId,
    byKey,
    wipe: () => undefined,
});

/** The address of the vault's page the visitor is sent to, as `go` asks for it. */
const sentTo = async (go: () => unknown): Promise<URLSearchParams> => {
    const left = new Promise<string>((resolve) => (gone = resolve));
    void go();
    return new URL(await left).searchParams;
};
/** A log-in to `name` that names no way of its own, as the sign-in page makes it (main.ts `signIn`). */
const logIn = (name: string) =>
    sentTo(() => {
        chooseWayFor(name);
        return readPasskey(credentialFor(name), { kind: "signin", name }, false, name);
    });

/**
 * The file's packed answer to the question for the recovery requests that wait, in the case whose stored ids are
 * `ids` (null: no record). Such an answer names no account, so it stands for any account's whose requests are those.
 */
const waiting = (ids: number[] | null) => file.recovery.requests.cases.find((each) => JSON.stringify(each.ids) === JSON.stringify(ids))!.answer;
/**
 * The answer to `asked` (a question's bytes as hex) where it is the question for the recovery requests that wait of
 * an account of the file: none waits (and of the account the file has no record of: no record). Else nothing.
 */
const requestsAnswer = (asked: string) => {
    const of = file.cases.find((each) => hex(requestsRequest(each.account)) === asked);
    return of && waiting(of.record ? [] : null);
};

/** The addresses asked at that are no door of the stand-in's. */
let strays: string[] = [];
beforeEach(() => {
    window.localStorage.clear();
    window.sessionStorage.clear();
    leaveWayToVault();
    takeSignedOut();
    takeLeft();
    refused = undefined;
    strays = [];
    onList = [];
    vaultOps = [];
    pluginCalls = [];
    // (The chain, at its one door: the account's record as the auth service packed it, and no recovery request that
    // waits, each to its own question; any other question is not answered.)
    vi.stubGlobal("fetch", async (url: string, init: { body: Uint8Array | string }) => {
        if (url === `${AUTH}/pql`) {
            const asked = typeof init.body === "string" ? "" : hex(init.body);
            const answer = file.cases.find((each) => hex(recordRequest(each.account)) === asked)?.answer ?? requestsAnswer(asked);
            return { ok: answer !== undefined, status: answer === undefined ? 404 : 200, arrayBuffer: async () => bytesOf(answer ?? "").slice().buffer };
        }
        // (The passkey's list, at the one place the vault names for what was used: sealed, and the vault opens it.)
        if (url === `${LIST}/list/${LOCATOR}`) return { ok: true, status: 200, json: async () => ({ blob: "5ea1ed", version: 1 }) };
        strays.push(url);
        throw new Error(`The stand-in for the node has no door at ${url}.`);
    });
});
afterEach(() => expect(strays, `asked at what is no door of the node's: ${[...new Set(strays)].join(", ")}`).toEqual([]));

describe("the record of an account, by what opened it here (`claimByName`: a sign-in the chain bears out)", () => {
    it("SIGNED IN TO WITH ITS SECRET KEY: the account is marked as one that signs in here with its key", async () => {
        await claimByName(net, used(STAND_IN, true), SIGNED);
        expect(entryOf(SIGNED)).toEqual(signedIn({ credentialId: STAND_IN, byKey: true }));
    });
    it("SIGNED IN TO WITH A PASSKEY: its id, and no mark", async () => {
        await claimByName(net, used(PASSKEY, false), SIGNED);
        expect(entryOf(SIGNED)).toEqual(signedIn({ credentialId: PASSKEY }));
    });
    it("A PASSKEY THAT LATER OPENS THE SAME ACCOUNT HERE TAKES THE MARK AWAY", async () => {
        await claimByName(net, used(STAND_IN, true), SIGNED);
        await claimByName(net, used(PASSKEY, false), SIGNED);
        expect(signsInHere(SIGNED)).toBe("passkey");
    });
    it("A RECORD FROM BEFORE THE KIND WAS TOLD (a stand-in id, no mark) is read as it stands, with no guess: a passkey's", () => {
        keep([listed("kay", { credentialId: STAND_IN })]);
        expect(signsInHere("kay")).toBe("passkey");
    });
    it("and is marked once the vault says the id is a key's: at the account's next sign-in with its key", async () => {
        keep([listed(SIGNED, { credentialId: STAND_IN })]);
        await claimByName(net, used(STAND_IN, true), SIGNED);
        expect(signsInHere(SIGNED)).toBe("key");
    });
    it("THE MARK GOES ON WITH THE ID when the account's entry is written again from the chain's facts", () => {
        keep([listed("kay", { credentialId: STAND_IN, byKey: true })]);
        rememberOnDevice({ name: "kay", ownerSeq: "1", activeSeq: "2" }, false, false);
        expect(entryOf("kay")).toEqual({ name: "kay", ownerSeq: "1", activeSeq: "2", held: false, credentialId: STAND_IN, byKey: true });
    });
    it("an account that is listed with nothing noted of what opened it, and one that is not listed: unknown", () => {
        keep([listed("ned")]);
        expect([signsInHere("ned"), signsInHere("nobody")]).toEqual(["unknown", "unknown"]);
    });
});

describe("which passkey the device is asked for by its id (`credentialFor`)", () => {
    it("NONE for an account that signs in here with its key: its id stands in for a passkey's, and no device has one", () => {
        keep([listed("kay", { credentialId: STAND_IN, byKey: true })]);
        expect(credentialFor("kay")).toBeUndefined();
    });
    it("the account's own passkey where this browser knows one, as before", () => {
        keep([listed("pat", { credentialId: PASSKEY })]);
        expect(new TextDecoder().decode(credentialFor("pat"))).toBe("passkey-id");
    });
});

describe("whether what was just used is what opened the account here (`openedHereBy`)", () => {
    beforeEach(() => keep([listed("kay", { credentialId: STAND_IN, byKey: true }), listed("pat", { credentialId: PASSKEY })]));
    it("the same key typed again: yes", () => {
        expect(openedHereBy("kay", { credentialId: STAND_IN, byKey: true })).toBe(true);
    });
    it("another key: no", () => {
        expect(openedHereBy("kay", { credentialId: "YW5vdGhlcg", byKey: true })).toBe(false);
    });
    it("the same id said to be a passkey's: no (the kind is part of it)", () => {
        expect(openedHereBy("kay", { credentialId: STAND_IN, byKey: false })).toBe(false);
    });
    it("a passkey account's own passkey: yes", () => {
        expect(openedHereBy("pat", { credentialId: PASSKEY, byKey: false })).toBe(true);
    });
});

describe("WHAT THE VAULT'S PAGE IS ASKED on a log-in that names no way of its own: \"Continue as <name>\" where the vault holds no key for the account, and the first screen's \"Log in\" with the name typed", () => {
    it("AN ACCOUNT THAT SIGNS IN HERE WITH ITS KEY: the KEY is asked for (`other=1`), for that account", async () => {
        keep([listed("kay", { credentialId: STAND_IN, byKey: true })]);
        const asked = await logIn("kay");
        expect([asked.get("do"), asked.get("other"), asked.get("account")]).toEqual(["get", "1", "kay"]);
    });
    it("and NO passkey is named to the device: the stand-in id is not in the address", async () => {
        keep([listed("kay", { credentialId: STAND_IN, byKey: true })]);
        expect((await logIn("kay")).has("credential")).toBe(false);
    });
    it("AN ACCOUNT WITH A PASSKEY: its passkey is asked for by its id and nothing is said of another way, as before", async () => {
        keep([listed("pat", { credentialId: PASSKEY })]);
        const asked = await logIn("pat");
        expect([asked.get("do"), asked.get("other"), asked.get("credential"), asked.get("account")]).toEqual(["get", null, PASSKEY, "pat"]);
    });
    it("A NAME THIS BROWSER KNOWS NOTHING OF: a passkey, whichever the device offers, as before", async () => {
        const asked = await logIn("ned");
        expect([asked.get("do"), asked.get("other"), asked.get("credential")]).toEqual(["get", null, null]);
    });
    it("THE WAY IS EACH LOG-IN'S OWN: a passkey account after a key account is asked for its passkey", async () => {
        keep([listed("kay", { credentialId: STAND_IN, byKey: true }), listed("pat", { credentialId: PASSKEY })]);
        await logIn("kay");
        expect((await logIn("pat")).get("other")).toBeNull();
    });
});

describe("THE VAULT'S OTHER PAGES THAT ASK FOR WHAT OPENS AN ACCOUNT are told the same of a key account, and nothing of any other", () => {
    beforeEach(() => keep([listed("kay", { credentialId: STAND_IN, byKey: true }), listed("pat", { credentialId: PASSKEY })]));
    /** The page that shows an account's signing key, as the manage step goes to it (manage.ts `exportKey`). */
    const toExport = (name: string) =>
        sentTo(() => {
            chooseWayFor(name);
            return toExportKeyPage(name, 0n, 0n, "https://supervisor.net.test/sign-in.html?step=manage");
        });
    it("the page that shows the signing key, for a key account: `other=1`", async () => {
        expect((await toExport("kay")).get("other")).toBe("1");
    });
    it("the page that shows the signing key, for a passkey account: as before", async () => {
        expect(Object.fromEntries(await toExport("pat"))).toEqual({ do: "export", account: "pat", owner: "0", active: "0", return: "https://supervisor.net.test/sign-in.html?step=manage" });
    });
    it("the vault's unlock (`do=vault`), for a key account: `other=1` beside what was asked", () => {
        expect(withWayFor("kay", { do: "vault", account: "kay" })).toEqual({ do: "vault", account: "kay", other: "1" });
    });
    it("the vault's unlock, for a passkey account and for a name this browser does not list: as it was", () => {
        expect([withWayFor("pat", { do: "vault", account: "pat" }), withWayFor("ned", { do: "vault" })]).toEqual([{ do: "vault", account: "pat" }, { do: "vault" }]);
    });
    /** A link of the old kind to this page (`step=vault`), with everything the vault's unlock reads in its own address written into it. */
    const oldLink = (account: string) => new URLSearchParams({ step: "vault", account, return: "https://home.net.test/", fresh: "1", again: "1", other: "0" });
    it("A `step=vault` LINK IS SENT ON WITH ITS ACCOUNT AND ITS WAY BACK, AND NOTHING ELSE OF ITS ADDRESS", () => {
        expect(vaultStepSentOn(oldLink("pat"))).toEqual({ do: "vault", account: "pat", return: "https://home.net.test/" });
    });
    it("and, for a key account, with this page's own word of the way: `other=1`", () => {
        expect(vaultStepSentOn(oldLink("kay"))).toEqual({ do: "vault", account: "kay", return: "https://home.net.test/", other: "1" });
    });
    it("a link that names no account and no way back is sent on with neither", () => {
        expect(vaultStepSentOn(new URLSearchParams({ step: "vault" }))).toEqual({ do: "vault" });
    });
    const grantPage = (byKey: boolean) => new URL(vaultPageAddress("https://vault.net.test", new URLSearchParams(), { account: "kay", app: "home", back: "https://supervisor.net.test/sign-in.html", byKey })).searchParams;
    it("the vault's page on the way into an app (`grant.html`), for a key account: `other=1`", () => {
        expect(grantPage(true).get("other")).toBe("1");
    });
    it("and for any other account: nothing of another way", () => {
        expect(Object.fromEntries(grantPage(false))).toEqual({ account: "kay", app: "home", return: "https://supervisor.net.test/sign-in.html" });
    });
});

// THE WORD HAS THREE VALUES (gofractally/psibase#3314): `other=1` the key; `other=0` a passkey, because the person
// pressed for one against this browser's record of the account; nothing where neither was said, and then the vault's
// own record of the account decides which is asked first.
describe("WHAT THE VAULT'S PAGE IS ASKED on a press of a chooser's row (account.ts: `ctx.logIn(name, row.how === \"log-in-other\")`, then main.ts `signIn`)", () => {
    /** The press of `name`'s row, with the chooser's small link pressed (`other`) or not. */
    const press = (name: string, other: boolean) =>
        sentTo(() => {
            chooseOtherWay(chooserRow(entryOf(name)!, other).how === "log-in-other");
            settleWayFor(name);
            return readPasskey(credentialFor(name), { kind: "signin", name }, false, name);
        });
    beforeEach(() => keep([listed("kay", { credentialId: STAND_IN, byKey: true, signedOut: true }), listed("pat", { credentialId: PASSKEY, signedOut: true })]));
    it("a key account's row: the key (`other=1`), and no passkey named", async () => {
        const asked = await press("kay", false);
        expect([asked.get("other"), asked.get("credential")]).toEqual(["1", null]);
    });
    it("a key account's row after \"Use a passkey\": A PASSKEY, PRESSED FOR AGAINST THE RECORD (`other=0`), whichever the device offers; the stand-in id is still not named", async () => {
        const asked = await press("kay", true);
        expect([asked.get("other"), asked.get("credential")]).toEqual(["0", null]);
    });
    it("a passkey account's row: its passkey, by its id, and NOTHING is said of the way: no record is pressed against", async () => {
        const asked = await press("pat", false);
        expect([asked.get("other"), asked.get("credential")]).toEqual([null, PASSKEY]);
    });
    it("a passkey account's row after \"Other options\": the key (`other=1`)", async () => {
        expect((await press("pat", true)).get("other")).toBe("1");
    });
    it("THE PRESS IS THAT LOG-IN'S OWN: a passkey account's log-in that names no way, after it, says nothing", async () => {
        await press("kay", true);
        expect((await logIn("pat")).get("other")).toBeNull();
    });
    it("and the key account's own log-in that names no way, after it, asks for the key again", async () => {
        await press("kay", true);
        expect((await logIn("kay")).get("other")).toBe("1");
    });
});

// ITS KEYS WERE REPLACED (gofractally/psibase#3369). A key account's keys are made of the typed key and the two
// numbers, exactly as a passkey's are (Vault passkey/secret-key.ts), so this browser's numbers speak for the key it
// keeps for it (device.ts `numbersSpeakFor`). Not so a key that was BROUGHT IN, pasted from a key file
// (keys-replaced.test.ts). So a key account is told that its keys were replaced as any other account is, and the
// screen names its secret key as the way back in, never a passkey.
describe("A KEY ACCOUNT WHOSE KEYS WERE REPLACED is told so as any other account is, in the words for its key", () => {
    // (This browser's record has the signing key's number one less than the account's record names now: the signing
    // key was replaced since.)
    beforeEach(() => keep([signedIn({ activeSeq: String(RECORD.active.seq - 1), credentialId: STAND_IN, byKey: true })]));
    it("THE ACCOUNTS' CHECK (`recheckDevice`) marks it as not held", async () => {
        await recheckDevice(net);
        expect(entryOf(SIGNED)?.held).toBe(false);
    });
    it("THE PAGE AN APP SENT THE VISITOR BACK TO (`keptKeyReplaced`) says the same of it", async () => {
        expect(keptKeyReplaced(true, loadDevice().accounts, SIGNED, await fetchRecord(AUTH, SIGNED, net.token))).toBe(true);
    });
    it("AND THE SCREEN THAT SAYS SO NAMES ITS SECRET KEY: after the check it is still an account that signs in here with its key", async () => {
        await recheckDevice(net);
        expect(replacedWords(SIGNED, signsInHere(SIGNED))).toBe(`The keys of ${SIGNED} were replaced on another device, so this browser can no longer sign as ${SIGNED}. Log in with ${SIGNED}'s secret key to use it here again.`);
    });
});

// AN ACCOUNT THE DOCK SIGNED OUT (gofractally/psibase#3409) IS IN AGAIN ONLY BY ITS OWN LOG-IN ON THE SIGN-IN PAGE. The
// roads that write its entry in this browser's record, each at its own seam: the log-in the chain bears out, and the
// passkey's list. (The mechanism itself, `rememberOnDevice`, and who is in, `inHere`: signed-out.test.ts.)
describe("AN ACCOUNT THE DOCK SIGNED OUT, logged in to again with what opens it (`claimByName`)", () => {
    it("its entry is written anew without the mark, it is in, and the note of its sign-out is dropped", async () => {
        keep([signedIn({ credentialId: PASSKEY, signedOut: true })]);
        noteSignedOut(SIGNED);
        expect({ answer: await claimByName(net, used(PASSKEY, false), SIGNED), entry: entryOf(SIGNED), in: inHere(SIGNED), noted: takeSignedOut() }).toEqual({
            answer: "held",
            entry: signedIn({ credentialId: PASSKEY }),
            in: true,
            noted: [],
        });
    });
});

describe("THE PASSKEY'S LIST (`syncAccounts`) and an account the dock signed out, which the list names", () => {
    const named = { name: SIGNED, ownerSeq: KEYS.owner.seq, activeSeq: KEYS.active.seq };

    it("HELD HERE WITH THE KEYS THE NETWORK NAMES NOW: THE ENTRY IS LEFT AS IT IS. The list is no way in: the mark stays, it is not in, the note of its sign-out stays, the vault is handed no key and the plugins are told nothing", async () => {
        keep([signedIn({ credentialId: PASSKEY, signedOut: true })]);
        noteSignedOut(SIGNED);
        onList = [named];
        expect({ names: await syncAccounts(net, used(PASSKEY, false)), entry: entryOf(SIGNED), in: inHere(SIGNED), vault: vaultOps, plugins: pluginCalls, noted: takeSignedOut() }).toEqual({
            names: [SIGNED],
            entry: signedIn({ credentialId: PASSKEY, signedOut: true }),
            in: false,
            // (Where the list is, the list opened, and the account's keys under what was used: once for the list's name, once for the entry kept here.)
            vault: ["pk/list-locator", "pk/list-open", "pk/account-keys", "pk/account-keys"],
            plugins: [],
            noted: [SIGNED],
        });
    });

    it("ITS KEYS WERE REPLACED SINCE (this browser's numbers are not the network's): the vault is handed the present key, the plugins are told, and the entry is written anew with the network's numbers: no mark, it is in, and the note of its sign-out is dropped", async () => {
        keep([signedIn({ activeSeq: String(RECORD.active.seq - 1), credentialId: PASSKEY, signedOut: true })]);
        noteSignedOut(SIGNED);
        onList = [named];
        expect({ names: await syncAccounts(net, used(PASSKEY, false)), entry: entryOf(SIGNED), in: inHere(SIGNED), vault: vaultOps, plugins: pluginCalls, noted: takeSignedOut() }).toEqual({
            names: [SIGNED],
            entry: signedIn({ credentialId: PASSKEY }),
            in: true,
            vault: ["pk/list-locator", "pk/list-open", "pk/account-keys", "pk/adopt", "pk/account-keys"],
            plugins: [`adoptVaultAccountFor supervisor ${SIGNED}`],
            noted: [],
        });
    });

    it("NOBODY IN FRONT STAYS NOBODY THROUGH IT: what the passkey notes for other networks is written to the record, and no account is put in front by that write", async () => {
        // (An account listed with its key, and nobody stored as the one in front.)
        keep([signedIn({ credentialId: PASSKEY })]);
        await syncAccounts(net, { ...used(PASSKEY, false), notes: { accounts: ["zed@00ff"] } });
        const stored = JSON.parse(window.localStorage.getItem(DEVICE)!) as { current?: string; notedElsewhere?: string[] };
        expect({ front: signedInAs(), stored: stored.current, elsewhere: stored.notedElsewhere }).toEqual({ front: undefined, stored: undefined, elsewhere: ["zed@00ff"] });
    });
});

// A STALE NOTE DOES NOT END A FRESH SESSION (gofractally/psibase#3409). The note that an app was left stands until the
// app's session was ended (../left-list.ts), which may be a later page's doing. A log-in made for the app meanwhile is
// newer than the note: the next sign-in page would take the app up, leave it in the record and end the session just
// made, a log-out nobody asked for. So the one function that logs an account in to an app drops the app's note.
describe("A LOG-IN MADE FOR AN APP (`loginFor`) and the note that the app was left", () => {
    it("THE APP'S NOTE IS DROPPED BY THE LOG-IN, and no other app's: the next sign-in page takes the other up, not this one", async () => {
        noteLeft("chat");
        noteLeft("files");
        await loginFor("chat", SIGNED);
        expect({ plugins: pluginCalls, noted: takeLeft() }).toEqual({ plugins: [`loginFor chat ${SIGNED}`], noted: ["files"] });
    });

    it("A LOG-IN THAT WAS NOT MADE DROPS NOTHING: the app stays noted, and its session is still to be ended", async () => {
        noteLeft("chat");
        refused = { method: "loginFor", words: "the network refused" };
        const answer = await loginFor("chat", SIGNED).then(
            () => "made",
            (e: Error) => e.message,
        );
        expect({ answer, noted: takeLeft() }).toEqual({ answer: "the network refused", noted: ["chat"] });
    });
});

// THE WAY BACK IN (gofractally/psibase#3409). An account whose key was BROUGHT IN from a key file has no passkey and no
// secret key that makes its keys: its way back in is the key file, on the accounts' own form with its name filled in.
// The two log-ins that name no way of their own ask this (main.ts: "Log in" with the name typed, and every round that
// comes to the first screen for one account) and open that form in place of a visit to the vault's page.
describe("THE WAY BACK IN TO AN ACCOUNT, by this browser's record of it (`wayBackHere`, which is what `chooseWayFor` answers)", () => {
    beforeEach(() => keep([listed("kay", { credentialId: STAND_IN, byKey: true }), listed("pat", { credentialId: PASSKEY }), listed("kit", { source: "imported" }), listed("ned")]));
    const ways = (name: string) => [wayBackHere(name), chooseWayFor(name)];

    it("an account with a passkey this browser knows: the passkey", () => {
        expect(ways("pat")).toEqual(["passkey", "passkey"]);
    });
    it("an account opened here with its secret key typed: the key", () => {
        expect(ways("kay")).toEqual(["key", "key"]);
    });
    it("AN ACCOUNT WHOSE KEY WAS BROUGHT IN FROM A KEY FILE: the key file", () => {
        expect(ways("kit")).toEqual(["key-file", "key-file"]);
    });
    it("and the key file still where an id is noted beside the brought-in key, of either kind: the key this browser keeps for it is the one from the file", () => {
        keep([listed("kit", { source: "imported", credentialId: PASSKEY }), listed("kim", { source: "imported", credentialId: STAND_IN, byKey: true })]);
        expect([ways("kit"), ways("kim")]).toEqual([["key-file", "key-file"], ["key-file", "key-file"]]);
    });
    it("an account with nothing noted of what opened it, and a name that is not listed: unknown", () => {
        expect([ways("ned"), ways("nobody")]).toEqual([["unknown", "unknown"], ["unknown", "unknown"]]);
    });
    it("WHAT THE VAULT'S PAGE IS TOLD OF THE WAY IS AS IT WAS: for a key-file account nothing (an owner action and the page that shows a signing key still go there for it), also right after a key account's log-in", async () => {
        const first = await logIn("kit");
        await logIn("kay");
        const after = await logIn("kit");
        expect([first.get("do"), first.get("other"), after.get("other")]).toEqual(["get", null, null]);
    });
});

// THE STAND-IN ITSELF. The tests above are worth what the node's stand-in refuses: were any question answered at its
// door, a page that asked another question than the two it has would be answered too, and pass.
describe("the stand-in for the node, at its doors", () => {
    it("THE LIST'S DOOR IS THE ONE PLACE THE VAULT NAMES: any other place at that service is no door, and is noted as asked astray", async () => {
        const at = await fetch(`${LIST}/list/${LOCATOR}`);
        await expect(fetch(`${LIST}/list/0ther`)).rejects.toThrow(/no door/);
        expect([at.status, strays]).toEqual([200, [`${LIST}/list/0ther`]]);
        strays = [];
    });
    it("A QUESTION THAT IS NEITHER OF THE TWO FOR AN ACCOUNT OF THE FILE IS NOT ANSWERED: the record's and the requests' for an account the file does not have, and a question asked as text", async () => {
        const questions = [recordRequest("unlisted"), requestsRequest("unlisted"), "query { account }"];
        const answers = await Promise.all(questions.map((body) => fetch(`${AUTH}/pql`, { method: "POST", body: body as BodyInit })));
        expect(answers.map((answer) => `${answer.ok} ${answer.status}`)).toEqual(["false 404", "false 404", "false 404"]);
    });
});
