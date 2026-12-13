import { describe, expect, it } from "vitest";

import { DAY, HOUR, KEEP_DEFAULT, SPEND_DEFAULT, WEEK, amountFault, cleanKeep, cleanLimit, cleanSpend, isAmount, limitFault, spendOf, withLimit } from "./spend-core";

const isApp = (name: unknown): name is string => typeof name === "string" && /^[a-z][a-z0-9-]{0,17}$/.test(name);

describe("what an app may spend: the setting", () => {
    it("has the agreed defaults", () => {
        expect(SPEND_DEFAULT).toEqual({ all: { budget: "5", per: DAY }, ask_above: "0.1", default: { budget: "1", per: DAY, rate: 10 }, apps: {} });
        expect(spendOf(undefined)).toBe(SPEND_DEFAULT);
        expect(spendOf({})).toBe(SPEND_DEFAULT);
        expect(KEEP_DEFAULT).toEqual({ days: 90, entries: 5000 });
    });
    it("takes an amount as decimal text of at most four places", () => {
        for (const good of ["0", "1", "0.1", "12.5000", "999999999"]) expect(isAmount(good)).toBe(true);
        for (const bad of ["", "1.", ".5", "1.23456", "-1", "1e3", "one", 1, null, undefined, "1 000"]) expect(isAmount(bad)).toBe(false);
        expect(amountFault("0.1")).toBeNull();
        expect(amountFault("0")).not.toBeNull();
        expect(amountFault("x")).not.toBeNull();
    });
    it("says why a typed limit is not taken", () => {
        expect(limitFault({ budget: "1", per: DAY })).toBeNull();
        expect(limitFault({ budget: "1", per: DAY, rate: 10 })).toBeNull();
        expect(limitFault({ budget: "abc", per: DAY })).toMatch(/number of PSI/);
        expect(limitFault({ budget: "0", per: DAY })).toMatch(/above zero/);
        expect(limitFault({ budget: "1", per: 60 })).toMatch(/hour, a day or a week/);
        for (const rate of [0, 601, 1.5, "10"]) expect(limitFault({ budget: "1", per: HOUR, rate })).toMatch(/whole number/);
    });
    it("takes a limit whole or not at all, and `ask` only in an app's entry", () => {
        expect(cleanLimit({ budget: "2", per: WEEK, rate: 30, ask: true, more: 1 })).toEqual({ budget: "2", per: WEEK, rate: 30 });
        expect(cleanLimit({ budget: "2", per: WEEK, ask: true }, true)).toEqual({ budget: "2", per: WEEK, ask: true });
        expect(cleanLimit({ budget: "2", per: WEEK, ask: "yes" }, true)).toEqual({ budget: "2", per: WEEK });
        for (const bad of [null, "1", [], { budget: 2, per: DAY }, { budget: "2" }, { budget: "2", per: DAY, rate: 0 }]) expect(cleanLimit(bad)).toBeUndefined();
    });
    it("cleans a setting read from anywhere, part by part", () => {
        expect(cleanSpend(undefined, isApp)).toBeUndefined();
        expect(cleanSpend("x", isApp)).toBeUndefined();
        expect(cleanSpend({}, isApp)).toEqual(SPEND_DEFAULT);
        expect(
            cleanSpend(
                {
                    all: { budget: "8", per: WEEK },
                    ask_above: "0.25",
                    default: { budget: "0.5", per: HOUR },
                    apps: { chat: { budget: "2", per: DAY, rate: 5 }, mail: { budget: "1", per: DAY, ask: true }, "Not An App": { budget: "1", per: DAY }, forum: { budget: "-1", per: DAY } },
                },
                isApp,
            ),
        ).toEqual({ all: { budget: "8", per: WEEK }, ask_above: "0.25", default: { budget: "0.5", per: HOUR }, apps: { chat: { budget: "2", per: DAY, rate: 5 }, mail: { budget: "1", per: DAY, ask: true } } });
        // (An ill-made part falls to its default; the rest stands.)
        expect(cleanSpend({ all: { budget: "0", per: DAY }, ask_above: 3, default: { budget: "1", per: 7 }, apps: [] }, isApp)).toEqual(SPEND_DEFAULT);
        expect(cleanSpend({ ask_above: "0.5" }, isApp)).toEqual({ ...SPEND_DEFAULT, ask_above: "0.5" });
    });
    it("names no more apps than its bound", () => {
        const many = Object.fromEntries(Array.from({ length: 80 }, (_, n) => [`app${n}`, { budget: "1", per: DAY }]));
        expect(Object.keys(cleanSpend({ apps: many }, isApp)!.apps)).toHaveLength(64);
    });
    it("sets and takes away one app's entry without touching the others", () => {
        const one = withLimit(SPEND_DEFAULT, "chat", { budget: "2", per: DAY });
        expect(one.apps).toEqual({ chat: { budget: "2", per: DAY } });
        expect(SPEND_DEFAULT.apps).toEqual({});
        const two = withLimit(one, "mail", { budget: "1", per: WEEK, ask: true });
        expect(withLimit(two, "chat", null).apps).toEqual({ mail: { budget: "1", per: WEEK, ask: true } });
        expect(withLimit(two, "forum", null).apps).toEqual(two.apps);
    });
    it("cleans how long the log is kept", () => {
        expect(cleanKeep({ days: 30, entries: 1000 })).toEqual({ days: 30, entries: 1000 });
        for (const bad of [undefined, {}, { days: 0, entries: 1000 }, { days: 30, entries: 50 }, { days: 1.5, entries: 1000 }, { days: "30", entries: 1000 }]) expect(cleanKeep(bad)).toBeUndefined();
    });
});
