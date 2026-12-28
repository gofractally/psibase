import { describe, expect, it, vi } from "vitest";
import { bool, boundedList, boundedUtf8, bytes, tuple, utf8 } from "../../../../../external/psio/js/src/types";
import { directAccount, directAt, directLink, readInstalls, updateInstalls, withDirect } from "./direct-installs";
import { settingsAt } from "./settings-core";

const active = () => true;
const read = tuple(utf8);
const save = tuple(utf8, bytes, bytes);
const list = boundedList(boundedUtf8(24), 128);

function fixture() {
    const storage = new Map<string, Uint8Array>();
    const vault = new Map<number, { scope: string; plain: Uint8Array }>();
    function device(network: string, user: string) {
        const scope = network + "/" + user;
        return {
            async askHome(method: string, args: Uint8Array) {
                const saved = storage.get(scope) ?? new Uint8Array();
                if (method === "direct_installs") {
                    expect(read.decode(args)).toEqual([user]);
                    return bytes.encode(saved);
                }
                expect(method).toBe("save_direct_installs");
                const [account, before, next] = save.decode(args);
                expect(account).toBe(user);
                if (before.length !== saved.length || !before.every((byte, n) => byte === saved[n])) return bool.encode(false);
                storage.set(scope, next);
                return bool.encode(true);
            },
            async sealBytes(action: "seal" | "unseal", name: string, data: Uint8Array, account: string) {
                expect(account).toBe(user);
                expect(name).toBe("direct-installs-v1");
                if (action === "seal") {
                    const id = vault.size + 1;
                    vault.set(id, { scope, plain: data });
                    return Uint8Array.of(id, 255, 3);
                }
                const item = vault.get(data[0]!);
                if (!item || item.scope !== scope) throw new Error("locked");
                return item.plain;
            },
        };
    }
    return { device, storage };
}

describe("Home direct installs", () => {
    it("routes a shared account to review on this Home without any private URL components", () => {
        const link = directLink("https://home.network.test:8080/?token=secret", "example");
        expect(link).toBe("https://home.network.test:8080/#settings/apps/install/example");
        expect(directAt(new URL(link).hash)).toBe("example");
        expect(settingsAt("/", new URL(link).hash)).toEqual({ word: "apps" });
        expect(settingsAt("/example", new URL(link).hash)).toBeUndefined();
        for (const bad of ["", "home", "supervisor", "appstore", "example+1", "example/other", "../evil", "foo%2Fbar", "file.js", "a?b", "A", "a".repeat(25)]) {
            expect(directAccount(bad)).toBe(false);
            expect(settingsAt("/", "#settings/apps/install/" + bad)).toBeUndefined();
            expect(() => directLink("https://home.test", bad)).toThrow();
        }
    });

    it("matches the Rust PSSZ call bytes", async () => {
        const bridge = fixture().device("a", "alice");
        const spy = vi.spyOn(bridge, "askHome");
        const empty = await readInstalls(bridge, "alice");
        await updateInstalls(bridge, "alice", empty, "example", true, active);
        expect(spy.mock.calls).toEqual([
            ["direct_installs", Uint8Array.of(4, 0, 0, 0, 4, 0, 0, 0, 97, 108, 105, 99, 101)],
            ["save_direct_installs", Uint8Array.of(12, 0, 0, 0, 12, 0, 0, 0, 17, 0, 0, 0, 17, 0, 0, 0, 97, 108, 105, 99, 101, 1, 255, 3)],
        ]);
    });

    it("keeps only ciphertext in the table and survives a reload, another device, removal and conflicting edits", async () => {
        const { device, storage } = fixture();
        const alice = device("a", "alice");
        const first = await readInstalls(alice, "alice");
        await updateInstalls(alice, "alice", first, "example", true, active);
        expect(storage.get("a/alice")).toEqual(Uint8Array.of(1, 255, 3));
        const laptop = device("a", "alice");
        const next = await readInstalls(laptop, "alice");
        expect(next.accounts).toEqual(["example"]);
        expect(await updateInstalls(laptop, "alice", first, "other", true, active)).toBeUndefined();
        expect((await readInstalls(alice, "alice")).accounts).toEqual(["example"]);
        await updateInstalls(laptop, "alice", next, "example", false, active);
        expect((await readInstalls(alice, "alice")).accounts).toEqual([]);
    });

    it("rejects an account or network switch, including misdirected ciphertext", async () => {
        const { device, storage } = fixture();
        const alice = device("a", "alice");
        const empty = await readInstalls(alice, "alice");
        const changed = vi.fn().mockReturnValueOnce(true).mockReturnValue(false);
        expect(await updateInstalls(alice, "alice", empty, "example", true, changed)).toBeUndefined();
        expect(storage.size).toBe(0);
        const next = await updateInstalls(alice, "alice", empty, "example", true, active);
        for (const [network, who] of [["a", "carol"], ["b", "alice"]] as const) {
            const other = device(network, who);
            expect((await readInstalls(other, who)).accounts).toEqual([]);
            storage.set(network + "/" + who, next!.sealed);
            await expect(readInstalls(other, who)).rejects.toThrow("locked");
        }
    });

    it("never trusts malformed, duplicate or reserved names from shared data", async () => {
        const bridge = fixture().device("a", "alice");
        for (const accounts of [["example", "example"], ["home"], ["app.test"]]) {
            const forged = { ...bridge, askHome: async () => bytes.encode(Uint8Array.of(1)), sealBytes: async () => list.encode(accounts) };
            await expect(readInstalls(forged, "alice")).rejects.toThrow();
        }
    });

    it("falls back to the account and never adds private names to the public cache", () => {
        const store = [{ app: "listed", name: "Listed", about: "Available" }];
        expect(withDirect(store, ["listed", "example"])).toEqual([...store, { app: "example", name: "@example", about: "Added by account" }]);
        expect(store).toHaveLength(1);
    });
});
