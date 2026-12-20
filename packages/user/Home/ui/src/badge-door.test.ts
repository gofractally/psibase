// THE WAY TO THE APPS' BADGES, LIVE (badge-door.ts), under the keeper (badges.ts), with the dock's way to the plugins
// played. What is asked of which plugin and when; that NOTHING is asked of any app, and nothing shown, while the
// chain's time is not known; whose answers are taken; and what another session and another account do.
//
// `ask` and `hear` are the dock's question of a plugin and a plugin's event (carry.ts `ask`, `on`) as the test answers
// them; what the supervisor says of the host behind a channel is said to the door as the page says it (`hostRuns`,
// `hostState`); `head` is the one ordinary request of the node's head, as the test answers it. The reader and the
// follower are the pages' library's own (common-lib badge.ts), not played, and so are the clock (chain-time.ts) and
// the judgment of whether a host is connected (host-link.ts).
//
// EVERY TEST IS PLAYED TWICE: signed in under a name whose number reads back as the name, and under one whose number
// is a hash (Tokens e2e/names.mjs).
import { describe, expect, it } from "vitest";

import { hashedName, numberText, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { badgeDoor } from "./badge-door";
import { badges, keptMarks } from "./badges";
import type { Live } from "./hooks";

/** The dock's own app, as this test names it: nothing in the door knows a name. */
const DOCK = "dock5";
/** The chain's time when a test begins, in seconds. */
const T = 1_800_000_000;
const notice = (id: number, at: number) => ({ id, title: `title ${id}`, text: `text ${id}`, path: `/at/${id}`, at });
const APPS = ["wallet1", "talk3", "files7"];
/** What each app's plugin says its badge is; `files7` has no `badge` method. */
const SAYS = (): Record<string, unknown> => ({
    wallet1: { count: 3, notices: [notice(41, T - 20), notice(38, T - 7200)] },
    talk3: { count: 12, notices: [notice(9, T - 120)] },
});

/** THE DOCK'S WAY TO THE PLUGINS, PLAYED: each question waits until the test answers it; `tells` is a plugin's event with its record. */
const played = () => {
    const asked: string[] = [];
    const waiting: { app: string; method: string; answer(value: unknown): void; fail(why: string): void }[] = [];
    const heard = new Map<string, Set<(record: unknown) => void>>();
    const heads: { answer(value: unknown): void; fail(why: string): void }[] = [];
    return {
        ask: (app: string, method: string) =>
            new Promise<unknown>((answer, fail) => {
                asked.push(`${app} ${method}`);
                waiting.push({ app, method, answer, fail: (why) => fail(new Error(why)) });
            }),
        hear: (app: string, event: string, tell: (record: unknown) => void) => {
            const of = heard.get(`${app} ${event}`) ?? new Set();
            heard.set(`${app} ${event}`, of);
            of.add(tell);
            return () => void of.delete(tell);
        },
        /** THE NODE, PLAYED: each request of its head waits in `heads` until the test answers it (the head's time, in seconds). */
        head: () => new Promise<unknown>((answer, fail) => void heads.push({ answer, fail: (why) => fail(new Error(why)) })),
        heads,
        /** Every question, in order: "<app> <method>". */
        asked,
        /** The questions of `app` that wait for an answer, the oldest first. */
        open: (app: string) => waiting.filter((one) => one.app === app),
        /** Each question that waits is answered as its plugin would: the time by the dock's own, its badge by an app's (none: no such method). */
        answerAll(says: Record<string, unknown>, time: unknown) {
            for (const one of waiting.splice(0)) {
                if (one.app === DOCK) one.answer(time);
                else if (Object.hasOwn(says, one.app)) one.answer(structuredClone(says[one.app]));
                else one.fail(`${one.app} has no method ${one.method}`);
            }
        },
        tells: (app: string, event: string, record: unknown) => [...(heard.get(`${app} ${event}`) ?? [])].forEach((tell) => tell(record)),
        /** How many hear `app`'s `event` now. */
        hearing: (app: string, event: string) => heard.get(`${app} ${event}`)?.size ?? 0,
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
    describe(`the apps' badges, live, signed in under a ${kind} name`, () => {
        const ME = draw("blv");
        const OTHER = draw("oth");
        /**
         * Home's page with the door on played plugins: `who` signed in (null: nobody), the apps handed in. The dock's
         * own host says it is live, and each app's host says who it runs as, unless `quiet`.
         */
        const page = (who: string | null = ME, quiet = false) => {
            const plugins = played();
            const door = badgeDoor({ own: DOCK, ask: plugins.ask, hear: plugins.hear, head: plugins.head });
            door.began(who);
            const keeper = badges({ channel: door.badgeChannel, chainTime: door.chainTime, moment: door.moment, kept: keptMarks(storeOf(), "net.example"), origin: (app) => `https://${app}.net.example` });
            keeper.follow(who, who === null ? [] : APPS);
            /** Home's own host says it is live (`another`: as another session than before). */
            const live = (another = false) => door.hostRuns(DOCK, who ?? "", another, true);
            const runAs = (user: string, another = false) => {
                for (const app of APPS) door.hostRuns(app, user, another, true);
            };
            if (!quiet) {
                live();
                if (who !== null) runAs(who);
            }
            return { ...plugins, door, keeper, live, runAs };
        };
        /** A watch of the chain's time opened by the test itself, and every time it is handed. */
        const watched = (door: ReturnType<typeof badgeDoor>) => {
            const times: (number | undefined)[] = [];
            return { times, stop: door.chainTime((now: Live<number>) => void times.push(now.data)) };
        };
        /** What a person is shown: the counts, the number by the bell, and the rows. */
        const shown = (keeper: ReturnType<typeof badges>) => [keeper.counts(), keeper.unseen(), keeper.rows().map((row) => `${row.app} ${row.id} ${row.ago}`)];
        const NOTHING = [{}, 0, []];
        const ALL = [{ wallet1: 3, talk3: 12 }, 3, ["wallet1 41 now", "talk3 9 2m", "wallet1 38 2h"]];

        describe("while the chain's time is not known", () => {
            it("nobody signed in: nothing is asked of any plugin, the dock's own among them, though its host is live and somebody watches the time", async () => {
                const { asked, door, keeper, live } = page(null);
                watched(door);
                live(true);
                await settled();
                expect(asked).toEqual([]);
                expect(keeper.known()).toBe(false);
            });
            it("signed in, and Home's host has not said it is live, or says it is not: nothing is asked", async () => {
                const { asked, door } = page(ME, true);
                await settled();
                expect(asked).toEqual([]);
                door.hostRuns(DOCK, ME, false, false);
                await settled();
                expect(asked).toEqual([]);
            });
            it("Home's host says it is live: Home's own plugin is asked the time, once, and no app is asked for its badge", async () => {
                const { asked, live } = page();
                live();
                await settled();
                expect(asked).toEqual([`${DOCK} chain_time`]);
            });
            it("the plugin answers that it knows none: no app is asked, and nothing is shown: no count, no number by the bell, no row", async () => {
                const { asked, keeper, answerAll } = page();
                answerAll(SAYS(), null);
                await settled();
                expect(asked).toEqual([`${DOCK} chain_time`]);
                expect(shown(keeper)).toEqual(NOTHING);
                expect(keeper.known()).toBe(false);
            });
            it("a plugin with no such method: the same, and what an app says by its event meanwhile is heard by nobody", async () => {
                const { asked, keeper, open, tells } = page();
                open(DOCK)[0].fail(`${DOCK} has no method chain_time`);
                await settled();
                tells("wallet1", "badge_changed", { badge: { count: 5, notices: [] } });
                expect(asked).toEqual([`${DOCK} chain_time`]);
                expect(shown(keeper)).toEqual(NOTHING);
                expect(keeper.known()).toBe(false);
            });
            it("another app's host saying it is live asks nothing of Home's plugin", async () => {
                const { asked, door } = page(ME, true);
                door.hostRuns("wallet1", ME, false, true);
                await settled();
                expect(asked).toEqual([]);
            });
            it("nobody watches the time any more: the dock's next host is not asked, and its plugin's event is heard by nobody", async () => {
                const { asked, keeper, hearing, live } = page();
                expect(hearing(DOCK, "chain_time_changed")).toBe(1);
                // (The keeper lets go of its watch when nobody is followed for anybody; the door is not told who is signed in by that.)
                keeper.follow(null, []);
                live(true);
                await settled();
                expect(asked).toEqual([`${DOCK} chain_time`]);
                expect(hearing(DOCK, "chain_time_changed")).toBe(0);
            });
            it("one of two who watch the time stops: it is still wanted, and the dock's next host is asked", async () => {
                const { asked, door, hearing, live } = page();
                const mine = watched(door);
                mine.stop();
                expect(hearing(DOCK, "chain_time_changed")).toBe(1);
                live(true);
                await settled();
                expect(asked).toEqual([`${DOCK} chain_time`, `${DOCK} chain_time`]);
            });
            it("watched again after a while nobody did, of the same host: Home's plugin is asked again, once", async () => {
                const { asked, door, keeper } = page();
                keeper.follow(null, []);
                watched(door);
                watched(door);
                await settled();
                expect(asked).toEqual([`${DOCK} chain_time`, `${DOCK} chain_time`]);
            });
        });

        describe("once the chain's time is known", () => {
            it("by the plugin's answer: each app is asked for its badge once, and what they say is shown, how long ago by that time", async () => {
                const { asked, keeper, answerAll } = page();
                answerAll(SAYS(), T);
                await settled();
                expect(keeper.known()).toBe(true);
                expect(asked.slice(1).sort()).toEqual(APPS.map((app) => `${app} badge`).sort());
                answerAll(SAYS(), T);
                await settled();
                expect(shown(keeper)).toEqual(ALL);
                expect(asked.length).toBe(1 + APPS.length);
            });
            it("by the plugin's event, where its answer had none", async () => {
                const { keeper, answerAll, tells } = page();
                answerAll(SAYS(), null);
                await settled();
                tells(DOCK, "chain_time_changed", { time: T });
                answerAll(SAYS(), null);
                await settled();
                expect(shown(keeper)).toEqual(ALL);
            });
            it("each later time by the event makes every row older, and no plugin is asked again", async () => {
                const { asked, keeper, answerAll, tells } = page();
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                tells(DOCK, "chain_time_changed", { time: T + 3600 });
                expect(shown(keeper)[2]).toEqual(["wallet1 41 1h", "talk3 9 1h", "wallet1 38 3h"]);
                expect(asked.length).toBe(1 + APPS.length);
            });
            it("a watch opened once the time is known is handed it at once, and each later one; stopped, no more", async () => {
                const { door, answerAll, tells } = page();
                answerAll(SAYS(), T);
                await settled();
                const mine = watched(door);
                expect(mine.times).toEqual([T]);
                tells(DOCK, "chain_time_changed", { time: T + 1 });
                expect(mine.times).toEqual([T, T + 1]);
                mine.stop();
                tells(DOCK, "chain_time_changed", { time: T + 2 });
                expect(mine.times).toEqual([T, T + 1]);
            });
            it("an app that is followed no longer is heard no longer; the others still are", async () => {
                const { keeper, hearing, answerAll } = page();
                answerAll(SAYS(), T);
                await settled();
                expect(APPS.map((app) => hearing(app, "badge_changed"))).toEqual([1, 1, 1]);
                keeper.follow(ME, ["talk3"]);
                expect(APPS.map((app) => hearing(app, "badge_changed"))).toEqual([0, 1, 0]);
            });
            it("an app's event carries its whole new value to its follower: the count is another, and nothing is asked", async () => {
                const { asked, keeper, answerAll, tells } = page();
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                tells("talk3", "badge_changed", { badge: { count: 13, notices: [notice(10, T - 1), notice(9, T - 120)] } });
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 13 });
                expect(keeper.unseen()).toBe(4);
                // (Another app's event of the same name is that app's own.)
                tells("files7", "badge_changed", { badge: { count: 2, notices: [] } });
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 13, files7: 2 });
                expect(asked.length).toBe(1 + APPS.length);
            });
        });

        describe("whose answers are taken", () => {
            it("an app whose host has not said who it runs as: what its plugin answers is shown to nobody", async () => {
                const { keeper, door, answerAll } = page(ME, true);
                door.hostRuns(DOCK, ME, false, true);
                door.hostRuns("talk3", ME, false, true);
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                expect(keeper.counts()).toEqual({ talk3: 12 });
            });
            it("a host that runs as somebody else: its plugin's answer and its event are shown to nobody", async () => {
                const { keeper, door, answerAll, tells } = page();
                door.hostRuns("wallet1", OTHER, false, true);
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                tells("wallet1", "badge_changed", { badge: { count: 9, notices: [] } });
                expect(keeper.counts()).toEqual({ talk3: 12 });
            });
            it("a host that names the account in its other spelling runs as that account", async () => {
                const { keeper, runAs, answerAll } = page();
                runAs(numberText(ME));
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                expect(shown(keeper)).toEqual(ALL);
            });
        });

        describe("another session, another account", () => {
            it("AN APP'S HOST IS ANOTHER SESSION: its picture is emptied, and that app alone is asked once more", async () => {
                const { asked, keeper, door, answerAll } = page();
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                door.hostRuns("wallet1", ME, true, true);
                expect(keeper.counts()).toEqual({ talk3: 12 });
                expect(asked.slice(1 + APPS.length)).toEqual(["wallet1 badge"]);
                answerAll({ wallet1: { count: 1, notices: [] } }, T);
                await settled();
                expect(keeper.counts()).toEqual({ wallet1: 1, talk3: 12 });
            });
            it("the same session said again asks nobody", async () => {
                const { asked, live, runAs, answerAll } = page();
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                runAs(ME);
                live();
                await settled();
                expect(asked.length).toBe(1 + APPS.length);
            });
            it("Home's own host is another session: its plugin is asked the time once more, and what is shown stands", async () => {
                const { asked, keeper, live, answerAll } = page();
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                live(true);
                expect(asked.slice(1 + APPS.length)).toEqual([`${DOCK} chain_time`]);
                // (The new session's plugin knows no time yet: none is taken back.)
                answerAll(SAYS(), null);
                await settled();
                expect(shown(keeper)).toEqual(ALL);
            });
            it("ANOTHER ACCOUNT: its apps are asked once each, and shown once their hosts say they run as it; Home's plugin is asked the time when its next host is live", async () => {
                const { asked, keeper, door, live, runAs, answerAll } = page();
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                const before = asked.length;
                door.began(OTHER);
                keeper.follow(OTHER, APPS);
                // (The time is the chain's, not the account's: the apps are asked at once.)
                expect(asked.slice(before).sort()).toEqual(APPS.map((app) => `${app} badge`).sort());
                // (Though it is not said to be another session: the host of the account before is gone.)
                live();
                expect(asked.slice(before + APPS.length)).toEqual([`${DOCK} chain_time`]);
                runAs(OTHER);
                answerAll({ talk3: { count: 2, notices: [notice(70, T - 60)] } }, T);
                await settled();
                expect(shown(keeper)).toEqual([{ talk3: 2 }, 1, ["talk3 70 1m"]]);
            });
            it("signed out and in again: no channel runs as anybody until its next host says so, and what comes on it before is shown to nobody", async () => {
                const { keeper, door, answerAll } = page();
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                door.began(null);
                keeper.follow(null, []);
                door.began(ME);
                keeper.follow(ME, APPS);
                answerAll(SAYS(), T);
                await settled();
                expect(shown(keeper)).toEqual(NOTHING);
            });
            it("signed out: no plugin is asked anything from then on, though the time is still watched", async () => {
                const { asked, door, live, answerAll } = page();
                answerAll(SAYS(), T);
                await settled();
                answerAll(SAYS(), T);
                await settled();
                const before = asked.length;
                // (The keeper is not told yet: its watch of the time is still open.)
                door.began(null);
                live(true);
                await settled();
                expect(asked.length).toBe(before);
            });
        });

        describe("a node that tells the page of no block (it is at its limit, or the connection to it is lost)", () => {
            /** Home's own host says its state, as the Carrier hands it on: the state first, then who it runs as and whether it is live. */
            const says = (door: ReturnType<typeof badgeDoor>, status: string, session = 1) => {
                door.hostState(DOCK, status, session);
                door.hostRuns(DOCK, ME, false, status === "live");
            };
            /** Every item a watch of the chain's time is handed: its time, and whether it is followed. */
            const items = (door: ReturnType<typeof badgeDoor>) => {
                const handed: string[] = [];
                door.chainTime((now: Live<number>) => void handed.push(`${now.data} ${now.followed ? "followed" : "as of a moment"}`));
                return handed;
            };
            /** The page at a node that works: the time known, each app answered, Home's host live by its own word. */
            const working = async () => {
                const at = page();
                says(at.door, "live");
                at.answerAll(SAYS(), T);
                await settled();
                at.answerAll(SAYS(), T);
                await settled();
                return at;
            };
            /** How many times each plugin was asked: "<app> <method>" with its count. */
            const counted = (asked: readonly string[]) => Object.fromEntries([...new Set(asked)].map((one) => [one, asked.filter((other) => other === one).length]));
            const ONCE = { [`${DOCK} chain_time`]: 1, "wallet1 badge": 1, "talk3 badge": 1, "files7 badge": 1 };

            it("the time is handed as followed while Home's host is connected; lost, it is handed again as it is, as of a moment; connected again, followed", async () => {
                const { door } = await working();
                const handed = items(door);
                says(door, "stale");
                says(door, "starting");
                says(door, "live");
                expect(handed).toEqual([`${T} followed`, `${T} as of a moment`, `${T} followed`]);
            });
            it("a node at its limit says \"not live\": the same", async () => {
                const { door, keeper } = await working();
                const handed = items(door);
                says(door, "not live");
                expect(handed).toEqual([`${T} followed`, `${T} as of a moment`]);
                expect(keeper.notLive()).toBe(true);
            });
            it("a watch that was stopped is handed nothing when the time is followed no longer", async () => {
                const { door } = await working();
                const handed: string[] = [];
                const stop = door.chainTime((now: Live<number>) => void handed.push(`${now.data} ${now.followed ? "followed" : "as of a moment"}`));
                stop();
                says(door, "not live");
                expect(handed).toEqual([`${T} followed`]);
            });
            it("ANOTHER APP'S HOST says it is not connected: the chain's time is followed as before, and a moment requests nothing", async () => {
                const { door, keeper, heads } = await working();
                const handed = items(door);
                door.hostState("wallet1", "live", 1);
                door.hostState("wallet1", "not live", 1);
                keeper.moment();
                await settled();
                expect(handed).toEqual([`${T} followed`]);
                expect(keeper.notLive()).toBe(false);
                expect(heads.length).toBe(0);
            });
            it("Home's host could not start (it was never live and says it is stale): that is not a network that was lost, and nothing is requested", async () => {
                const { door, keeper, heads } = page(ME, true);
                door.hostState(DOCK, "starting", 1);
                door.hostState(DOCK, "stale", 1);
                keeper.moment();
                await settled();
                expect(heads.length).toBe(0);
                expect(keeper.known()).toBe(false);
            });
            it("CONNECTED: a moment requests nothing of the node and asks no app a second time", async () => {
                const { asked, keeper, heads } = await working();
                keeper.moment();
                keeper.opened();
                await settled();
                expect(heads.length).toBe(0);
                expect(counted(asked)).toEqual(ONCE);
            });
            it("THE PAGE'S START AT A NODE AT ITS LIMIT: the plugin says no time, the host says it is not live, the head is read by one request, and only then is each app asked, once; what they say is shown, as of a moment", async () => {
                const { asked, door, keeper, heads, answerAll } = page();
                says(door, "live");
                answerAll(SAYS(), null);
                await settled();
                says(door, "starting");
                says(door, "live");
                expect(heads.length).toBe(0);
                says(door, "not live");
                expect(heads.length).toBe(1);
                expect(asked.filter((one) => one.endsWith(" badge"))).toEqual([]);
                heads[0].answer(T);
                await settled();
                expect(asked.filter((one) => one.endsWith(" badge")).sort()).toEqual(["files7 badge", "talk3 badge", "wallet1 badge"]);
                answerAll(SAYS(), null);
                await settled();
                expect(shown(keeper)).toEqual(ALL);
                expect(keeper.notLive()).toBe(true);
                expect(heads.length).toBe(1);
            });
            it("NOT CONNECTED, AT A MOMENT: one request of the head, then each app is asked once more; what they say now is shown, counted from the head's time", async () => {
                const { asked, door, keeper, heads, answerAll } = await working();
                says(door, "not live");
                keeper.moment();
                expect(heads.length).toBe(1);
                await settled();
                expect(counted(asked)).toEqual(ONCE);
                heads[0].answer(T + 600);
                await settled();
                expect(counted(asked)).toEqual({ ...ONCE, "wallet1 badge": 2, "talk3 badge": 2, "files7 badge": 2 });
                answerAll({ ...SAYS(), talk3: { count: 13, notices: [notice(10, T + 540), notice(9, T - 120)] } }, null);
                await settled();
                expect(shown(keeper)).toEqual([{ wallet1: 3, talk3: 13 }, 4, ["talk3 10 1m", "wallet1 41 10m", "talk3 9 12m", "wallet1 38 2h"]]);
            });
            it("the request fails: no app is asked, and what is shown stays", async () => {
                const { asked, door, keeper, heads } = await working();
                says(door, "not live");
                keeper.moment();
                heads[0].fail("502");
                await settled();
                expect(counted(asked)).toEqual(ONCE);
                expect(shown(keeper)).toEqual(ALL);
            });
            it("NOBODY SIGNED IN: a moment requests nothing and asks nobody, though the host is not connected", async () => {
                const { asked, door, keeper, heads } = await working();
                says(door, "not live");
                door.began(null);
                keeper.follow(null, []);
                const before = asked.length;
                keeper.moment();
                keeper.opened();
                void door.moment();
                await settled();
                expect(heads.length).toBe(0);
                expect(asked.length).toBe(before);
            });
            it("CONNECTED AGAIN: the plugin is asked the time (the live road), a moment requests nothing, and no app is asked again for it", async () => {
                const { asked, door, keeper, heads, answerAll, tells } = await working();
                says(door, "not live");
                says(door, "starting");
                says(door, "live");
                expect(counted(asked)).toEqual({ ...ONCE, [`${DOCK} chain_time`]: 2 });
                answerAll(SAYS(), T);
                tells(DOCK, "chain_time_changed", { time: T + 3 });
                keeper.moment();
                keeper.opened();
                await settled();
                expect(heads.length).toBe(0);
                expect(counted(asked)).toEqual({ ...ONCE, [`${DOCK} chain_time`]: 2 });
                expect(keeper.notLive()).toBe(false);
            });
        });
    });
}
