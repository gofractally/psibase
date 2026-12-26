// Coming back from the vault's passkey page (sign-in/passkey.ts `takeReturn`;
// gofractally/psibase#2390): a handle in the address that this tab did not
// ask for is taken out of the address and what it names is released at
// once, whether or not the address also carries a `pk_state`.
import { beforeEach, describe, expect, it, vi } from "vitest";

const asked: { op: string; handle?: string }[] = [];
vi.mock("../vault-client", () => ({
    shareVaultFrame: () => undefined,
    warmVault: () => undefined,
    vaultRequest: async (_service: string, _account: string, request: { op: string; handle?: string }) => {
        asked.push(request);
        return { ok: true, value: {} };
    },
}));

const HOP_KEY = "psibase.sign-in.passkey-hop.v1";
const at = (address: string) => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(address);
const PAGE = "https://supervisor.net.test/sign-in.html";

describe("a handle in the sign-in page's address", () => {
    beforeEach(() => {
        asked.length = 0;
        window.sessionStorage.clear();
    });

    it("with no pk_state (the vault's page was reached by an address this tab did not write): stripped, and released", async () => {
        const { takeReturn } = await import("./passkey");
        at(`${PAGE}?app=tokens&path=%2F&pk=HANDLE-1#pkg=SEALED`);
        expect(await takeReturn()).toBeUndefined();
        const now = new URL(window.location.href);
        expect(now.searchParams.get("pk")).toBeNull();
        expect(now.hash).toBe("");
        expect(now.searchParams.get("app")).toBe("tokens");
        await Promise.resolve();
        expect(asked).toEqual([{ op: "pk/release", handle: "HANDLE-1" }]);
    });

    it("with a pk_state this tab did not leave: stripped, and released", async () => {
        const { takeReturn } = await import("./passkey");
        at(`${PAGE}?app=tokens&pk=HANDLE-2&pk_state=abcd`);
        expect(await takeReturn()).toBeUndefined();
        expect(new URL(window.location.href).search).toBe("?app=tokens");
        await Promise.resolve();
        expect(asked).toEqual([{ op: "pk/release", handle: "HANDLE-2" }]);
    });

    it("a failure with no pk_state is taken out of the address too, and nothing is asked of the vault", async () => {
        const { takeReturn } = await import("./passkey");
        at(`${PAGE}?app=tokens&pk_error=failed&pk_message=anything`);
        expect(await takeReturn()).toBeUndefined();
        expect(new URL(window.location.href).search).toBe("?app=tokens");
        expect(asked).toEqual([]);
    });

    it("with the pk_state this tab left: what was begun carries on, and nothing is released", async () => {
        const { takeReturn } = await import("./passkey");
        window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s1", resume: { kind: "signin", name: "alice" } }));
        at(`${PAGE}?app=tokens&pk_error=cancelled&pk_state=s1`);
        const back = await takeReturn();
        expect(back?.resume).toEqual({ kind: "signin", name: "alice" });
        expect(back?.error?.constructor.name).toBe("Cancelled");
        expect(asked).toEqual([]);
        expect(window.sessionStorage.getItem(HOP_KEY)).toBeNull();
    });

    // THE VAULT'S PAGE MADE NO PASSKEY because this network cannot check a new account's key (Vault ui passkey/signing.ts
    // `noNewPasskey`): it comes back with the code alone, and the sentence is this page's own, by the code.
    for (const [code, sentence] of [
        ["network-cannot", "This network cannot create accounts yet. No passkey was made."],
        ["no-answer", "The network did not answer. No passkey was made: try again."],
    ])
        it(`back with pk_error=${code}: what was begun carries on with that code's own sentence, whatever message the address carries beside it`, async () => {
            const { takeReturn } = await import("./passkey");
            const said: (string | undefined)[] = [];
            for (const beside of ["", "&pk_message=anything+else"]) {
                window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s1", resume: { kind: "signin", name: "alice" } }));
                at(`${PAGE}?app=tokens&pk_error=${code}${beside}&pk_state=s1`);
                said.push((await takeReturn())?.error?.message);
            }
            expect(said).toEqual([sentence, sentence]);
        });

    it("a code this page has no sentence for is said in the vault's page's words, or in the general ones; a member every object has is no code", async () => {
        const { takeReturn } = await import("./passkey");
        const said: (string | undefined)[] = [];
        for (const marks of ["pk_error=failed&pk_message=The+passkey+was+not+made.", "pk_error=failed", "pk_error=constructor"]) {
            window.sessionStorage.setItem(HOP_KEY, JSON.stringify({ state: "s1", resume: { kind: "signin", name: "alice" } }));
            at(`${PAGE}?app=tokens&${marks}&pk_state=s1`);
            said.push((await takeReturn())?.error?.message);
        }
        expect(said).toEqual(["The passkey was not made.", "Something went wrong. Try again.", "Something went wrong. Try again."]);
    });

    it("an address with none of it is left as it is", async () => {
        const { takeReturn } = await import("./passkey");
        at(`${PAGE}?app=tokens&path=%2F`);
        expect(await takeReturn()).toBeUndefined();
        expect(window.location.href).toBe(`${PAGE}?app=tokens&path=%2F`);
        expect(asked).toEqual([]);
    });
});
