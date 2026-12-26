import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { PageContext } from "./context";
import { loadDevice, NETWORK_KEY, readAccounts, recheckDevice } from "./device";
import { runManageStep } from "./manage";
import * as passkey from "./passkey";

const DEVICE = "psibase.accounts.v1";
const net = { siblingOrigin: (service: string) => `https://${service}.test`, token: "guest" };
const entry = (name: string) => ({ name, ownerSeq: "0", activeSeq: "0" });
const keep = (names: string[]) => window.localStorage.setItem(DEVICE, JSON.stringify({ accounts: names.map(entry) }));
const record = (account: string, seq = 0) => ({
    account, owner: { key: "01", seq: 0 }, active: { key: "02", seq }, state: "normal",
});
const accountOf = (init: RequestInit) => /account\(name: "([^"]+)"\)/.exec(String(init.body))![1];
const ok = (body: unknown) => ({ ok: true, json: async () => body });

const gate = () => {
    let open!: () => void;
    const ready = new Promise<void>((resolve) => { open = resolve; });
    return { ready, open };
};

beforeEach(() => {
    window.localStorage.clear();
    window.sessionStorage.clear();
});

afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    document.body.replaceChildren();
});

describe("reading accounts on the sign-in pages", () => {
    it("limits independent reads, fills available slots and returns results in input order", async () => {
        const accounts = Array.from({ length: 11 }, (_, i) => entry(`user${i}`));
        let active = 0;
        let peak = 0;
        const first = gate();
        const last = gate();
        const batch = readAccounts(accounts, async (name) => {
            peak = Math.max(peak, ++active);
            if (name === "user0") await first.ready;
            else await Promise.resolve();
            if (name === "user10") last.open();
            --active;
            return name;
        });
        expect(active).toBe(4);
        await last.ready;
        first.open();
        expect(await batch).toEqual(accounts.map((a) => a.name));
        expect(peak).toBe(4);
        expect(await readAccounts([], async () => "unexpected")).toEqual([]);
    });

    it("rejects the welcome batch on an unavailable check, with no partial result", async () => {
        await expect(readAccounts(["alice", "bob"].map(entry), async (name) => {
            if (name === "bob") throw new Error("offline");
            return { exists: false };
        })).rejects.toThrow("offline");
    });

    it("defers changes until reads finish, removes confirmed missing accounts and keeps failed reads", async () => {
        const accounts = [entry("gone"), entry("failed"), entry("partial"), entry("changed"), { ...entry("imported"), source: "imported" }];
        window.localStorage.setItem(DEVICE, JSON.stringify({ accounts }));
        const slow = gate();
        const calls: string[] = [];
        vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
            expect(url).toBe("https://auth-sig.test/graphql");
            expect(init.headers).toMatchObject({ Authorization: "Bearer guest" });
            const name = accountOf(init);
            calls.push(name);
            if (name === "failed") return { ok: false, status: 503 };
            if (name === "partial") return ok({ data: {} });
            if (name === "changed") await slow.ready;
            return ok({ data: { account: name === "gone" ? null : record(name, 1) } });
        });
        const run = recheckDevice(net);
        expect(calls).toEqual(accounts.slice(0, 4).map((a) => a.name));
        await Promise.resolve();
        expect(loadDevice().accounts).toEqual(accounts);
        slow.open();
        await run;
        expect(calls).toEqual(accounts.map((a) => a.name));
        expect(loadDevice().accounts).toEqual([entry("failed"), entry("partial"), { ...entry("changed"), held: false }, accounts[4]]);
    });

    it.each(["network", "device"])("discards stale results when the %s has changed", async (where) => {
        keep(["alice"]);
        const slow = gate();
        vi.stubGlobal("fetch", async () => {
            await slow.ready;
            return ok({ data: { account: null } });
        });
        const run = recheckDevice(net);
        if (where === "network") window.localStorage.setItem(NETWORK_KEY, "another");
        else keep(["alice", "bob"]);
        const now = window.localStorage.getItem(DEVICE);
        slow.open();
        await expect(run).rejects.toThrow(/changed/);
        expect(window.localStorage.getItem(DEVICE)).toBe(now);
    });

    it("requests usage, sponsor and records together and discards a superseded selection's terminal note", async () => {
        keep(["alice", "bob", "carol"]);
        for (const id of ["mg-title", "mg-lede", "mg-body", "mg-notice", "mg-below"]) {
            const node = document.createElement("div");
            node.id = id;
            document.body.append(node);
        }
        const initial = gate();
        const asked: string[] = [];
        vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
            const name = url.endsWith("/graphql") ? accountOf(init) : undefined;
            asked.push(name ?? url);
            await initial.ready;
            return ok(name ? { data: { account: record(name) } } : {});
        });
        const pending = gate();
        const oldNote = gate();
        vi.spyOn(passkey, "terminalNote").mockImplementation(async (name) => {
            if (name !== "bob") return {};
            pending.open();
            await oldNote.ready;
            return { at: 100, publicKey: "02" };
        });
        const show = vi.fn();
        const first = runManageStep({
            net, show, app: "home", $: (id: string) => document.getElementById(id),
            carried: () => undefined,
        } as unknown as PageContext);
        expect(asked).toEqual(["https://x-signup.test/status", "alice", "bob", "carol", "https://x-usage.test/me"]);
        initial.open();
        await first;
        const names = () => Array.from(document.querySelectorAll(".si-acct .si-dest-host"), (el) => el.textContent);
        const rows = document.querySelectorAll<HTMLButtonElement>(".si-acct");
        expect(names()).toEqual(["alice", "bob", "carol"]);
        rows[1].click();
        await pending.ready;
        rows[2].click();
        await vi.waitFor(() => expect(show).toHaveBeenCalledTimes(2));
        oldNote.open();
        await Promise.resolve();
        await Promise.resolve();
        expect(document.querySelector(".si-open .si-dest-host")?.textContent).toBe("carol");
        expect(loadDevice().accounts[1].terminal).toBeUndefined();
        expect(show).toHaveBeenCalledTimes(2);
    });
});
