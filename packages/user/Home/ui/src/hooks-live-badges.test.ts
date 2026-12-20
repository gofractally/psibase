// THE APPS' BADGES THROUGH THE LIVE HOOKS (hooks-live.ts), under the keeper (badges.ts), with the Carrier played: that
// the hooks ask and hear through the dock's one door, the dock's OWN plugin for the chain's time and each app's for its
// badge; that while the time is not known no app is asked and nothing is shown; and that an event's record reaches
// whoever follows.
//
// The door is the dock's way to the plugins as the test answers it (carry.ts `ask`, `on`). What the supervisor says of
// the host behind a channel is said to the hooks as the page says it (`hostSaid`, `hostRuns`).
//
// EVERY TEST IS PLAYED TWICE: signed in under a name whose number reads back as the name, and under one whose number
// is a hash (Tokens e2e/names.mjs).
import { describe, expect, it } from "vitest";

import { hashedName, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { badges, keptMarks } from "./badges";
import { DOCK } from "./carry";
import type { Door } from "./hooks";
import { hooksLive } from "./hooks-live";

const T = 1_800_000_000;
const APPS = ["wallet1", "talk3"];
const SAYS = (): Record<string, unknown> => ({
    wallet1: { count: 3, notices: [{ id: 41, title: "title 41", text: "text 41", path: "/at/41", at: T - 20 }] },
    talk3: { count: 12, notices: [] },
});

/** THE CARRIER, PLAYED: each question waits until the test answers it; `tells` is a plugin's event, with the block the host says it is of and its record. */
const carrier = () => {
    const asked: string[] = [];
    const waiting: { app: string; answer(value: unknown): void }[] = [];
    const heard = new Map<string, ((block: number | undefined, record: unknown) => void)[]>();
    const nothing = () => () => undefined;
    const no = () => Promise.resolve({ ok: false, why: "no-answer" });
    const way = {
        ask: (app: string, method: string) =>
            new Promise((answer) => {
                asked.push(`${app} ${method}`);
                waiting.push({ app, answer });
            }),
        on: (app: string, event: string, handler: (block: number | undefined, record: unknown) => void) => void heard.set(`${app} ${event}`, [...(heard.get(`${app} ${event}`) ?? []), handler]),
        listen: () => undefined,
        live: nothing,
        backgroundHeard: nothing,
        backgroundAnswer: no,
        backgroundList: nothing,
        backgroundSet: no,
        signedHeard: nothing,
        signedAnswer: no,
        signedList: nothing,
        signedSet: no,
        signedMissed: () => new Promise(() => undefined),
        signedTold: no,
    } as unknown as Door;
    return {
        way,
        asked,
        /** Each question that waits is answered: the time by the dock's own plugin, its badge by an app's. */
        answerAll(time: unknown) {
            for (const one of waiting.splice(0)) one.answer(one.app === DOCK ? time : structuredClone(SAYS()[one.app]));
        },
        tells: (app: string, event: string, record: unknown) => (heard.get(`${app} ${event}`) ?? []).forEach((handler) => handler(7, record)),
    };
};
const settled = async () => {
    for (let n = 0; n < 8; n++) await Promise.resolve();
};
const storeOf = () => {
    const texts = new Map<string, string>();
    return { getItem: (key: string) => texts.get(key) ?? null, setItem: (key: string, value: string) => void texts.set(key, value) };
};

for (const [kind, draw] of [
    ["readable", readableName],
    ["hashed", hashedName],
] as const) {
    describe(`the apps' badges through the live hooks, signed in under a ${kind} name`, () => {
        const ME = draw("hlb");
        /** Home's page: its hooks on the played Carrier, `ME` signed in, the keeper following the apps; the dock's own host live, each app's host running as `ME`. */
        const page = () => {
            const played = carrier();
            const hooks = hooksLive(() => new Promise(() => undefined));
            hooks.connect(played.way);
            hooks.began(ME);
            const keeper = badges({ channel: hooks.badgeChannel, chainTime: hooks.chainTime, kept: keptMarks(storeOf(), "net.example"), origin: (app) => `https://${app}.net.example` });
            keeper.follow(ME, APPS);
            hooks.hostSaid(DOCK, "live", 3);
            for (const app of APPS) hooks.hostRuns(app, ME, false);
            return { ...played, hooks, keeper };
        };
        const shown = (keeper: ReturnType<typeof badges>) => [keeper.counts(), keeper.unseen(), keeper.rows().map((row) => `${row.app} ${row.id}`)];

        it("THE CHAIN'S TIME NOT KNOWN: the dock's own plugin is asked for it through the door, no app is asked for its badge, and there is no count, no number by the bell and no alert", async () => {
            const { asked, keeper, answerAll } = page();
            expect(asked).toEqual([`${DOCK} chain_time`]);
            answerAll(null);
            await settled();
            expect(asked).toEqual([`${DOCK} chain_time`]);
            expect(shown(keeper)).toEqual([{}, 0, []]);
            expect(keeper.known()).toBe(false);
        });
        it("KNOWN: each app the person added is asked for its badge through the door, once, and its count, the number by the bell and its alerts are shown", async () => {
            const { asked, keeper, answerAll } = page();
            answerAll(T);
            await settled();
            expect(asked.slice(1).sort()).toEqual(["talk3 badge", "wallet1 badge"]);
            answerAll(T);
            await settled();
            expect(shown(keeper)).toEqual([{ wallet1: 3, talk3: 12 }, 1, ["wallet1 41"]]);
            expect(keeper.known()).toBe(true);
        });
        it("a plugin's event reaches whoever follows it WITH ITS RECORD: the time by the dock's own, a badge by its app's", async () => {
            const { asked, keeper, answerAll, tells } = page();
            answerAll(null);
            await settled();
            tells(DOCK, "chain_time_changed", { time: T });
            answerAll(null);
            await settled();
            expect(keeper.known()).toBe(true);
            tells("talk3", "badge_changed", { badge: { count: 13, notices: [] } });
            expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 13 });
            expect(asked.length).toBe(3);
        });
    });
}
