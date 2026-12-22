// THE DOCK SAYS HOW ITS WINDOW RUNS TO THE SUPERVISOR'S FRAME (carry.ts `levelIs`; pwa-core.ts `levelTold`): a tab of a
// browser, the installed app, or a node of the person's own. One message on the dock's own channel, with no id, which
// nobody answers; said when the frame is up and again at every change of the level, and not otherwise. (What the
// frame does with it: Supervisor ui/src/host/frame-signed-level.test.ts.)
import { describe, expect, it } from "vitest";

import { REQUEST, carrier } from "./carry";
import { type Level, levelTold } from "./pwa-core";

const made = () => {
    const posted: Record<string, unknown>[] = [];
    const carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: () => undefined,
        who: () => "alice1",
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        device: () => undefined,
    });
    /** What the frame was told of the level, in order, each message whole. */
    const said = () => posted.filter((m) => m.action === "level" || "level" in m);
    return { carry, posted, said };
};
const word = (level: Level) => ({ type: REQUEST, channel: "dock", action: "level", level });
const HELLO = ["session", "network-name", "accounts", "signed"];

describe("the dock says how its window runs", () => {
    it("WHEN THE FRAME IS UP, and not before: one message on the dock's own channel, with the level and no id", () => {
        const { carry, posted, said } = made();
        carry.levelIs("web");
        expect(posted).toEqual([]);
        carry.frameUp(HELLO);
        expect(said()).toEqual([word("web")]);
    });
    it("at once where the frame is up already", () => {
        const { carry, said } = made();
        carry.frameUp(HELLO);
        expect(said()).toEqual([]);
        carry.levelIs("installed");
        expect(said()).toEqual([word("installed")]);
    });
    it("AGAIN AT EVERY CHANGE of the level, and not where it is said to be what it was", () => {
        const { carry, said } = made();
        carry.frameUp(HELLO);
        for (const level of ["web", "web", "installed", "installed", "light", "full", "full", "web"] as const) carry.levelIs(level);
        expect(said()).toEqual([word("web"), word("installed"), word("light"), word("full"), word("web")]);
    });
    it("the level that holds when the frame comes up is the one that is said: what it was before is not", () => {
        const { carry, said } = made();
        carry.levelIs("web");
        carry.levelIs("installed");
        carry.frameUp(HELLO);
        expect(said()).toEqual([word("installed")]);
    });
    it("a frame whose hello names nothing is told all the same: the word asks for no answer", () => {
        const { carry, said } = made();
        carry.levelIs("light");
        carry.frameUp([]);
        expect(said()).toEqual([word("light")]);
    });
    it("where the page said no level, the frame is told none", () => {
        const { carry, posted } = made();
        carry.frameUp(HELLO);
        expect(posted).toEqual([]);
    });
});

describe("the page that knows the level tells it (`levelTold`)", () => {
    /** The page as pwa.ts is: its level now, and who to call when something it says of itself may have changed. */
    const page = (level: Level) => {
        const hear: (() => void)[] = [];
        const now = { level };
        return {
            now,
            page: {
                get level() {
                    return now.level;
                },
                onChange: (fn: () => void) => void hear.push(fn),
            },
            changed: () => hear.forEach((fn) => fn()),
        };
    };
    it("at once, and at each change with the level as it then is", () => {
        const { now, page: p, changed } = page("web");
        const told: Level[] = [];
        levelTold(p, (level) => void told.push(level));
        expect(told).toEqual(["web"]);
        now.level = "installed";
        changed();
        expect(told).toEqual(["web", "installed"]);
    });
    it("through the carry to the frame: when it is up, at a change of the level, and not at a change of anything else the page says", () => {
        const { carry, said } = made();
        const { now, page: p, changed } = page("web");
        levelTold(p, carry.levelIs);
        expect(said()).toEqual([]);
        carry.frameUp(HELLO);
        expect(said()).toEqual([word("web")]);
        // (Something else changed: a new build is ready, an install became possible.)
        changed();
        changed();
        expect(said()).toEqual([word("web")]);
        now.level = "installed";
        changed();
        expect(said()).toEqual([word("web"), word("installed")]);
    });
});
