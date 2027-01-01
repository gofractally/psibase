// THE SIGN-IN PAGE HANDS A KEY THE PERSON BROUGHT AS A KEY FILE TO THE VAULT WITH THE NAME OF THE ACCOUNT IT IS FOR,
// BEFORE THE PLUGINS ARE TOLD OF IT (device.ts `adoptFor`; gofractally/psibase#3409).
//
// The plugins hand the vault the same key once they have checked the name and the key, and name nobody: a key that
// reached the vault by them alone was nobody's to it, no sign-out took it, and it signed the next login of the account
// that had just signed out. What the vault does with the name is held at the vault's own doors (Vault ui
// passkey/brought-key.test.ts); here it is what the page asks, of whom, and in which order.
//
// The vault's frame and the plugins are stand-ins that record what each was asked, in the order it was asked.
import { beforeEach, describe, expect, it, vi } from "vitest";

type VaultAnswer = { ok: boolean; value?: unknown; code?: string; message?: string };
/** What was asked, in order: of the vault's frame (the request, and who the page said is asking), and of the plugins (the call). */
let asked: unknown[] = [];
let vaultSays: (request: { op: string }) => VaultAnswer = () => ({ ok: true, value: {} });
let pluginsSay: () => unknown = () => undefined;
vi.mock("../vault-client", () => ({
    shareVaultFrame: () => undefined,
    warmVault: () => undefined,
    vaultRequest: async (service: string, account: string, request: { op: string }) => {
        asked.push({ vault: request, as: [service, account] });
        return vaultSays(request);
    },
}));
vi.mock("@psibase/common-lib", async (original) => ({
    ...(await original<typeof import("@psibase/common-lib")>()),
    getSupervisor: () => ({
        functionCall: async (call: unknown) => {
            asked.push({ plugins: call });
            const said = pluginsSay();
            if (said instanceof Error) throw said;
            return said;
        },
    }),
}));

import { adoptFor } from "./device";

/** The key as the page read it from what was pasted: handed on as it is, opened by neither stand-in. */
const KEY = "-----BEGIN PRIVATE KEY-----\n(the key's text)\n-----END PRIVATE KEY-----\n";
const AS_SUPERVISOR = ["supervisor", "supervisor"];
const kept = (publicKey: string) => (request: { op: string }) => (request.op === "pk/keep-brought" ? { ok: true, value: { publicKey } } : { ok: true, value: {} });
/** The failure `run` ends with, or undefined where it does not fail. */
const failureOf = (run: Promise<unknown>): Promise<unknown> =>
    run.then(
        () => undefined,
        (e) => e,
    );

beforeEach(() => {
    asked = [];
    vaultSays = kept("k1:02aa");
    pluginsSay = () => undefined;
});

describe("an account is signed in with a key the person brought as a key file (`adoptFor`)", () => {
    it("THE VAULT'S FRAME IS ASKED FIRST, in the supervisor's own name, to keep the key FOR THAT ACCOUNT; then the plugins are told the app, the account and the key, and nothing is taken off again", async () => {
        await adoptFor("tokens", "alice", KEY);
        expect(asked).toEqual([
            { vault: { op: "pk/keep-brought", account: "alice", privateKey: KEY }, as: AS_SUPERVISOR },
            { plugins: { service: "host", plugin: "login", intf: "admin", method: "adoptAccountFor", params: ["tokens", "alice", KEY] } },
        ]);
    });

    it("THE VAULT DID NOT KEEP THE KEY (this browser does not keep what it has to remember about the account): the page's failure is the vault's sentence, word for word, and the plugins were told nothing", async () => {
        // (As the vault says it where the account's epoch cannot be read back as the keep begins: Vault ui passkey/ops.ts `pk/keep-brought`.)
        const sentence = "This browser did not keep what the vault has to remember about alice, so the key was not kept here. It cannot be kept here until this browser does.";
        vaultSays = () => ({ ok: false, code: "failed", message: sentence });
        expect(await failureOf(adoptFor("tokens", "alice", KEY))).toMatchObject({ message: sentence });
        expect(asked).toEqual([{ vault: { op: "pk/keep-brought", account: "alice", privateKey: KEY }, as: AS_SUPERVISOR }]);
    });

    it("AN ANSWER OF THE VAULT'S THAT NAMES NO KEY is not taken for a key that was kept: the plugins are told nothing", async () => {
        vaultSays = () => ({ ok: true, value: {} });
        expect(await failureOf(adoptFor("tokens", "alice", KEY))).toMatchObject({ message: "The vault did not say which key it kept." });
        expect(asked.length).toBe(1);
    });

    it("THE PLUGINS REFUSE THE ACCOUNT: the vault's frame is asked to take THAT ACCOUNT'S name off the key BY THE NAME IT GAVE IT, and the failure that is said is the plugins'", async () => {
        vaultSays = kept("r1:03bb");
        const refusal = new Error("Key cannot authorize account: alice");
        pluginsSay = () => refusal;
        expect(await failureOf(adoptFor("tokens", "alice", KEY))).toBe(refusal);
        expect(asked).toEqual([
            { vault: { op: "pk/keep-brought", account: "alice", privateKey: KEY }, as: AS_SUPERVISOR },
            { plugins: { service: "host", plugin: "login", intf: "admin", method: "adoptAccountFor", params: ["tokens", "alice", KEY] } },
            { vault: { op: "pk/drop-brought", account: "alice", publicKey: "r1:03bb" }, as: AS_SUPERVISOR },
        ]);
    });
});
