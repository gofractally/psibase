import { describe, expect, it } from "vitest";

import { PAGE_WRITES, RETRIES, RETRY_MS, WINDOW_MS, placeOn } from "./place";

/**
 * A TAB, as place.ts uses one: its entries, which one it is at, and a browser's ways of refusing a write (`throws`: as
 * WebKit; `drops`: as Chromium, without a word). The clock and the one timer are the test's.
 */
const tab = (start = "/") => {
    const entries: { url: string; state: unknown }[] = [{ url: start, state: null }];
    let index = 0;
    let clock = 1_000_000;
    let heard: (() => void) | undefined;
    const timers: { work: () => void; at: number }[] = [];
    const rules = { throws: false, drops: false };
    const parts = () => new URL(entries[index]?.url ?? "/", "https://home.net.test");
    const refused = () => {
        if (rules.throws) throw new Error("SecurityError: too many in a short time");
        return rules.drops;
    };
    const left: string[] = [];
    const win = {
        location: {
            get pathname() {
                return parts().pathname;
            },
            get search() {
                return parts().search;
            },
            get hash() {
                return parts().hash;
            },
            assign: (href: string) => void left.push(href),
        },
        history: {
            get state() {
                return entries[index]?.state ?? null;
            },
            pushState: (state: unknown, _unused: string, url: string) => {
                if (refused()) return;
                entries.splice(index + 1, entries.length, { url, state });
                index++;
            },
            replaceState: (state: unknown, _unused: string, url: string) => {
                if (refused()) return;
                entries[index] = { url, state };
            },
            back: () => {
                if (index === 0) return;
                index--;
                heard?.();
            },
        },
        addEventListener: (_type: "popstate", to: () => void) => void (heard = to),
        setTimeout: (work: () => void, ms: number) => timers.push({ work, at: clock + ms }),
        clearTimeout: (id: never) => void (timers[(id as number) - 1] = { work: () => undefined, at: Infinity }),
    };
    return {
        win,
        place: placeOn(win, () => clock),
        rules,
        left,
        urls: () => entries.map((entry) => entry.url),
        at: () => index,
        state: () => entries[index]?.state,
        /** How many timers are set and have neither run nor been taken back. */
        pending: () => timers.filter((timer) => timer.at !== Infinity).length,
        /** Time passes: every timer that is due runs, in order. (One that is set meanwhile waits for the next passing.) */
        pass: (ms: number) => {
            clock += ms;
            for (const timer of [...timers]) {
                if (timer.at > clock) continue;
                timer.at = Infinity;
                timer.work();
            }
        },
    };
};

describe("where the tab is", () => {
    it("the address as text and in its three parts, and what this entry carries", () => {
        const t = tab("/@tokens/send?to=bob2#memo");
        expect(t.place.here()).toBe("/@tokens/send?to=bob2#memo");
        expect(t.place.at()).toEqual({ pathname: "/@tokens/send", search: "?to=bob2", hash: "#memo" });
        expect(t.place.carried()).toEqual({});
        t.place.moved("/#settings/apps", { settingsList: true });
        expect(t.place.carried()).toEqual({ settingsList: true });
    });
});

describe("a person's move", () => {
    it("adds one entry, and Back returns to where they were", () => {
        const t = tab();
        expect(t.place.moved("/@tokens/")).toBe(true);
        expect(t.urls()).toEqual(["/", "/@tokens/"]);
        t.place.back();
        expect(t.place.here()).toBe("/");
    });
    it("to the place the tab is at adds nothing", () => {
        const t = tab("/@tokens/");
        expect(t.place.moved("/@tokens/")).toBe(false);
        expect(t.urls()).toEqual(["/@tokens/"]);
    });
    it("that the browser refuses by throwing is tried as a correction, and nothing is thrown", () => {
        const t = tab();
        const tried: string[] = [];
        for (const name of ["pushState", "replaceState"] as const) {
            const real = t.win.history[name];
            t.win.history[name] = (...args) => (tried.push(name), real(...args));
        }
        t.rules.throws = true;
        expect(t.place.moved("/@tokens/")).toBe(false);
        expect(tried).toEqual(["pushState", "replaceState"]);
        expect(t.urls()).toEqual(["/"]);
    });
    it("that the browser drops without a word is tried as a correction", () => {
        const t = tab();
        const tried: string[] = [];
        for (const name of ["pushState", "replaceState"] as const) {
            const real = t.win.history[name];
            t.win.history[name] = (...args) => (tried.push(name), real(...args));
        }
        t.rules.drops = true;
        expect(t.place.moved("/@tokens/")).toBe(false);
        expect(tried).toEqual(["pushState", "replaceState"]);
    });
    it("that the browser refused altogether is owed: tried again until the browser takes it, as the entry it was", () => {
        const t = tab();
        t.rules.throws = true;
        t.place.moved("/@tokens/");
        t.pass(RETRY_MS);
        expect(t.urls()).toEqual(["/"]);
        t.rules.throws = false;
        t.pass(RETRY_MS - 1);
        expect(t.urls()).toEqual(["/"]);
        t.pass(1);
        expect(t.urls()).toEqual(["/", "/@tokens/"]);
        expect(t.at()).toBe(1);
    });
    it("nothing is owed for a refused move once the dock wrote the address again: the newer place wins, and no timer is left", () => {
        const t = tab();
        t.rules.throws = true;
        t.place.moved("/@tokens/");
        expect(t.pending()).toBe(1);
        t.rules.throws = false;
        t.place.moved("/@chat/");
        expect(t.pending()).toBe(0);
        t.pass(RETRY_MS * 3);
        expect(t.urls()).toEqual(["/", "/@chat/"]);
    });
});

