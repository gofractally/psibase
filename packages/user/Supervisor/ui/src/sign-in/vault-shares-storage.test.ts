// Whether the vault's frame in the sign-in page sees the vault's own storage (sign-in/passkey.ts `vaultSharesStorage`):
// THE KEPT-APART ROAD IS TAKEN ONLY ON THE FRAME'S OWN WORD. A frame that answers "not shared", or answers and does not
// say, is kept apart. A frame that cannot be asked (no answer within its bound, or a refusal) is taken for shared: the
// ordinary road. Each caller leans on that (main.ts `submitSession`, `enterApp`, the key round's `apart`, the notice
// of key-again.ts `refreshed`; switch.ts `proceed`), and each test of theirs plays this answer; this file holds the
// answer itself.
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

describe("whether the vault's frame in this page sees the vault's own storage (`vaultSharesStorage`)", () => {
    beforeEach(() => {
        asked.length = 0;
    });

    it("THE FRAME SAYS IT DOES: shared; asked as Supervisor's own page, and of nothing but its place", async () => {
        const { vaultSharesStorage } = await import("./passkey");
        answer = () => ({ ok: true, value: { shared: true } });
        // FAULT: a frame that sees the vault's own storage is taken for one kept apart (a detour by the vault's own page that gives nothing).
        expect(await vaultSharesStorage()).toBe(true);
        // FAULT: another thing is asked of the vault, or it is asked as an app.
        expect(asked).toEqual([{ service: "supervisor", account: "supervisor", request: { op: "pk/place" } }]);
    });

    it("THE FRAME SAYS IT DOES NOT: kept apart", async () => {
        const { vaultSharesStorage } = await import("./passkey");
        answer = () => ({ ok: true, value: { shared: false } });
        // FAULT: the frame's own "not shared" is not heard: the app's pages are never given their keys.
        expect(await vaultSharesStorage()).toBe(false);
    });

    it("THE FRAME ANSWERS AND DOES NOT SAY: kept apart (only its own `true` is shared)", async () => {
        const { vaultSharesStorage } = await import("./passkey");
        answer = () => ({ ok: true, value: {} });
        // FAULT: an answer that names no place is taken for "shared".
        expect(await vaultSharesStorage()).toBe(false);
    });

    it("THE FRAME GAVE NO ANSWER WITHIN ITS BOUND (what the vault's client answers then, vault-client.ts): taken for shared, the ordinary road", async () => {
        const { vaultSharesStorage } = await import("./passkey");
        answer = () => ({ ok: false, code: "unavailable", message: "the vault did not answer" });
        // FAULT: a frame that was only slow is taken for one kept apart (the notice "this browser keeps apps from seeing it", said where it does not).
        expect(await vaultSharesStorage()).toBe(true);
    });

    it("THE FRAME REFUSED (the sign-in page is itself in a frame: Vault ui frame.ts answers no `pk/` request there): taken for shared", async () => {
        const { vaultSharesStorage } = await import("./passkey");
        answer = () => ({ ok: false, code: "invalid-input", message: "not a request an app can make" });
        // FAULT: a refusal is taken for "kept apart": the framed page's key round leaves for an entering page that has nothing to do.
        expect(await vaultSharesStorage()).toBe(true);
    });
});
