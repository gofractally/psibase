// The vault is asked to forget the key it keeps for an account that is signed out of this browser (sign-in/passkey.ts
// `forgetVaultKey`), AND THE PAGE HEARS WHERE IT DID NOT: the sign-out then says that the key is still here
// (remove-here.ts). Once a vault that refused, or gave no answer, was a warning to the console.
import { beforeEach, describe, expect, it, vi } from "vitest";

let answer: (request: Record<string, unknown>) => unknown;
const asked: { service: string; account: string; request: Record<string, unknown> }[] = [];
vi.mock("../vault-client", () => ({
    shareVaultFrame: () => undefined,
    warmVault: () => undefined,
    vaultRequest: async (service: string, account: string, request: Record<string, unknown>) => {
        asked.push({ service, account, request });
        return answer(request);
    },
}));

describe("the vault is asked to forget the key it keeps for an account", () => {
    beforeEach(() => {
        asked.length = 0;
    });

    it("IT FORGOT: asked as Supervisor's own page, for that account, and the page goes on", async () => {
        const { forgetVaultKey } = await import("./passkey");
        answer = () => ({ ok: true, value: {} });
        // FAULT: a vault that forgot is taken for one that did not.
        await expect(forgetVaultKey("alice")).resolves.toBeUndefined();
        // FAULT: another account is named to the vault, or another thing asked of it.
        expect(asked).toEqual([{ service: "supervisor", account: "supervisor", request: { op: "pk/forget-account", account: "alice" } }]);
    });

    it("IT REFUSED: the page hears it, in the vault's words", async () => {
        const { forgetVaultKey } = await import("./passkey");
        answer = () => ({ ok: false, code: "failed", message: "the key store could not be opened" });
        // FAULT: the refusal is swallowed, as it was (a warning to the console, and the sign-out went on).
        await expect(forgetVaultKey("alice")).rejects.toThrow("the key store could not be opened");
    });

    it("IT GAVE NO ANSWER WITHIN ITS BOUND (what the vault's client answers then, vault-client.ts): the page hears that too", async () => {
        const { forgetVaultKey } = await import("./passkey");
        answer = () => ({ ok: false, code: "unavailable", message: "the vault did not answer" });
        // FAULT: no answer is taken for "forgotten".
        await expect(forgetVaultKey("alice")).rejects.toThrow("the vault did not answer");
    });
});