describe("the timer that tries a refused write again", () => {
    const counted = (t: ReturnType<typeof tab>) => {
        const tried = { n: 0 };
        for (const name of ["pushState", "replaceState"] as const) {
            const real = t.win.history[name];
            t.win.history[name] = (...args) => (tried.n++, real(...args));
        }
        return tried;
    };
    it("is not there while nothing is owed: a write the browser takes sets none", () => {
        const t = tab();
        t.place.stepped(() => undefined);
        expect(t.pending()).toBe(0);
        t.place.moved("/@tokens/");
        expect(t.pending()).toBe(0);
        t.place.corrected("/@tokens/send");
        expect(t.pending()).toBe(0);
        t.place.followed("/@tokens/send?to=bob2", { load: "a.1", n: 1 }, true);
        expect(t.pending()).toBe(0);
        t.place.followed("/@tokens/send?to=carol3", { load: "a.1", n: 1 }, false);
        expect(t.pending()).toBe(0);
        t.place.back();
        expect(t.pending()).toBe(0);
    });
    it("is one timer while a write is refused, and is gone when the browser takes the write: nothing is tried after that", () => {
        const t = tab();
        const tried = counted(t);
        t.rules.throws = true;
        t.place.moved("/@tokens/");
        t.pass(RETRY_MS);
        t.pass(RETRY_MS);
        expect(t.pending()).toBe(1);
        t.rules.throws = false;
        t.pass(RETRY_MS);
        expect(t.urls()).toEqual(["/", "/@tokens/"]);
        expect(t.pending()).toBe(0);
        const then = tried.n;
        t.pass(RETRY_MS * 10);
        expect(tried.n).toBe(then);
    });
    it("is gone when the browser's Back or Forward came to another entry", () => {
        const t = tab("/@tokens/");
        t.place.stepped(() => undefined);
        t.place.moved("/@tokens/send");
        t.rules.throws = true;
        t.place.moved("/@chat/");
        expect(t.pending()).toBe(1);
        t.rules.throws = false;
        t.place.back();
        expect(t.pending()).toBe(0);
        t.pass(RETRY_MS * 3);
        expect(t.urls()).toEqual(["/@tokens/", "/@tokens/send"]);
        expect(t.place.here()).toBe("/@tokens/");
    });
    it("is bounded: a write the browser never takes is tried no more than the tries allow, and then nothing runs", () => {
        const t = tab();
        const tried = counted(t);
        t.rules.throws = true;
        t.place.corrected("/@tokens/");
        for (let n = 0; n < RETRIES + 20; n++) t.pass(RETRY_MS);
        expect(tried.n).toBe(1 + RETRIES);
        expect(t.pending()).toBe(0);
    });
});

describe("a correction of the same place", () => {
    it("takes the entry's address and adds none; the entry carries what it carried", () => {
        const t = tab();
        t.place.moved("/#settings/apps", { settingsList: true });
        t.place.corrected("/#settings/keys");
        expect(t.urls()).toEqual(["/", "/#settings/keys"]);
        expect(t.state()).toEqual({ settingsList: true });
        t.place.corrected("/#settings", null);
        expect(t.state()).toBe(null);
    });
    it("writes nothing where the address and what is carried are so already (a write that changes nothing counts with the browser)", () => {
        const t = tab("/@tokens/");
        let writes = 0;
        const real = t.win.history.replaceState;
        t.win.history.replaceState = (...args) => (writes++, real(...args));
        t.place.corrected("/@tokens/");
        t.place.corrected("/@tokens/", { load: "a.1", n: 0 });
        t.place.corrected("/@tokens/", { load: "a.1", n: 0 });
        expect(writes).toBe(1);
        t.place.corrected("/@tokens/", { load: "a.1", n: 1 });
        expect(writes).toBe(2);
    });
    it("that the browser refuses throws nothing, and is owed", () => {
        const t = tab();
        t.rules.throws = true;
        expect(() => t.place.corrected("/@tokens/")).not.toThrow();
        t.rules.throws = false;
        t.pass(RETRY_MS);
        expect(t.urls()).toEqual(["/@tokens/"]);
    });
});

