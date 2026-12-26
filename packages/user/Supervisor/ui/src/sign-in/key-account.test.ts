// AN ACCOUNT THAT SIGNS IN HERE WITH ITS SECRET KEY IS NEVER ASKED FOR A PASSKEY BY THE PAGES THEMSELVES
// (gofractally/psibase#3310): what this browser's record holds of it (device.ts), and what the vault's page is asked
// on each road that names no way of its own.
//
// Such an account was sent to the passkey question with the id that stands in for its key named as a passkey's; no
// device has a passkey of that id, and on an iPhone the system's own sheet then covered the way out.
//
// The vault's frame, the node and the plugins are stand-ins. A visit to the vault's page is seen as the address the
// page leaves for (`leave`): nothing is waited for by the clock.
import { beforeEach, describe, expect, it, vi } from "vitest";

/** The vault's frame: an account's keys under what was used are the keys the chain has; a visit to its page is begun. */
const KEYS = { owner: { key: "aa".repeat(40), seq: "0" }, active: { key: "bb".repeat(40), seq: "0" } };
vi.mock("../vault-client", () => ({
    shareVaultFrame: () => undefined,
    warmVault: () => undefined,
    vaultRequest: async (_service: string, _account: string, request: { op: string }) => {
        if (request.op === "pk/account-keys") return { ok: true, value: KEYS };
        if (request.op === "pk/open-vault") return { ok: true, value: { outcome: "unlocked" } };
        return { ok: true, value: {} };
    },
}));
/** The page leaves for the vault's page: the address it leaves for is handed to whoever waits for it. */
let gone: (href: string) => void = () => undefined;
vi.mock("./in-dock", () => ({
    leave: (href: string) => gone(href),
    topAddress: () => new URL("https://supervisor.net.test/sign-in.html?app=tokens"),
}));
/** The plugins take whatever they are told. */
vi.mock("@psibase/common-lib", async (original) => ({
    ...(await original<typeof import("@psibase/common-lib")>()),
    getSupervisor: () => ({ functionCall: async () => undefined }),
}));

import { chooserRow } from "./chooser-row";
import { type Network, chooseWayFor, claimByName, credentialFor, fetchRecord, keptKeyReplaced, loadDevice, openedHereBy, recheckDevice, rememberOnDevice, settleWayFor, signsInHere, withWayFor } from "./device";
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

beforeEach(() => {
    window.localStorage.clear();
    window.sessionStorage.clear();
    leaveWayToVault();
    // (The chain: the account's record holds the keys the vault's frame says, and the account is in use.)
    vi.stubGlobal("fetch", async () => ({
        ok: true,
        json: async () => ({ data: { account: { account: "kay", owner: KEYS.owner, active: KEYS.active, state: "NORMAL", pauseSeconds: 0, freezeSeconds: 0, recoveryRequests: [] } } }),
    }));
});

describe("the record of an account, by what opened it here (`claimByName`: a sign-in the chain bears out)", () => {
    it("SIGNED IN TO WITH ITS SECRET KEY: the account is marked as one that signs in here with its key", async () => {
        await claimByName(net, used(STAND_IN, true), "kay");
        expect(entryOf("kay")).toEqual(listed("kay", { credentialId: STAND_IN, byKey: true }));
    });
    it("SIGNED IN TO WITH A PASSKEY: its id, and no mark", async () => {
        await claimByName(net, used(PASSKEY, false), "kay");
        expect(entryOf("kay")).toEqual(listed("kay", { credentialId: PASSKEY }));
    });
    it("A PASSKEY THAT LATER OPENS THE SAME ACCOUNT HERE TAKES THE MARK AWAY", async () => {
        await claimByName(net, used(STAND_IN, true), "kay");
        await claimByName(net, used(PASSKEY, false), "kay");
        expect(signsInHere("kay")).toBe("passkey");
    });
    it("A RECORD FROM BEFORE THE KIND WAS TOLD (a stand-in id, no mark) is read as it stands, with no guess: a passkey's", () => {
        keep([listed("kay", { credentialId: STAND_IN })]);
        expect(signsInHere("kay")).toBe("passkey");
    });
    it("and is marked once the vault says the id is a key's: at the account's next sign-in with its key", async () => {
        keep([listed("kay", { credentialId: STAND_IN })]);
        await claimByName(net, used(STAND_IN, true), "kay");
        expect(signsInHere("kay")).toBe("key");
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
    // (This browser's record has the signing key's number 1; the chain's record names 0 and 0.)
    beforeEach(() => keep([listed("kay", { activeSeq: "1", credentialId: STAND_IN, byKey: true })]));
    it("THE ACCOUNTS' CHECK (`recheckDevice`) marks it as not held", async () => {
        await recheckDevice(net);
        expect(entryOf("kay")?.held).toBe(false);
    });
    it("THE PAGE AN APP SENT THE VISITOR BACK TO (`keptKeyReplaced`) says the same of it", async () => {
        expect(keptKeyReplaced(true, loadDevice().accounts, "kay", await fetchRecord(net.siblingOrigin("auth-sig"), "kay", net.token))).toBe(true);
    });
    it("AND THE SCREEN THAT SAYS SO NAMES ITS SECRET KEY: after the check it is still an account that signs in here with its key", async () => {
        await recheckDevice(net);
        expect(replacedWords("kay", signsInHere("kay"))).toBe("The keys of kay were replaced on another device, so this browser can no longer sign as kay. Log in with kay's secret key to use it here again.");
    });
});
