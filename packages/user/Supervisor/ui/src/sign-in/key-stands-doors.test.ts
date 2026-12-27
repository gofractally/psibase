// gofractally/psibase#3400: THE TWO DOORS BY WHICH THE SIGN-IN PAGES STORE AN ACCOUNT'S KEY (device.ts `adoptFromVault`:
// a log-in with the passkey, a recovery, a new account, a signing key replaced; `adoptFor`: a key file) AND A FORGET
// OF THAT ACCOUNT THE PAGE HAS ASKED OF THE VAULT (`keyForgets`: the start's own retry for an account whose key the
// vault did not say it forgot when it signed out of the dock; key-stands.ts).
//
// The vault's forget deletes every key of the account and cannot tell one kept before a sign-out from one kept after
// it. So a key is handed to the vault only once no forget of the account asked on this page is on its way; and once it
// is stored, the account is no longer named as one whose key stands, in the record's list and in this host's note.
//
// The vault's frame and the plugins are stand-ins. A forget answers when the test lets it: nothing is waited for by
// the clock.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** What the vault's frame was asked, in order, each as `<op> <account>`; and how it answers an op a test plays (any other: done). */
let vaultOps: string[] = [];
let answers: Record<string, (request: { account?: string }) => unknown> = {};
vi.mock("../vault-client", () => ({
    shareVaultFrame: () => undefined,
    warmVault: () => undefined,
    vaultRequest: async (_service: string, _account: string, request: { op: string; account?: string }) => {
        vaultOps.push(`${request.op} ${request.account ?? ""}`.trim());
        const played = answers[request.op];
        if (played) return played(request);
        if (request.op === "pk/keep-brought") return { ok: true, value: { publicKey: "the-brought-key" } };
        return { ok: true, value: {} };
    },
}));
/** What the plugins were told, each as `<method> <app> <account>`; they take it, but for the one method a test has them refuse. */
let pluginCalls: string[] = [];
let refused: { method: string; words: string } | undefined;
vi.mock("@psibase/common-lib", async (original) => ({
    ...(await original<typeof import("@psibase/common-lib")>()),
    getSupervisor: () => ({
        functionCall: async (call: { method: string; params: unknown[] }) => {
            pluginCalls.push([call.method, ...call.params.slice(0, 2)].join(" "));
            if (call.method === refused?.method) throw new Error(refused.words);
        },
    }),
}));

import { noteKeyStands, takeKeyStands } from "../left-list";
import { adoptFor, adoptFromVault, keyForgets, keyStandsAccounts, markKeyStands } from "./device";
import { type Unlocked } from "./passkey";

const used = (): Unlocked => ({ handle: "h", chainId: new Uint8Array(32), guest: { publicKey: "g", sign: async () => "" }, credentialId: "cred", byKey: false, wipe: () => undefined });
const KEYS = { owner: { key: "00", seq: "0" }, active: { key: "00", seq: "0" } };
const NO_ANSWER = { ok: false, code: "unavailable", message: "the vault did not answer" };

/** Everything that was begun has run as far as it can without the vault's answer. */
const settled = async () => {
    for (let turn = 0; turn < 50; ++turn) await Promise.resolve();
};
/** The vault's forget of any account answers when `release` is called, with what it is given. (One a test did not release is released after it: the page's forgets are one for the module, and the next test starts with none on its way.) */
const held: ((answer: unknown) => void)[] = [];
const heldForget = () => {
    let release!: (answer: unknown) => void;
    const answer = new Promise((resolve) => (release = resolve));
    answers["pk/forget-account"] = () => answer;
    held.push(release);
    return release;
};
/** `account` is named as one whose key stands, as a page that took the note up names it; and (a second sign-out of the dock since) noted again. */
const named = (account: string) => {
    markKeyStands(account, true);
    noteKeyStands(account);
};

let warn: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
    window.localStorage.clear();
    takeKeyStands();
    vaultOps = [];
    pluginCalls = [];
    answers = {};
    refused = undefined;
    warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
});
afterEach(async () => {
    for (const release of held.splice(0)) release(NO_ANSWER);
    await settled();
    vi.restoreAllMocks();
});

