// What the sign-in page asks of the vault's frame in it where that frame has no key of an account's
// (sign-in/passkey.ts `vaultKeyRequest`, `vaultKeyFinish`; gofractally/psibase#3252): a request to carry to the
// vault's own page, and, back from there, that the frame take what the page sealed for it.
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

const REQUEST = "AQAE" + "aZ09_-".repeat(17) + "aZ09_";

describe("the sign-in page and its vault frame, where the frame has no key of the account's", () => {
    beforeEach(() => {
        asked.length = 0;
    });

    it("THE REQUEST: asked of the frame as Supervisor's own page, for that account, and handed on as the frame gave it", async () => {
        const { vaultKeyRequest } = await import("./passkey");
        answer = () => ({ ok: true, value: { request: REQUEST } });
        expect(await vaultKeyRequest("4you")).toBe(REQUEST);
        expect(asked).toEqual([{ service: "supervisor", account: "supervisor", request: { op: "pk/key-begin", account: "4you" } }]);
    });

    it("TOLD THAT THE ACCOUNT'S LOGIN WAS JUST REFUSED FOR WANT OF THE KEY, the page says so to the frame WITH the request, as `refused: true` and in no other form; where it is not told so (the hand-over on the way to the vault's own page), the request says nothing of it", async () => {
        const { vaultKeyRequest } = await import("./passkey");
        answer = () => ({ ok: true, value: { request: REQUEST } });
        expect(await vaultKeyRequest("alice", true)).toBe(REQUEST);
        expect(await vaultKeyRequest("alice")).toBe(REQUEST);
        expect(await vaultKeyRequest("alice", false)).toBe(REQUEST);
        expect(asked.map((a) => a.request)).toStrictEqual([{ op: "pk/key-begin", account: "alice", refused: true }, { op: "pk/key-begin", account: "alice" }, { op: "pk/key-begin", account: "alice" }]);
    });

    it("NO REQUEST where the frame gives none (it keeps a key, or shares the vault's storage), gives something that is no text, or could not be asked: the visit is then as it always was", async () => {
        const { vaultKeyRequest } = await import("./passkey");
        for (const said of [{ ok: true, value: {} }, { ok: true, value: { request: 7 } }, { ok: false, code: "failed", message: "the vault did not answer" }]) {
            answer = () => said;
            expect(await vaultKeyRequest("alice"), JSON.stringify(said)).toBeUndefined();
        }
    });

    it("WHAT CAME BACK is handed to the frame with the account's name, and to nothing else; the page is told the key is there only where the frame says it kept it", async () => {
        const { vaultKeyFinish } = await import("./passkey");
        answer = () => ({ ok: true, value: { kept: true } });
        expect(await vaultKeyFinish("4you", "SEALED-text_1")).toBe(true);
        expect(asked).toEqual([{ service: "supervisor", account: "supervisor", request: { op: "pk/key-finish", account: "4you", sealed: "SEALED-text_1" } }]);
        for (const said of [{ ok: true, value: { kept: false } }, { ok: true, value: {} }, { ok: true, value: { kept: "yes" } }, { ok: false, code: "gone", message: "The passkey has to be used again." }, { ok: false, code: "failed" }]) {
            answer = () => said;
            expect(await vaultKeyFinish("alice", "SEALED"), JSON.stringify(said)).toBe(false);
        }
    });

    it("NOTHING CAME BACK FOR THE FRAME: it is told to drop the request it keeps waiting, as Supervisor's own page, naming no account; and the page goes on whatever the frame says, or if it cannot be asked", async () => {
        const { vaultKeyDrop } = await import("./passkey");
        answer = () => ({ ok: true, value: {} });
        expect(await vaultKeyDrop()).toBeUndefined();
        expect(asked).toEqual([{ service: "supervisor", account: "supervisor", request: { op: "pk/key-drop" } }]);
        for (const said of [{ ok: false, code: "failed", message: "the vault did not answer" }, { ok: true, value: { kept: true } }]) {
            answer = () => said;
            expect(await vaultKeyDrop(), JSON.stringify(said)).toBeUndefined();
        }
        answer = () => {
            throw new Error("no frame");
        };
        expect(await vaultKeyDrop()).toBeUndefined();
    });
});
