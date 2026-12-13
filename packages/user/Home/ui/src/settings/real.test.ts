import { describe, expect, it } from "vitest";

import type { Data } from "../data/api";
import { type HomeSettings, cleanSettings } from "../desk";
import type { SettingsHost } from "./host";
import { type RealHooks, realHooks } from "./real";
import { DAY, HOUR, SPEND_DEFAULT, WEEK } from "./spend-core";
import { NotYet, stubs } from "./stubs";

/** A dock in a few lines: the settings in memory, and what was asked of it. */
const dock = (start: Partial<HomeSettings> = {}, as: string | null = "alice") => {
    const who = as ?? undefined;
    let values: HomeSettings = { appearance: "auto", ...start };
    const asked: string[] = [];
    const writes: Partial<HomeSettings>[] = [];
    let synced = true;
    const host: SettingsHost = {
        who: () => who,
        network: () => "Psinet",
        settings: () => (who ? { get: () => values, set: (patch) => (writes.push(patch), void (values = { ...values, ...patch })) } : undefined),
        synced: () => synced,
        choose: (appearance) => (asked.push(`choose ${appearance}`), void (values = { ...values, appearance })),
        apps: () => [
            { app: "chat", name: "Chat", about: "Talk" },
            { app: "forum", name: "Forum" },
            { app: "ipfs", name: "Files" },
        ],
        iconOf: (app) => (app === "forum" ? "/proxy/appstore/listing/forum/icon" : undefined),
        seen: () => ["forum", "gone"],
        granted: () => void asked.push("granted"),
        forgetPlaces: () => void asked.push("forget"),
        active: () => undefined,
        usable: () => true,
        showDesktop: () => undefined,
        installRows: () => [],
        favourites: () => undefined,
    };
    return { hooks: realHooks(() => host), asked, writes, values: () => values, unsync: () => (synced = false) };
};

