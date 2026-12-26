// A SIGN-UP WITH A SECRET KEY IS RECORDED AS ONE (arrive.ts; gofractally/psibase#3310): the vault's frame says, with
// the id of what opened the new account, WHICH KIND OF ID IT IS, and the arriving frame writes the account's record
// with the kind. Asked through the frame's one door, the `arrive/finish` message of the app's page that holds it.
//
// THE TEXT IS THE VAULT'S OWN: written by the function its page writes it with and read by the function its frame
// reads it with (Vault passkey/own-login.ts), so the two sides are held to one shape here. The node and the legacy
// supervisor are stand-ins; the clock is set, never waited for.
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { type OpenedBy, ownLoginText, readOwnLogin } from "../../../Vault/ui/src/passkey/own-login";

const NETWORK = "net.example:8443";
const APP_ORIGIN = `https://shop.${NETWORK}`;
const NOW = Date.parse("2026-12-02T12:00:00Z");
const SECONDS = NOW / 1000;
const part = (text: string) => Buffer.from(text).toString("base64url");
const jwt = (claims: unknown) => `${part('{"typ":"JWT"}')}.${part(JSON.stringify(claims))}.c2ln`;
const ID = "aWQtb2Ytd2hhdC1vcGVuZWQtaXQ";
const LOGIN = part("the sign-in the vault's page signed");

/** The vault's frame under this one: what it answers `ks/arrived` (keystore.ts), from the text its page left. */
const vault = vi.hoisted(() => ({ arrived: {} as unknown }));
vi.mock("./vault-client", () => ({
    vaultRequest: async (_service: string, _account: string, request: { op: string }) => {
        if (request.op === "ks/arrived") return { ok: true, value: vault.arrived };
        if (request.op === "ks/held") return { ok: true, value: { partition: false, accounts: ["alice"], at: 1 } };
        return { ok: false, code: "unavailable" };
    },
}));
vi.mock("./legacy-start", () => ({ startLegacySupervisor: async () => ({ arrivedAs: async () => undefined }) }));

/** The vault's page made `alice` with `by`, and left its text; the frame read it. */
const made = (by: OpenedBy) => {
    const text = ownLoginText({ account: "alice", key: "30".repeat(88), exp: SECONDS + 100, sig: "ab".repeat(64), credentialId: ID }, by);
    vault.arrived = { account: "alice", login: LOGIN, ...readOwnLogin(text, "alice") };
};

const heard = new Map<string, (message: { type: string }) => void>();
const page = {
    postMessage: (message: { id: string; type: string }) => heard.get(message.id)?.(message),
} as unknown as Window;
const finish = (id: string) =>
    new Promise<{ type: string }>((resolve) => {
        heard.set(id, resolve);
        window.dispatchEvent(new MessageEvent("message", { data: { v: 1, id, type: "arrive/finish" }, origin: APP_ORIGIN, source: page }));
    });
const accounts = () => (JSON.parse(window.localStorage.getItem("psibase.accounts.v1") ?? "{}") as { accounts?: unknown[] }).accounts;
const ENTRY = { name: "alice", ownerSeq: "0", activeSeq: "0", held: true, credentialId: ID };

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/arrive.html`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    Object.defineProperty(window, "parent", { configurable: true, value: page });
    Object.defineProperty(window, "top", { configurable: true, value: page });
    vi.stubGlobal("fetch", async (url: string) => {
        if (url === `https://transact.${NETWORK}/login`) return { ok: true, json: async () => ({ access_token: jwt({ sub: "alice", exp: SECONDS + 3600 }) }) };
        // (The guest login is not exchanged here: the record of the account does not wait for it.)
        return { ok: url === `${APP_ORIGIN}/common/set-host-cookie` };
    });
    await import("./arrive");
});
afterAll(() => vi.unstubAllGlobals());
beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(NOW);
    window.localStorage.clear();
});
afterEach(() => vi.useRealTimers());

describe("the record of an account that has just been made, by what it was made with", () => {
    it("ITS SECRET KEY, typed on the vault's page: recorded WITH the mark that it signs in here with its key", async () => {
        made("key");
        await finish("by-key");
        expect(accounts()).toEqual([{ ...ENTRY, byKey: true }]);
    });
    it("and the key's stand-in id is not noted as the passkey this browser uses", async () => {
        made("key");
        await finish("by-key, hint");
        expect(window.localStorage.getItem("psibase.has-passkey.v1")).toBeNull();
    });
    it("A PASSKEY: recorded with its id and NO mark, and noted as the passkey this browser uses, as before", async () => {
        made("passkey");
        await finish("by-passkey");
        expect(accounts()).toEqual([ENTRY]);
    });
    it("and the passkey's id is noted as the passkey this browser uses, as before", async () => {
        made("passkey");
        await finish("by-passkey, hint");
        expect(window.localStorage.getItem("psibase.has-passkey.v1")).toBe(ID);
    });
    it("A TEXT OF ANOTHER SHAPE (five words, as before the kind was told): the app is entered, and the account is listed with NO id and no mark", async () => {
        const five = ["alice", "30".repeat(88), SECONDS + 100, "ab".repeat(64), ID].join(".");
        vault.arrived = { account: "alice", login: LOGIN, ...readOwnLogin(five, "alice") };
        expect((await finish("five-words")).type).toBe("arrive/done");
        expect(accounts()).toEqual([{ name: "alice", ownerSeq: "0", activeSeq: "0", held: true }]);
    });
});
