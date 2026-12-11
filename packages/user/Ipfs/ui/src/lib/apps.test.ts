// An app's folder in the user's files: the amounts a person may give, what
// a row says, and what the list asks of the plugin (mocked at its API).
import { describe, expect, it } from "vitest";

import { FakePlugin } from "@/test/fake-plugin";

import {
    DEFAULT_QUOTA,
    MAX_QUOTA,
    MIN_QUOTA,
    againQuota,
    amountOf,
    appFolders,
    endApp,
    noteOf,
    quotaFault,
    quotaOf,
    setQuota,
    usageOf,
} from "./apps";
import type { AppFolder } from "./plugin";

const folder = (app: string, with_: Partial<AppFolder> = {}): AppFolder => ({
    app, granted: true, quota: 65536, used: 0, by_default: false, ended: false, tier: 0, ...with_,
});

describe("an app's quota", () => {
    it("is between 1 KB and 1 TB", () => {
        expect(MIN_QUOTA).toBe(1024);
        expect(MAX_QUOTA).toBe(1099511627776);
        expect(quotaFault(1024)).toBeNull();
        expect(quotaFault(MAX_QUOTA)).toBeNull();
        expect(quotaFault(1023)).toMatch(/least/);
        expect(quotaFault(0)).toMatch(/least/);
        expect(quotaFault(MAX_QUOTA + 1024)).toMatch(/most/);
        expect(quotaFault(Number.NaN)).toMatch(/whole/);
        expect(quotaFault(2048.5)).toMatch(/whole/);
    });
    it("is read from what was typed, in KB or MB", () => {
        expect(quotaOf("64", "KB")).toEqual({ bytes: 65536 });
        expect(quotaOf(" 2 ", "MB")).toEqual({ bytes: 2097152 });
        expect(quotaOf("1", "KB")).toEqual({ bytes: 1024 });
        expect(quotaOf("1048576", "MB")).toEqual({ bytes: MAX_QUOTA });
        expect(quotaOf("1073741824", "KB")).toEqual({ bytes: MAX_QUOTA });
    });
    it("is refused in plain words where it is not an amount, or out of bounds", () => {
        expect(quotaOf("", "KB")).toEqual({ fault: "Give an amount." });
        expect(quotaOf("0", "KB")).toEqual({ fault: "The least an app can be given is 1 KB." });
        expect(quotaOf("-5", "MB")).toEqual({ fault: "Give an amount in whole numbers." });
        expect(quotaOf("1.5", "MB")).toEqual({ fault: "Give an amount in whole numbers." });
        expect(quotaOf("many", "KB")).toEqual({ fault: "Give an amount in whole numbers." });
        expect(quotaOf("1048577", "MB")).toEqual({ fault: "The most an app can be given is 1 TB." });
        expect(quotaOf("1e3", "KB")).toEqual({ fault: "Give an amount in whole numbers." });
    });
    it("is put in the form as whole MB or as KB, never less than it is and never under 1 KB", () => {
        expect(amountOf(65536)).toEqual({ amount: "64", unit: "KB" });
        expect(amountOf(1048576)).toEqual({ amount: "1", unit: "MB" });
        expect(amountOf(5 * 1048576)).toEqual({ amount: "5", unit: "MB" });
        expect(amountOf(1048576 + 1024)).toEqual({ amount: "1025", unit: "KB" });
        expect(amountOf(1500)).toEqual({ amount: "2", unit: "KB" });
        expect(amountOf(0)).toEqual({ amount: "1", unit: "KB" });
        expect(amountOf(10)).toEqual({ amount: "1", unit: "KB" });
        expect(amountOf(MAX_QUOTA * 4)).toEqual({ amount: "1048576", unit: "MB" });
        // What the form starts with is an amount the form takes.
        for (const bytes of [0, 1, 1024, 65536, 1500000, MAX_QUOTA]) {
            const { amount, unit } = amountOf(bytes);
            expect(quotaOf(amount, unit)).toHaveProperty("bytes");
        }
    });
});

describe("a row of the Apps list", () => {
    it("says what is used of the quota, the plugin's numbers as numbers or digits", () => {
        expect(usageOf(folder("shop", { used: 12288 }))).toBe("12.0 KB of 64.0 KB used");
        expect(usageOf(folder("shop", { used: "500", quota: "1048576" }))).toBe("500 bytes of 1.0 MB used");
        expect(usageOf(folder("shop", { granted: false, quota: 0, used: 2048 }))).toBe("2.0 KB kept");
        expect(usageOf(folder("shop", { granted: false, quota: 0 }))).toBe("Nothing kept");
    });
    it("says where the network gave the folder, and where the user stopped it", () => {
        expect(noteOf(folder("shop"))).toBeNull();
        expect(noteOf(folder("home", { by_default: true }))).toMatch(/^Given by the network for its settings/);
        expect(noteOf(folder("home", { granted: false, quota: 0, ended: true }))).toMatch(/^Stopped by you/);
        expect(noteOf(folder("shop", { granted: false, quota: 0, used: 10 }))).toMatch(/still in your files/);
        expect(noteOf(folder("shop", { granted: false, quota: 0 }))).toBe("Not allowed to store files for you.");
    });
    it("is allowed again with what it had, or 64 KB, and never less than it holds", () => {
        expect(DEFAULT_QUOTA).toBe(65536);
        const stopped = folder("shop", { granted: false, quota: 0 });
        expect(againQuota(stopped)).toBe(65536);
        expect(againQuota(stopped, 4096)).toBe(4096);
        expect(againQuota(folder("shop", { granted: false, quota: "2048" }), 4096)).toBe(2048);
        expect(againQuota(folder("shop", { granted: false, quota: 0, used: 200000 }))).toBe(200000);
        expect(againQuota(folder("shop", { granted: false, quota: 0, used: 10 }), 500)).toBe(1024);
    });
});

describe("the Apps list and the plugin", () => {
    it("lists the apps by name", async () => {
        const plugin = new FakePlugin("alice").app("shop", { used: 100 }).app("home", { by_default: true, quota: 16384 });
        const got = await appFolders(plugin);
        expect(got.map((one) => one.app)).toEqual(["home", "shop"]);
        expect(plugin.made("app_folders")).toEqual([{}]);
    });
    it("gives a quota within the bounds, and asks nothing of the plugin outside them", async () => {
        const plugin = new FakePlugin("alice").app("shop");
        await setQuota(plugin, "shop", 2097152);
        expect(plugin.made("app_set_quota")).toEqual([{ app: "shop", quota: 2097152 }]);
        expect(plugin.apps[0].quota).toBe(2097152);
        await expect(setQuota(plugin, "shop", 100)).rejects.toThrow(/least/);
        await expect(setQuota(plugin, "shop", MAX_QUOTA * 2)).rejects.toThrow(/most/);
        expect(plugin.made("app_set_quota")).toHaveLength(1);
    });
    it("ends a grant, keeping the files or with them", async () => {
        const plugin = new FakePlugin("alice").app("shop", { used: 100 }).app("notes", { used: 5 });
        await endApp(plugin, "shop", false);
        await endApp(plugin, "notes", true);
        expect(plugin.made("app_end")).toEqual([
            { app: "shop", delete: false },
            { app: "notes", delete: true },
        ]);
        expect(await appFolders(plugin)).toEqual([folder("shop", { granted: false, quota: 0, used: 100 })]);
    });
});