describe("the real hooks of Settings", () => {
    it("session: the dock's account and network", async () => {
        expect(await dock().hooks.session()).toEqual({ account: "alice", network: "Psinet" });
        expect(await dock({}, null).hooks.session()).toEqual({ account: null, network: "Psinet" });
    });
    it("storeApp: the dock's own list, with the app's picture; null for an app it does not list", async () => {
        const { hooks } = dock();
        expect(await hooks.storeApp("forum")).toMatchObject({ account: "forum", name: "Forum", icon: "/proxy/appstore/listing/forum/icon", installed: true });
        expect(await hooks.storeApp("chat")).toMatchObject({ name: "Chat", icon: null });
        expect(await hooks.storeApp("explorer")).toBeNull();
    });
    it("appearance and setAppearance: read from the settings, set through the dock's own `choose`", async () => {
        const at = dock({ appearance: "dark" });
        expect(await at.hooks.appearance()).toBe("dark");
        await at.hooks.setAppearance("light");
        expect(at.asked).toEqual(["choose light"]);
        expect(await at.hooks.appearance()).toBe("light");
    });
    it("kept: whether the settings are the account's file's", async () => {
        const at = dock();
        expect(await at.hooks.kept()).toBe(true);
        at.unsync();
        expect(await at.hooks.kept()).toBe(false);
    });
    it("forgetPlaces: the dock's", async () => {
        const at = dock();
        await at.hooks.forgetPlaces();
        expect(at.asked).toEqual(["forget"]);
    });
    it("grants: the defaults, what the account said, and what asked; only apps of the dock; no ringing", async () => {
        const at = dock({ reach: { chat: false, mail: true }, media: { forum: true }, hosts: { ipfs: ["kumo.example", "nord.example"] } });
        expect(await at.hooks.grants()).toEqual({
            reach: [
                { app: "chat", name: "Chat", on: false },
                { app: "forum", name: "Forum", on: false },
            ],
            ring: [],
            media: [
                { app: "chat", name: "Chat", on: true },
                { app: "forum", name: "Forum", on: true },
            ],
            hosts: [
                { app: "ipfs", name: "Files", domain: "kumo.example" },
                { app: "ipfs", name: "Files", domain: "nord.example" },
            ],
        });
    });
    it("setGrant: one key of the settings, the others as they were; the dock is told of a reach", async () => {
        const at = dock({ reach: { chat: false } });
        await at.hooks.setGrant("reach", "forum", true);
        expect(at.values().reach).toEqual({ chat: false, forum: true });
        expect(at.asked).toEqual(["granted"]);
        await at.hooks.setGrant("media", "chat", false);
        expect(at.values().media).toEqual({ chat: false });
        expect(at.asked).toEqual(["granted"]);
        await expect(at.hooks.setGrant("ring", "chat", true)).rejects.toThrow(/not part of this Home/);
        await expect(at.hooks.setGrant("reach", "Not An App", true)).rejects.toThrow();
    });
    it("removeHost: takes back one app's way to one host", async () => {
        const at = dock({ hosts: { ipfs: ["kumo.example", "nord.example"] } });
        await at.hooks.removeHost("ipfs", "kumo.example");
        expect(at.values().hosts).toEqual({ ipfs: ["nord.example"] });
        await expect(at.hooks.removeHost("ipfs", "not a host")).rejects.toThrow();
    });
    it("spend and spends: each app of the dock with its entry or the default, and NO figure of use", async () => {
        const at = dock({ spend: { ...SPEND_DEFAULT, apps: { forum: { budget: "2", per: WEEK, rate: 30 }, mail: { budget: "1", per: DAY, ask: true } } } });
        expect(await at.hooks.spend("chat")).toEqual({ app: "chat", name: "Chat", approved: false, limit: { budget: "1", per: DAY, rate: 10 }, spent: null, periodEnds: null, lastMinute: 0 });
        const all = await at.hooks.spends();
        expect(all.map((one) => one.app)).toEqual(["chat", "forum", "ipfs", "mail"]);
        expect(all[1]).toMatchObject({ approved: true, limit: { budget: "2", per: WEEK, rate: 30 }, spent: null });
        expect(all[3]).toMatchObject({ name: "mail", limit: { budget: "1", per: DAY, ask: true }, spent: null });
        expect(await dock().hooks.spends()).toHaveLength(3);
    });
    it("setSpend: sets and takes away one entry, and refuses a limit that is not well made", async () => {
        const at = dock();
        await at.hooks.setSpend("chat", { budget: "0.5", per: HOUR });
        expect(at.values().spend).toEqual({ ...SPEND_DEFAULT, apps: { chat: { budget: "0.5", per: HOUR } } });
        await at.hooks.setSpend("chat", { budget: "0.5", per: HOUR, ask: true });
        expect(at.values().spend?.apps.chat).toEqual({ budget: "0.5", per: HOUR, ask: true });
        await at.hooks.setSpend("chat", null);
        expect(at.values().spend?.apps).toEqual({});
        const before = at.writes.length;
        await expect(at.hooks.setSpend("chat", { budget: "lots", per: DAY })).rejects.toThrow(/number of PSI/);
        await expect(at.hooks.setSpend("chat", { budget: "1", per: 5 })).rejects.toThrow(/hour, a day or a week/);
        await expect(at.hooks.setSpend("chat", { budget: "1", per: DAY, rate: 0 })).rejects.toThrow(/whole number/);
        expect(at.writes).toHaveLength(before);
    });
    it("spendAll and setSpendAll: all apps together and the size that asks; no figure of use", async () => {
        const at = dock();
        expect(await at.hooks.spendAll()).toEqual({ limit: { budget: "5", per: DAY }, spent: null, periodEnds: null, askAbove: "0.1" });
        await at.hooks.setSpendAll({ budget: "8", per: WEEK }, "0.25");
        expect(await at.hooks.spendAll()).toMatchObject({ limit: { budget: "8", per: WEEK }, askAbove: "0.25" });
        expect(at.values().spend?.default).toEqual(SPEND_DEFAULT.default);
        await expect(at.hooks.setSpendAll({ budget: "8", per: WEEK }, "0")).rejects.toThrow(/above zero/);
        await expect(at.hooks.setSpendAll({ budget: "", per: WEEK }, "0.1")).rejects.toThrow();
    });
    it("spendDefault and setSpendDefault: what an app has where it has no entry; never `ask`", async () => {
        const at = dock();
        expect(await at.hooks.spendDefault()).toEqual({ budget: "1", per: DAY, rate: 10 });
        await at.hooks.setSpendDefault({ budget: "3", per: DAY, ask: true });
        expect(at.values().spend?.default).toEqual({ budget: "3", per: DAY });
        expect((await at.hooks.spend("ipfs")).limit).toEqual({ budget: "3", per: DAY });
        await expect(at.hooks.setSpendDefault({ budget: "0", per: DAY })).rejects.toThrow(/above zero/);
    });
    it("activityKeeping and setActivityKeeping: the setting; how many are held is not known", async () => {
        const at = dock();
        expect(await at.hooks.activityKeeping()).toEqual({ days: 90, entries: 5000, held: null, shared: false });
        await at.hooks.setActivityKeeping(30, 1000);
        expect(await at.hooks.activityKeeping()).toEqual({ days: 30, entries: 1000, held: null, shared: false });
        await expect(at.hooks.setActivityKeeping(0, 1000)).rejects.toThrow();
    });
    it("describeFirst and setDescribeFirst: off until the person turns it on", async () => {
        const at = dock();
        expect(await at.hooks.describeFirst()).toBe(false);
        await at.hooks.setDescribeFirst(true);
        expect(at.values().describe_first).toBe(true);
        expect(await at.hooks.describeFirst()).toBe(true);
    });
    it("what is written survives the settings' own cleaning (desk.ts `cleanSettings`), and ill-made parts do not", async () => {
        const at = dock();
        await at.hooks.setSpend("chat", { budget: "2", per: DAY, rate: 5 });
        await at.hooks.setDescribeFirst(true);
        await at.hooks.setActivityKeeping(365, 20000);
        const read = cleanSettings(JSON.parse(JSON.stringify(at.values())));
        expect(read).toMatchObject({ spend: at.values().spend, describe_first: true, activity: { days: 365, entries: 20000 } });
        expect(cleanSettings({ spend: "x", describe_first: "yes", activity: { days: -1, entries: 1 } })).toEqual({});
    });
    it("nobody signed in: a hook of the account's refuses, and nothing is written", async () => {
        const at = dock({}, null);
        for (const ask of [() => at.hooks.appearance(), () => at.hooks.grants(), () => at.hooks.spends(), () => at.hooks.setSpend("chat", null), () => at.hooks.setAppearance("dark")]) await expect(ask()).rejects.toThrow(/Nobody is signed in/);
        expect(at.asked).toEqual([]);
    });
});