describe("what an app's page says of its place", () => {
    it("a move is an entry, which carries what the dock gave; a place written again is none", () => {
        const t = tab("/@tokens/");
        t.place.followed("/@tokens/send", { load: "a.1", n: 1 }, true);
        expect(t.urls()).toEqual(["/@tokens/", "/@tokens/send"]);
        expect(t.state()).toEqual({ load: "a.1", n: 1 });
        t.place.followed("/@tokens/send?to=bob2", { load: "a.1", n: 1 }, false);
        expect(t.urls()).toEqual(["/@tokens/", "/@tokens/send?to=bob2"]);
    });
    it("a move to the address the tab is at is no new entry (a page told its place that pushes it): the entry takes what the page says it carries", () => {
        const t = tab("/@tokens/");
        t.place.followed("/@tokens/", { load: "a.1", n: 1 }, true);
        expect(t.urls()).toEqual(["/@tokens/"]);
        expect(t.state()).toEqual({ load: "a.1", n: 1 });
    });
    it("has a budget: a page that floods is written no more than that, and the dock's own move right after the flood is an entry at once", () => {
        const t = tab("/@tokens/");
        let writes = 0;
        for (const name of ["pushState", "replaceState"] as const) {
            const real = t.win.history[name];
            t.win.history[name] = (...args) => (writes++, real(...args));
        }
        for (let n = 0; n < 300; n++) t.place.followed(`/@tokens/flood/${n}`, { load: "a.1", n: n + 1 }, true);
        expect(writes).toBe(PAGE_WRITES);
        expect(t.place.here()).toBe(`/@tokens/flood/${PAGE_WRITES - 1}`);
        const entries = t.urls().length;
        expect(t.place.moved("/")).toBe(true);
        expect(t.place.here()).toBe("/");
        expect(t.urls().length).toBe(entries + 1);
        // (And nothing of the flood comes back over the place the person went to.)
        t.pass(WINDOW_MS * 2);
        expect(t.place.here()).toBe("/");
        expect(t.pending()).toBe(0);
    });
    it("a page over its budget loses only its own entries: the dock's corrections and moves are written all the same", () => {
        const t = tab("/@tokens/");
        for (let n = 0; n < 300; n++) t.place.followed(`/@tokens/flood/${n}`, null, true);
        t.place.corrected("/@tokens/as-served/");
        expect(t.place.here()).toBe("/@tokens/as-served/");
        expect(t.place.moved("/@chat/")).toBe(true);
        expect(t.place.moved("/#settings")).toBe(true);
        expect(t.urls().slice(-2)).toEqual(["/@chat/", "/#settings"]);
    });
    it("what was said beyond the budget is owed: the last of it is written, as a correction, when the budget allows", () => {
        const t = tab("/@tokens/");
        for (let n = 0; n < 300; n++) t.place.followed(`/@tokens/flood/${n}`, { load: "a.1", n: n + 1 }, true);
        const entries = t.urls().length;
        t.pass(WINDOW_MS - 1);
        expect(t.place.here()).toBe(`/@tokens/flood/${PAGE_WRITES - 1}`);
        t.pass(1);
        expect(t.place.here()).toBe("/@tokens/flood/299");
        expect(t.state()).toEqual({ load: "a.1", n: 300 });
        expect(t.urls().length).toBe(entries);
    });
    it("nothing is owed for a place the person left: by a move of the dock's, or by the browser's Back", () => {
        const moved = tab("/@tokens/");
        for (let n = 0; n < 300; n++) moved.place.followed(`/@tokens/flood/${n}`, null, true);
        moved.place.moved("/");
        moved.pass(WINDOW_MS);
        expect(moved.place.here()).toBe("/");

        const back = tab("/@tokens/");
        back.place.stepped(() => undefined);
        for (let n = 0; n < 300; n++) back.place.followed(`/@tokens/flood/${n}`, null, true);
        back.place.back();
        const there = back.place.here();
        back.pass(WINDOW_MS);
        expect(back.place.here()).toBe(there);
    });
    it("a place said again as it is uses nothing of the budget", () => {
        const t = tab("/@tokens/");
        t.place.corrected("/@tokens/", { load: "a.1", n: 0 });
        for (let n = 0; n < 300; n++) t.place.followed("/@tokens/", { load: "a.1", n: 0 }, false);
        for (let n = 0; n < PAGE_WRITES; n++) t.place.followed(`/@tokens/${n}`, { load: "a.1", n: n + 1 }, true);
        expect(t.urls().length).toBe(1 + PAGE_WRITES);
    });
    it("the budget is of the last thirty seconds: afterwards a page's move is an entry again", () => {
        const t = tab("/@tokens/");
        for (let n = 0; n < PAGE_WRITES; n++) t.place.followed(`/@tokens/${n}`, null, true);
        t.pass(WINDOW_MS);
        const entries = t.urls().length;
        t.place.followed("/@tokens/later", null, true);
        expect(t.urls().length).toBe(entries + 1);
    });
});

describe("the rest", () => {
    it("Back or Forward is told to whoever reads the address, and the whole tab leaves by `leave`", () => {
        const t = tab();
        let heard = 0;
        t.place.stepped(() => void heard++);
        t.place.moved("/@tokens/");
        t.place.back();
        expect(heard).toBe(1);
        t.place.leave("https://supervisor.net.test/sign-in.html");
        expect(t.left).toEqual(["https://supervisor.net.test/sign-in.html"]);
    });
});
