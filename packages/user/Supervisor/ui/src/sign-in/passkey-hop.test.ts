// Being sent to the vault's passkey page (sign-in/passkey.ts `toVaultPage`): the vault's page does nothing for a
// visitor its frame left no word for, so the visitor is sent only when the frame said it began the visit.
import { beforeEach, describe, expect, it, vi } from "vitest";

let answer: (request: { op: string }) => unknown;
const waits: (number | undefined)[] = [];
vi.mock("../vault-client", () => ({
    shareVaultFrame: () => undefined,
    warmVault: () => undefined,
    vaultRequest: async (_service: string, _account: string, request: { op: string }, waitMs?: number) => {
        waits.push(waitMs);
        return answer(request);
    },
}));
const left: string[] = [];
vi.mock("./in-dock", () => ({
    leave: (href: string) => void left.push(href),
    topAddress: () => new URL("https://supervisor.net.test/sign-in.html?app=tokens"),
}));

const HOP_KEY = "psibase.sign-in.passkey-hop.v1";
const resume = { kind: "signin", name: "alice" } as never;
/** The call never returns when the visitor is sent; a little later, what happened is looked at. */
const sent = async (run: Promise<unknown>) => {
    const outcome = await Promise.race([run.then(() => "returned", (e: Error) => e), new Promise((r) => setTimeout(() => r("sent"), 30))]);
    return outcome;
};

describe("the visit to the vault's passkey page", () => {
    beforeEach(() => {
        left.length = 0;
        waits.length = 0;
        window.sessionStorage.clear();
    });
    it("the frame began it: the visitor is sent, with what the frame gave to pass on", async () => {
        const { readPasskey } = await import("./passkey");
        answer = () => ({ ok: true, value: { request: "SEALED" } });
        expect(await sent(readPasskey(undefined, resume, false, "alice"))).toBe("sent");
        expect(left.length).toBe(1);
        const to = new URL(left[0]);
        expect(to.pathname).toBe("/passkey.html");
        expect(to.searchParams.get("do")).toBe("get");
        expect(to.searchParams.get("to")).toBe("SEALED");
        expect(window.sessionStorage.getItem(HOP_KEY)).not.toBeNull();
    });
    it("says nothing of another way unless the visitor chose it; then the address says it, and it is the address the vault's page was told", async () => {
        const { readPasskey, chooseOtherWay } = await import("./passkey");
        const told: Record<string, string>[] = [];
        answer = (request) => {
            told.push((request as unknown as { intent: { params: Record<string, string> } }).intent.params);
            return { ok: true, value: {} };
        };
        expect(await sent(readPasskey(undefined, resume, false, "alice"))).toBe("sent");
        expect(new URL(left[0]).searchParams.has("other")).toBe(false);
        expect("other" in told[0]).toBe(false);
        chooseOtherWay();
        try {
            expect(await sent(readPasskey(undefined, resume, false, "alice"))).toBe("sent");
        } finally {
            chooseOtherWay(false);
        }
        const to = new URL(left[1]);
        expect(to.searchParams.get("other")).toBe("1");
        expect(to.searchParams.get("do")).toBe("get");
        // (The vault's page goes on only for the very address its frame was told: every parameter of it.)
        expect(told[1]).toEqual(Object.fromEntries(to.searchParams));
    });
    it("the frame did not answer (it could not be loaded, or the wait ran out): NOT sent, and the page says the vault did not answer", async () => {
        const { readPasskey, VaultSilent, VAULT_SILENT_WORDS, HOP_BEGIN_MS } = await import("./passkey");
        answer = () => ({ ok: false, code: "unavailable", message: "the vault did not answer" });
        const outcome = await sent(readPasskey(undefined, resume, false, "alice"));
        expect(outcome).toBeInstanceOf(VaultSilent);
        expect((outcome as Error).message).toBe(VAULT_SILENT_WORDS);
        expect(left).toEqual([]);
        expect(window.sessionStorage.getItem(HOP_KEY)).toBeNull();
        // And it is not waited for as long as a person's answer is.
        expect(waits).toEqual([HOP_BEGIN_MS]);
        expect(HOP_BEGIN_MS).toBeLessThanOrEqual(10_000);
    });
    it("the frame says the browser did not keep its word: NOT sent, with those words", async () => {
        const { readPasskey, NotKept } = await import("./passkey");
        answer = () => ({ ok: false, code: "not-kept", message: "x" });
        expect(await sent(readPasskey(undefined, resume, false, "alice"))).toBeInstanceOf(NotKept);
        expect(left).toEqual([]);
    });
});