describe("A FORGET OF THE ACCOUNT IS ON ITS WAY (the start's retry), AND A KEY OF IT IS STORED", () => {
    it("A LOG-IN WITH THE PASSKEY (`adoptFromVault`): the vault is handed the key only once the forget was answered; then the plugins are told, and the account is named no longer", async () => {
        named("alice");
        const release = heldForget();
        void keyForgets.askAll(keyStandsAccounts());
        await settled();
        const adopted = adoptFromVault("supervisor", used(), "alice", KEYS);
        await settled();
        // FAULT: the key is handed to the vault while the forget is on its way: the forget arrives after it and deletes the key the log-in has just put there.
        expect(vaultOps).toEqual(["pk/forget-account alice"]);
        release(NO_ANSWER);
        await adopted;
        expect(vaultOps).toEqual(["pk/forget-account alice", "pk/adopt alice"]);
        expect(pluginCalls).toEqual(["adoptVaultAccountFor supervisor alice"]);
        // FAULT: the account stays named: the next sign-in page to start has the vault forget the key that is there now.
        expect(keyStandsAccounts()).toEqual([]);
        expect(takeKeyStands()).toEqual([]);
    });

    it("A KEY FILE (`adoptFor`): the same", async () => {
        named("alice");
        const release = heldForget();
        void keyForgets.askAll(keyStandsAccounts());
        await settled();
        const adopted = adoptFor("tokens", "alice", "the key file's key");
        await settled();
        // FAULT: the key file's key is handed to the vault while the forget is on its way.
        expect(vaultOps).toEqual(["pk/forget-account alice"]);
        release(NO_ANSWER);
        await adopted;
        expect(vaultOps).toEqual(["pk/forget-account alice", "pk/keep-brought alice"]);
        expect(pluginCalls).toEqual(["adoptAccountFor tokens alice"]);
        // FAULT: the account stays named after its key file was brought in.
        expect(keyStandsAccounts()).toEqual([]);
        expect(takeKeyStands()).toEqual([]);
    });

    it("ANOTHER ACCOUNT'S FORGET ON ITS WAY is not waited for", async () => {
        named("bob");
        const release = heldForget();
        void keyForgets.askAll(keyStandsAccounts());
        await settled();
        const adopted = adoptFromVault("supervisor", used(), "alice", KEYS);
        await settled();
        // FAULT: every log-in on the page waits for every forget on it (and for ever where the vault never answers).
        expect(vaultOps).toEqual(["pk/forget-account bob", "pk/adopt alice"]);
        release(NO_ANSWER);
        await adopted;
        // FAULT: the log-in of one account names another no longer, whose key the vault did not say it forgot.
        expect(keyStandsAccounts()).toEqual(["bob"]);
    });
});

describe("NO FORGET ON ITS WAY (the account was named by an earlier load, whose retry the vault did not answer)", () => {
    it("STORED by either door: the account is named no longer, in the record's list and in this host's note; another account stays named", async () => {
        named("alice");
        named("bob");
        named("carol");
        await adoptFromVault("supervisor", used(), "alice", KEYS);
        // FAULT: the door stores the key and leaves the name.
        expect(keyStandsAccounts()).toEqual(["bob", "carol"]);
        await adoptFor("tokens", "carol", "the key file's key");
        expect(keyStandsAccounts()).toEqual(["bob"]);
        // FAULT: the record's list is mended and the note is left: the next page takes it up and asks the vault to forget the new key.
        expect(takeKeyStands()).toEqual(["bob"]);
    });

    it("THE VAULT DID NOT KEEP THE KEY (`adoptFromVault`): the failure is the vault's own words, the plugins are not told, and THE NAME STAYS", async () => {
        named("alice");
        answers["pk/adopt"] = () => ({ ok: false, code: "failed", message: "the vault kept nothing" });
        await expect(adoptFromVault("supervisor", used(), "alice", KEYS)).rejects.toThrow("the vault kept nothing");
        expect(pluginCalls).toEqual([]);
        // FAULT: the account is named no longer although no key of it was stored: the key that stood stands on, and no page asks again.
        expect(keyStandsAccounts()).toEqual(["alice"]);
        expect(takeKeyStands()).toEqual(["alice"]);
    });

    it("THE PLUGINS REFUSED THE ACCOUNT, by either door: the failure is theirs, and THE NAME STAYS", async () => {
        named("alice");
        refused = { method: "adoptVaultAccountFor", words: "the plugins refuse this account" };
        await expect(adoptFromVault("supervisor", used(), "alice", KEYS)).rejects.toThrow("the plugins refuse this account");
        // FAULT: a log-in that failed drops the name: the retry no longer forgets the key that door has just handed the vault.
        expect(keyStandsAccounts()).toEqual(["alice"]);
        refused = { method: "adoptAccountFor", words: "the plugins refuse this key" };
        await expect(adoptFor("tokens", "alice", "the key file's key")).rejects.toThrow("the plugins refuse this key");
        expect(keyStandsAccounts()).toEqual(["alice"]);
    });
});

describe("THE PAGE'S ONE PLACE FOR A FORGET (`keyForgets`), at the record and the vault", () => {
    it("THE RETRY: each named account asked of the vault; the one it said it forgot is named no longer, in the record and the note; the one it did not stays, and the console is told", async () => {
        named("alice");
        named("bob");
        answers["pk/forget-account"] = (request) => (request.account === "bob" ? NO_ANSWER : { ok: true, value: {} });
        // FAULT: the vault's answer is not heard: nobody, or everybody, is left.
        expect(await keyForgets.askAll(keyStandsAccounts())).toEqual(["bob"]);
        expect(vaultOps).toEqual(["pk/forget-account alice", "pk/forget-account bob"]);
        // FAULT: the account the vault forgot stays named (asked again at every start), or the one it did not is named no longer.
        expect(keyStandsAccounts()).toEqual(["bob"]);
        expect(takeKeyStands()).toEqual(["bob"]);
        // FAULT: what the vault said is dropped.
        expect(warn.mock.calls.map((said) => String(said[0]))).toEqual(["Error: the vault did not answer"]);
    });
});
