import { beforeEach, describe, expect, it, vi } from "vitest";
import { authorized, inviteRelay, resume, round, suspend, type Pending } from "./invite-round";

const storage = new Map<string, string>();
const slots = new Map<string, string>();
vi.mock("../transit", () => ({
    putFor: async (kind: string, app: string, body: string) => {
        slots.set(kind + app, body);
        return true;
    },
    takeFor: async (kind: string, app: string) => {
        const body = slots.get(kind + app);
        slots.delete(kind + app);
        return body;
    },
}));

const address = "https://vault.test.example/passkey.html?do=invite&app=home&account=blueberry&return=https%3A%2F%2Finvite.test.example%2Fi%2F24#join=i12345678901234567890.a234567890123456789012";
const begin = async () => ({ type: "enter/begun" });
const keys = { owner: { key: "aa", seq: "0" }, active: { key: "bb", seq: "0" } };
const pending = (): Pending => ({ signedAt: Date.now(), manual: false, credentialId: "test-id", madeAt: 0, login: "account-proof", guest: "guest-proof", sealed: { message: "message", key: "envelope" } });

beforeEach(() => {
    slots.clear();
    storage.clear();
    vi.stubGlobal("location", new URL("https://vault.test.example/enter.html"));
    vi.stubGlobal("sessionStorage", {
        setItem: (k: string, v: string) => storage.set(k, v),
        getItem: (k: string) => storage.get(k),
        removeItem: (k: string) => storage.delete(k),
    });
});

describe("one tab and a Home relay", () => {
    it("requires the precise prepared destination once", async () => {
        const relay = inviteRelay();
        const r = await round(address);
        expect(await authorized(r)).toBe(false);
        await relay({ stage: "begin", address }, begin);
        expect(await authorized(await round(address.replace("blueberry", "anothername")))).toBe(false);
        expect(await authorized(r)).toBe(false);
        await relay({ stage: "begin", address }, begin);
        expect(await authorized(r)).toBe(true);
        expect(await authorized(r)).toBe(false);
    });
    it("rejects the wrong app, network, invitation origin or a missing round before preparing", async () => {
        const relay = inviteRelay();
        for (const bad of [address.replace("home", "other"), address.replace("vault.", "bad."), address.replace("invite.", "other."), address.split("#")[0]])
            await expect(relay({ stage: "begin", address: bad }, begin)).rejects.toThrow();
        expect(slots.size).toBe(0);
    });
    it.each([true, false])("returns only the public pair and binds the outcome (%s) to that frame and request", async (created) => {
        const relay = inviteRelay();
        const r = await round(address);
        const record = pending();
        await suspend(r, keys, record);
        expect(storage.get(r.storage)).not.toContain(record.login);
        const complete = { stage: "complete", address, created };
        await expect(relay(complete, begin)).rejects.toThrow();
        expect(await relay({ stage: "keys", address }, begin)).toEqual({ type: "enter/invited", stage: "keys", ...keys });
        await expect(inviteRelay()(complete, begin)).rejects.toThrow();
        await expect(relay({ ...complete, address: address.replace("blueberry", "anothername") }, begin)).rejects.toThrow();
        await relay(complete, begin);
        expect(await resume(r)).toEqual({ state: record, created });
        await expect(resume(r)).rejects.toThrow();
        await expect(relay(complete, begin)).rejects.toThrow();
    });
    it.each(["expired", "changed"])("refuses a %s continuation", async (kind) => {
        const relay = inviteRelay();
        const r = await round(address);
        const state = pending();
        if (kind === "expired") state.signedAt -= 130000;
        await suspend(r, keys, state);
        await relay({ stage: "keys", address }, begin);
        if (kind === "changed") storage.set(r.storage, "AAAA" + storage.get(r.storage));
        await relay({ stage: "complete", address, created: true }, begin);
        await expect(resume(r)).rejects.toThrow();
    });
});