describe("the stubs of Settings", () => {
    it("every hook is answered by exactly one of the two files", () => {
        const real = Object.keys(dock().hooks);
        const stub = Object.keys(stubs);
        expect(real.filter((name) => stub.includes(name))).toEqual([]);
        // (The compiler holds the other half: `stubs` is `Omit<Data, keyof RealHooks>`.)
        const all: (keyof Data)[] = [...(real as (keyof RealHooks)[]), ...(stub as (keyof typeof stubs)[])];
        expect(new Set(all).size).toBe(real.length + stub.length);
    });
    it("a stub answers nothing: it says `NotYet`, or that nothing is in force, or never tells", async () => {
        for (const name of ["activity", "activityEntry", "clearActivity", "describe", "readArgs", "staged", "stagedOne", "answerStaged", "publishedKeys", "relays", "tests", "outsideList", "outsideRemove", "estimate", "pending", "fuel"] as const) {
            const error = await (stubs[name] as () => Promise<unknown>)().then(
                () => undefined,
                (why: unknown) => why,
            );
            expect(error, name).toBeInstanceOf(NotYet);
            expect((error as Error).name).toBe("NotYet");
        }
        expect(await stubs.limitsEnforced()).toBe(false);
        let told = 0;
        stubs.onActivity(() => told++)();
        stubs.onTransaction(() => told++)();
        expect(told).toBe(0);
    });
});
