// THE APPS' BADGES, FOLLOWED (badges.ts): who is asked and when, the count on each icon, the one list, which notices
// were not seen and what opening the list does, and whose all of it is. The apps' plugins and the chain are played
// here; the reader and the follower are the pages' library's own (common-lib badge.ts), not played.
//
// EVERY TEST IS PLAYED TWICE: signed in under a name whose number reads back as the name, and under one whose number
// is a hash (Tokens e2e/names.mjs draws each on purpose). An account's other spelling is its number's own text.
import { describe, expect, it } from "vitest";

import { hashedName, numberText, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { MARKS_KEY } from "./badge-core";
import { type BadgesDeps, badges, keptMarks } from "./badges";
import type { Live } from "./hooks";

/** The chain's time when a test begins, in seconds. */
const T = 1_800_000_000;
const DAY = 86400;
type SaidNotice = { id: number | string; title: string; text: string; path: string; at: number };
const notice = (id: number | string, at: number, more: Partial<SaidNotice> = {}): SaidNotice => ({ id, title: `title ${id}`, text: `text ${id}`, path: `/at/${id}`, at, ...more });

/** A device's store, as a page has one: text by name. `broken`: a browser that keeps nothing (every call throws). */
const storeOf = (broken = false) => {
    const texts = new Map<string, string>();
    const sound = () => {
        if (broken) throw new Error("this browser keeps nothing");
    };
    return { texts, getItem: (key: string) => (sound(), texts.get(key) ?? null), setItem: (key: string, value: string) => (sound(), void texts.set(key, value)) };
};

/**
 * THE APPS' PLUGINS AND THE CHAIN, PLAYED. `says`: what each app's plugin says its badge is for whoever its channel
 * runs as now (an app that is not there has no `badge` method). `user`: who the channels run as. `time`: the chain's
 * time as the page was told it (none: not told yet). `lost`: the node tells the page of no block (it is at its limit):
 * the time is handed as not followed, and a moment reads the node's head, each read waiting for the test.
 * `momentFails`: the page's way to a moment fails, whatever is asked of it.
 */
const world = (options: { user: string; says: Record<string, unknown>; time?: number; store?: ReturnType<typeof storeOf>; chain?: string; origin?: (app: string) => string; lost?: boolean; momentFails?: boolean }) => {
    let user = options.user;
    let says = new Map(Object.entries(options.says));
    let time = options.time;
    let lost = options.lost ?? false;
    /** The read of the head that is under way, and how to end it; and how many were made. */
    let reading: { read: Promise<boolean>; done(read: boolean): void } | undefined;
    let reads = 0;
    /** The apps' answers wait for the test's word (`slow`), each in `waiting`. */
    let slow = false;
    const waiting: (() => void)[] = [];
    const asked: string[] = [];
    const announced: string[] = [];
    const heard = new Map<string, Set<(args: unknown) => void>>();
    const sessions = new Set<() => void>();
    const watchers = new Set<(now: Live<number>) => void>();
    const store = options.store ?? storeOf();
    const deps: BadgesDeps = {
        channel: (app) => ({
            call: () => {
                asked.push(app);
                // (What the plugin says when it answers, not when it was asked.)
                const answer = () => (says.has(app) ? Promise.resolve(structuredClone(says.get(app))) : Promise.reject(new Error("no such method")));
                return slow ? new Promise<void>((go) => void waiting.push(go)).then(answer) : answer();
            },
            on: (_event, handler) => {
                const of = heard.get(app) ?? new Set();
                heard.set(app, of);
                of.add(handler);
                return () => void of.delete(handler);
            },
            state: () => ({ user }),
            onSession: (handler) => {
                sessions.add(handler);
                return () => void sessions.delete(handler);
            },
        }),
        chainTime: (onItem) => {
            watchers.add(onItem);
            if (time !== undefined) onItem({ pending: false, followed: !lost, data: time });
            return () => void watchers.delete(onItem);
        },
        // (As the page's hooks answer a moment: followed, nothing is read and the answer is no; not followed, one read at a time.)
        moment: () => {
            if (options.momentFails) return Promise.reject(new Error("no way to a moment"));
            if (!lost) return Promise.resolve(false);
            if (!reading) {
                reads++;
                let done!: (read: boolean) => void;
                const read = new Promise<boolean>((over) => (done = over));
                reading = { read, done };
            }
            return reading.read;
        },
        kept: keptMarks(store, options.chain ?? "chain-a"),
        origin: options.origin ?? ((app) => `https://${app}.example.org`),
        announce: (app, notices) => void announced.push(`${app} ${notices.map((one) => one.id).join(",")}`),
    };
    return {
        deps,
        store,
        /** Each `badge` that was asked: of which app, in order. */
        asked,
        /** Each time notices were handed on to be announced: the app, and their ids, newest first. */
        announced,
        /** The app's plugin says another value (its `badge_changed`, the whole new value). */
        say(app: string, value: unknown) {
            says.set(app, value);
            for (const hear of [...(heard.get(app) ?? [])]) hear({ badge: structuredClone(value) });
        },
        /** A block at `seconds`: whoever watches the chain's time is told. */
        block(seconds: number) {
            time = seconds;
            for (const tell of [...watchers]) tell({ pending: false, followed: true, data: seconds });
        },
        /** Whoever watches the chain's time is handed `item`, whatever it is. */
        hand(item: unknown) {
            for (const tell of [...watchers]) tell(item as Live<number>);
        },
        /** THE NODE TELLS THE PAGE OF NO BLOCK from here on: whoever watches the time is handed it as it is, not followed. */
        lose() {
            lost = true;
            if (time !== undefined) for (const tell of [...watchers]) tell({ pending: false, followed: false, data: time });
        },
        /** It does again: the time is handed as followed. */
        back() {
            lost = false;
            if (time !== undefined) for (const tell of [...watchers]) tell({ pending: false, followed: true, data: time });
        },
        /** The read of the head that is under way comes back with `seconds`: whoever watches is handed it if it is later, then the moment is answered. */
        read(seconds: number) {
            if (time === undefined || seconds > time) {
                time = seconds;
                for (const tell of [...watchers]) tell({ pending: false, followed: !lost, data: seconds });
            }
            const over = reading;
            reading = undefined;
            over?.done(lost);
        },
        /** That read fails: nothing is handed, and the moment is answered no. */
        readFails() {
            const over = reading;
            reading = undefined;
            over?.done(false);
        },
        /** How many reads of the head were made. */
        reads: () => reads,
        /** An app's plugin holds another value, and says no event of it (it answers it when it is asked). */
        holds(app: string, value: unknown) {
            says.set(app, value);
        },
        /** From here on the apps' answers wait (`on`); and those that wait are given. */
        slow(on: boolean) {
            slow = on;
        },
        release() {
            for (const go of waiting.splice(0)) go();
        },
        /** The channels run as another account from here on, whose plugins say `now`; the sessions of before are over. */
        runAs(account: string, now: Record<string, unknown>) {
            user = account;
            says = new Map(Object.entries(now));
            for (const over of [...sessions]) over();
        },
        /** How many listen for `app`'s event now; and how many watch the chain's time. */
        listeners: (app: string) => heard.get(app)?.size ?? 0,
        watchers: () => watchers.size,
    };
};
/** Every answer that was on its way has come. */
const settled = async () => {
    for (let n = 0; n < 6; n++) await Promise.resolve();
};

/** What a person's apps say at the start: three wait in the wallet (two told of), one talk beyond what a page's number holds, files with nothing, letters past what an icon writes; `post8` has no badge. */
const SAYS = (): Record<string, unknown> => ({
    wallet1: { count: 3, notices: [notice(41, T - 20, { title: "12.00 USD from carol3", text: "Waiting for you to accept", path: "/pending/41" }), notice(38, T - 3 * DAY - 7200)] },
    talk3: { count: 12, notices: [notice("9007199254740993", T - 120)] },
    files7: { count: 0, notices: [] },
    letters2: { count: 1203, notices: [notice(7, T - 3600)] },
});
const APPS = ["wallet1", "talk3", "files7", "letters2", "post8"];
const listed = (keeper: ReturnType<typeof badges>) => keeper.rows().map((row) => `${row.app} ${row.id} ${row.ago}`);
const AT_START = ["wallet1 41 now", "talk3 9007199254740993 2m", "letters2 7 1h", "wallet1 38 3d"];
/** What the device keeps for `account` on `chain`, as it is kept. */
const keptFor = (store: ReturnType<typeof storeOf>, account: string, chain = "chain-a") => JSON.parse(store.texts.get(MARKS_KEY) ?? "{}")?.[chain]?.[String(accountNumber(account))];

for (const [kind, draw] of [
    ["readable", readableName],
    ["hashed", hashedName],
] as const) {
    describe(`signed in under a ${kind} name`, () => {
        const ME = draw("bdg");
        const OTHER = draw("oth");
        /** The same account, as its number reads back (the name itself where it is readable). */
        const ME_AGAIN = numberText(ME);
        const begun = async (options: Partial<Parameters<typeof world>[0]> = {}) => {
            const w = world({ user: ME, says: SAYS(), time: T, ...options });
            const keeper = badges(w.deps);
            keeper.follow(ME, APPS);
            await settled();
            return { w, keeper };
        };

        describe("who is asked, and the count on each icon", () => {
            it("each app handed in is asked once, as it is first followed", async () => {
                const { w } = await begun();
                expect([...w.asked].sort()).toEqual([...APPS].sort());
            });
            it("the count is the app's own number; an app that says none, or has no badge, has no count", async () => {
                const { keeper } = await begun();
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 12, letters2: 1203 });
            });
            it("a count is another when its app says another value, and nothing is asked a second time", async () => {
                const { w, keeper } = await begun();
                w.say("files7", { count: 5, notices: [] });
                w.say("wallet1", { count: 0, notices: [] });
                w.block(T + 60);
                keeper.opened();
                keeper.closed();
                keeper.follow(ME, APPS);
                await settled();
                expect(keeper.counts()).toEqual({ talk3: 12, files7: 5, letters2: 1203 });
                expect(w.asked.length).toBe(APPS.length);
            });
            it("AN APP THAT IS HANDED IN NO LONGER IS FOLLOWED NO LONGER: its count and its notices go, and what it says later is not heard", async () => {
                const { w, keeper } = await begun();
                keeper.follow(ME, ["wallet1", "files7"]);
                expect(keeper.counts()).toEqual({ wallet1: 3 });
                expect(listed(keeper)).toEqual(["wallet1 41 now", "wallet1 38 3d"]);
                expect([w.listeners("talk3"), w.listeners("letters2"), w.listeners("wallet1")]).toEqual([0, 0, 1]);
                w.say("talk3", { count: 40, notices: [] });
                expect(keeper.counts()).toEqual({ wallet1: 3 });
            });
            it("an app that is handed in later is asked then, and the others are not asked again", async () => {
                const w = world({ user: ME, says: SAYS(), time: T });
                const keeper = badges(w.deps);
                keeper.follow(ME, ["wallet1"]);
                await settled();
                keeper.follow(ME, ["wallet1", "talk3"]);
                await settled();
                expect(w.asked).toEqual(["wallet1", "talk3"]);
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 12 });
            });
            it("a value that is not the form is no badge: no count, no notice, and which member it was is said for whoever builds the app", async () => {
                const { keeper } = await begun({ says: { ...SAYS(), board5: { count: 5, notices: [notice(3, T - 60, { path: "https://elsewhere.example/t/3" })] } } });
                keeper.follow(ME, [...APPS, "board5"]);
                await settled();
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 12, letters2: 1203 });
                expect(listed(keeper)).toEqual(AT_START);
                expect(keeper.refused()).toEqual({ board5: "path" });
            });
        });

        describe("the one list, and how long ago", () => {
            it("every followed app's notices are one list, the newest first by its time, each with how long ago by the chain's time", async () => {
                const { keeper } = await begun();
                expect(listed(keeper)).toEqual(AT_START);
            });
            it("a row carries the app's own two lines as they were said", async () => {
                const { keeper } = await begun();
                expect(keeper.rows()[0]).toEqual({ app: "wallet1", id: "41", title: "12.00 USD from carol3", text: "Waiting for you to accept", ago: "now", fresh: false });
            });
            it("HOW LONG AGO IS BY THE CHAIN'S TIME: a later block makes every row older, and no app is asked", async () => {
                const { w, keeper } = await begun();
                w.block(T + 600);
                expect(listed(keeper)).toEqual(["wallet1 41 10m", "talk3 9007199254740993 12m", "letters2 7 1h", "wallet1 38 3d"]);
                expect(w.asked.length).toBe(APPS.length);
            });
            it("the chain's time never goes back: an earlier one, or the same, changes nothing and nobody is told to draw", async () => {
                const { w, keeper } = await begun();
                let draws = 0;
                keeper.subscribe(() => draws++);
                w.block(T - 100);
                w.block(T);
                expect(listed(keeper)).toEqual(AT_START);
                expect(draws).toBe(0);
            });
            it("what the time's watch hands that is no time (it waits; what it holds is no number) is nothing: no time is known by it, nobody is asked, and nobody is told to draw", async () => {
                const { w, keeper } = await begun({ time: undefined });
                let draws = 0;
                keeper.subscribe(() => draws++);
                w.hand({ pending: true });
                w.hand({ pending: false, followed: true, data: Number.NaN });
                w.hand({ pending: false, followed: true, data: String(T) });
                await settled();
                expect(keeper.known()).toBe(false);
                expect(w.asked).toEqual([]);
                expect(draws).toBe(0);
            });
            it("A NOTICE STAMPED LATER THAN THE CHAIN'S TIME IS HELD BACK: not listed, its app's count standing, until a block has reached it", async () => {
                const { w, keeper } = await begun({ says: { ...SAYS(), trade4: { count: 1, notices: [notice(9, T + 600)] } } });
                keeper.follow(ME, [...APPS, "trade4"]);
                await settled();
                expect(keeper.counts().trade4).toBe(1);
                expect(listed(keeper)).toEqual(AT_START);
                let draws = 0;
                keeper.subscribe(() => draws++);
                w.block(T + 599);
                expect(listed(keeper).filter((row) => row.startsWith("trade4"))).toEqual([]);
                // (A block that reveals nothing has nobody draw; the one that reveals the notice has.)
                expect(draws).toBe(0);
                w.block(T + 600);
                expect(listed(keeper)[0]).toBe("trade4 9 now");
                expect(draws).toBe(1);
                expect(w.asked.filter((app) => app === "trade4")).toEqual(["trade4"]);
            });
            it("A LIST THAT STANDS OPEN GOES ON SAYING HOW LONG AGO BY ITSELF: a block by which a notice in it says another age has whoever draws told, once; a block by which none does tells nobody; no app is asked", async () => {
                // (An app with two notices, of which the older one alone turns at a block: ten seconds and a hundred old.)
                const { w, keeper } = await begun({ says: { ...SAYS(), clock5: { count: 2, notices: [notice(5, T - 10), notice(4, T - 100)] } } });
                keeper.follow(ME, [...APPS, "clock5"]);
                await settled();
                keeper.opened();
                const asked = w.asked.length;
                let draws = 0;
                keeper.subscribe(() => draws++);
                const ages = () => Object.fromEntries(keeper.rows().map((row) => [`${row.app} ${row.id}`, row.ago]));
                expect(ages()).toMatchObject({ "wallet1 41": "now", "clock5 5": "now", "clock5 4": "1m", "talk3 9007199254740993": "2m" });
                // (Nineteen seconds on: nothing says another age.)
                w.block(T + 19);
                expect(draws).toBe(0);
                // (Twenty: the older notice of the two is two minutes old, and it alone turns.)
                w.block(T + 20);
                expect(ages()).toMatchObject({ "wallet1 41": "now", "clock5 5": "now", "clock5 4": "2m", "talk3 9007199254740993": "2m" });
                expect(draws).toBe(1);
                w.block(T + 39);
                expect(draws).toBe(1);
                // (Forty: the first app's notice is a minute old.)
                w.block(T + 40);
                expect(ages()).toMatchObject({ "wallet1 41": "1m", "clock5 5": "now" });
                expect(draws).toBe(2);
                // (Sixty: another app's turns, and the newer of the two.)
                w.block(T + 60);
                expect(ages()).toMatchObject({ "talk3 9007199254740993": "3m", "clock5 5": "1m" });
                expect(draws).toBe(3);
                expect(w.asked.length).toBe(asked);
            });
            it("the list put away: a block by which a notice says another age tells nobody, and the list says the ages of then when it is opened", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                keeper.closed();
                let draws = 0;
                keeper.subscribe(() => draws++);
                w.block(T + 600);
                expect(draws).toBe(0);
                keeper.opened();
                expect(listed(keeper)).toEqual(["wallet1 41 10m", "talk3 9007199254740993 12m", "letters2 7 1h", "wallet1 38 3d"]);
            });
            it("a block that both reveals a notice held back and makes a row of the open list older has whoever draws told once, not twice", async () => {
                const { w, keeper } = await begun({ says: { ...SAYS(), trade4: { count: 1, notices: [notice(9, T + 600)] } } });
                keeper.follow(ME, [...APPS, "trade4"]);
                await settled();
                keeper.opened();
                let draws = 0;
                keeper.subscribe(() => draws++);
                w.block(T + 600);
                expect(listed(keeper).slice(0, 2)).toEqual(["trade4 9 now", "wallet1 41 10m"]);
                expect(draws).toBe(1);
            });
            it("UNTIL THE CHAIN'S TIME IS TOLD NOBODY IS FOLLOWED: no app is asked or listened to, and nothing is shown, not even a count that has no notices", async () => {
                const { w, keeper } = await begun({ time: undefined, says: { ...SAYS(), meter6: { count: 2, notices: [] } } });
                keeper.follow(ME, [...APPS, "meter6"]);
                await settled();
                expect(w.asked).toEqual([]);
                expect([...APPS, "meter6"].map((app) => w.listeners(app))).toEqual([0, 0, 0, 0, 0, 0]);
                expect(keeper.counts()).toEqual({});
                expect(listed(keeper)).toEqual([]);
                expect(keeper.unseen()).toBe(0);
            });
            it("once the time is told every app handed in is asked, once, and all of it is shown; whoever draws is told", async () => {
                const { w, keeper } = await begun({ time: undefined, says: { ...SAYS(), meter6: { count: 2, notices: [] } } });
                keeper.follow(ME, [...APPS, "meter6"]);
                let draws = 0;
                keeper.subscribe(() => void draws++);
                w.block(T);
                expect(draws).toBe(1);
                await settled();
                expect([...w.asked].sort()).toEqual([...APPS, "meter6"].sort());
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 12, letters2: 1203, meter6: 2 });
                expect(listed(keeper)).toEqual(AT_START);
                expect(keeper.unseen()).toBe(4);
                // (And a later block asks nobody again.)
                w.block(T + 1);
                await settled();
                expect(w.asked.length).toBe(APPS.length + 1);
            });
            it("the apps followed once the time is told are the ones handed in last, not those of before", async () => {
                const { w, keeper } = await begun({ time: undefined });
                keeper.follow(ME, ["wallet1", "talk3"]);
                keeper.follow(ME, ["talk3", "letters2"]);
                w.block(T);
                await settled();
                expect([...w.asked].sort()).toEqual(["letters2", "talk3"]);
                expect(keeper.counts()).toEqual({ talk3: 12, letters2: 1203 });
            });
            it("signed out before the time was told: nobody is followed when a time comes, and nobody watches for it", async () => {
                const { w, keeper } = await begun({ time: undefined });
                keeper.follow(null, []);
                expect(w.watchers()).toBe(0);
                w.block(T);
                await settled();
                expect(w.asked).toEqual([]);
                expect(keeper.counts()).toEqual({});
            });
            it("THE BADGES CAN BE SHOWN once somebody is signed in and the time is told, and not before", async () => {
                const waiting = await begun({ time: undefined });
                expect(waiting.keeper.known()).toBe(false);
                waiting.w.block(T);
                expect(waiting.keeper.known()).toBe(true);
                waiting.keeper.follow(null, []);
                expect(waiting.keeper.known()).toBe(false);
                // (The time is the chain's: the next account's apps are followed at once.)
                waiting.keeper.follow(OTHER, APPS);
                expect(waiting.keeper.known()).toBe(true);
                const nobody = world({ user: ME, says: SAYS(), time: T });
                expect(badges(nobody.deps).known()).toBe(false);
            });
            it("whoever draws is told when the time is first told, also where no app is followed: the bell is there from then on", async () => {
                const w = world({ user: ME, says: SAYS() });
                const keeper = badges(w.deps);
                keeper.follow(ME, []);
                let draws = 0;
                keeper.subscribe(() => void draws++);
                w.block(T);
                expect([draws, keeper.known()]).toEqual([1, true]);
            });
            it("A ROW LEAVES WHEN ITS APP STOPS SAYING IT, and by nothing else", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                keeper.closed();
                expect(listed(keeper)).toEqual(AT_START);
                w.say("wallet1", { count: 2, notices: [notice(38, T - 3 * DAY - 7200)] });
                expect(listed(keeper)).toEqual(["talk3 9007199254740993 2m", "letters2 7 1h", "wallet1 38 3d"]);
            });
        });

        describe("not seen, and opening the list", () => {
            it("on a device that kept nothing, every notice listed is not seen", async () => {
                const { keeper } = await begun();
                expect(keeper.unseen()).toBe(4);
            });
            it("OPENING THE LIST IS SEEING: none is left not seen, and what was not seen until then is drawn as new while the list stays open", async () => {
                const { keeper } = await begun();
                keeper.opened();
                expect(keeper.unseen()).toBe(0);
                expect(keeper.rows().map((row) => row.fresh)).toEqual([true, true, true, true]);
            });
            it("put away and opened again, nothing is drawn as new; one that came meanwhile is, and it alone", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                keeper.closed();
                expect(keeper.rows().map((row) => row.fresh)).toEqual([false, false, false, false]);
                w.say("letters2", { count: 1204, notices: [notice(8, T - 5), notice(7, T - 3600)] });
                expect(keeper.unseen()).toBe(1);
                keeper.opened();
                expect(keeper.rows().filter((row) => row.fresh).map((row) => `${row.app} ${row.id}`)).toEqual(["letters2 8"]);
                expect(keeper.unseen()).toBe(0);
            });
            it("a notice that comes while the list is open is seen as it comes, and drawn as new", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                keeper.closed();
                keeper.opened();
                w.say("wallet1", { count: 4, notices: [notice(42, T - 1), notice(41, T - 20), notice(38, T - 3 * DAY - 7200)] });
                expect(keeper.unseen()).toBe(0);
                expect(keeper.rows().filter((row) => row.fresh).map((row) => `${row.app} ${row.id}`)).toEqual(["wallet1 42"]);
                keeper.closed();
                expect(keeper.unseen()).toBe(0);
            });
            it("each app has its own mark: a later notice of one app is not seen, and no other app's is un-seen by it", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                keeper.closed();
                w.say("wallet1", { count: 4, notices: [notice(42, T - 1), notice(41, T - 20), notice(38, T - 3 * DAY - 7200)] });
                w.say("letters2", { count: 1203, notices: [notice(7, T - 3600)] });
                expect(keeper.unseen()).toBe(1);
            });
            it("WHAT WAS SEEN STAYS SEEN WHEN THE PAGE IS LOADED AGAIN: the device keeps, for each app, the newest notice that was listed", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                expect(keptFor(w.store, ME)).toMatchObject({ wallet1: { seen: "41" }, talk3: { seen: "9007199254740993" }, letters2: { seen: "7" } });
                const later = await begun({ store: w.store, says: { ...SAYS(), letters2: { count: 1204, notices: [notice(8, T - 5), notice(7, T - 3600)] } } });
                expect(later.keeper.unseen()).toBe(1);
                expect(later.keeper.rows().map((row) => row.fresh)).toEqual([false, false, false, false, false]);
            });
            it("a mark is held exactly where a page's number would not hold it", async () => {
                const says = { talk3: { count: 2, notices: [notice("9007199254740993", T - 120), notice("9007199254740992", T - 130)] } };
                const { w, keeper } = await begun({ says });
                keeper.opened();
                const later = await begun({ store: w.store, says });
                expect(later.keeper.unseen()).toBe(0);
                later.w.say("talk3", { count: 3, notices: [notice("9007199254740994", T - 1), ...says.talk3.notices] });
                expect(later.keeper.unseen()).toBe(1);
            });
            it("how far each app was shown is kept too: the newest notice read, and below every id where there was none", async () => {
                const { w } = await begun();
                expect(keptFor(w.store, ME)).toEqual({ wallet1: { shown: "41" }, talk3: { shown: "9007199254740993" }, files7: { shown: "-1" }, letters2: { shown: "7" } });
            });
            it("an app that is followed again after it was not keeps what was seen of it", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                keeper.closed();
                keeper.follow(ME, ["wallet1"]);
                keeper.follow(ME, APPS);
                await settled();
                expect(keeper.unseen()).toBe(0);
                expect(w.asked.filter((app) => app === "talk3").length).toBe(2);
            });
            it("in a browser that keeps nothing, what was seen is seen for as long as the page is", async () => {
                const { keeper } = await begun({ store: storeOf(true) });
                expect(keeper.unseen()).toBe(4);
                keeper.opened();
                keeper.closed();
                expect(keeper.unseen()).toBe(0);
            });
        });

        describe("whose it is", () => {
            it("NOBODY SIGNED IN: no app is asked, nothing is listened for, and the chain's time is not watched", async () => {
                const w = world({ user: ME, says: SAYS(), time: T });
                const keeper = badges(w.deps);
                keeper.follow(null, APPS);
                await settled();
                expect(w.asked).toEqual([]);
                expect([w.listeners("wallet1"), w.watchers()]).toEqual([0, 0]);
            });
            it("signed out: every picture is gone at once, and nothing is followed any more", async () => {
                const { w, keeper } = await begun();
                keeper.follow(null, APPS);
                expect([keeper.counts(), keeper.rows(), keeper.unseen()]).toEqual([{}, [], 0]);
                expect([w.listeners("wallet1"), w.listeners("talk3"), w.watchers()]).toEqual([0, 0, 0]);
                w.say("wallet1", { count: 9, notices: [] });
                expect(keeper.counts()).toEqual({});
            });
            it("ANOTHER ACCOUNT: nothing of the first is shown from the moment it is another, then the other's own; each app is asked once more", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                keeper.closed();
                w.runAs(OTHER, { wallet1: { count: 1, notices: [notice(5, T - 30)] } });
                keeper.follow(OTHER, APPS);
                expect([keeper.counts(), keeper.rows(), keeper.unseen()]).toEqual([{}, [], 0]);
                await settled();
                expect(keeper.counts()).toEqual({ wallet1: 1 });
                expect(listed(keeper)).toEqual(["wallet1 5 now"]);
                // (Nothing the first account saw is seen by the other: a notice below the first's mark is not seen.)
                expect(keeper.unseen()).toBe(1);
                expect(w.asked.length).toBe(2 * APPS.length);
                expect(APPS.map((app) => w.listeners(app))).toEqual([1, 1, 1, 1, 1]);
            });
            it("the list was open when the account became another: nothing of the next account is seen by that, or drawn as new", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                w.runAs(OTHER, { wallet1: { count: 1, notices: [notice(41, T - 30)] } });
                keeper.follow(OTHER, APPS);
                await settled();
                expect(keeper.unseen()).toBe(1);
                expect(keeper.rows().map((row) => row.fresh)).toEqual([false]);
            });
            it("and back to the first: what it had seen is still seen, and the other's marks are the other's", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                keeper.closed();
                w.runAs(OTHER, { wallet1: { count: 1, notices: [notice(50, T - 30)] } });
                keeper.follow(OTHER, APPS);
                await settled();
                keeper.opened();
                keeper.closed();
                w.runAs(ME, SAYS());
                keeper.follow(ME, APPS);
                await settled();
                expect(listed(keeper)).toEqual(AT_START);
                expect(keeper.unseen()).toBe(0);
                expect(keptFor(w.store, OTHER)).toMatchObject({ wallet1: { seen: "50" } });
                expect(keptFor(w.store, ME)).toMatchObject({ wallet1: { seen: "41" } });
            });
            it("THE SAME ACCOUNT IN ITS OTHER SPELLING IS THE SAME ACCOUNT: nothing is stopped, asked again or drawn again", async () => {
                const { w, keeper } = await begun();
                let draws = 0;
                keeper.subscribe(() => draws++);
                keeper.follow(ME_AGAIN, APPS);
                await settled();
                expect(w.asked.length).toBe(APPS.length);
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 12, letters2: 1203 });
                expect(draws).toBe(0);
            });
            it("a channel that names the account in its other spelling runs as that account: its values are taken", async () => {
                const { keeper } = await begun({ user: ME_AGAIN });
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 12, letters2: 1203 });
                expect(listed(keeper)).toEqual(AT_START);
            });
            it("NEVER ANOTHER ACCOUNT'S: what a channel that runs as somebody else answers or says is shown to nobody", async () => {
                const { w, keeper } = await begun({ user: OTHER });
                expect([keeper.counts(), keeper.rows()]).toEqual([{}, []]);
                w.say("wallet1", { count: 8, notices: [notice(60, T - 1)] });
                expect([keeper.counts(), keeper.rows()]).toEqual([{}, []]);
            });
            it("what was seen is kept under the account's NUMBER: seen under one spelling, it is seen under the other; and is nobody else's", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                expect(Object.keys(JSON.parse(w.store.texts.get(MARKS_KEY) ?? "{}")["chain-a"])).toEqual([String(accountNumber(ME))]);
                const again = world({ user: ME_AGAIN, says: SAYS(), time: T, store: w.store });
                const other = badges(again.deps);
                other.follow(ME_AGAIN, APPS);
                await settled();
                expect(other.unseen()).toBe(0);
                const else1 = world({ user: OTHER, says: SAYS(), time: T, store: w.store });
                const theirs = badges(else1.deps);
                theirs.follow(OTHER, APPS);
                await settled();
                expect(theirs.unseen()).toBe(4);
            });
            it("and for ONE CHAIN: on another chain the same account has seen nothing", async () => {
                const { w, keeper } = await begun();
                keeper.opened();
                const there = await begun({ store: w.store, chain: "chain-b" });
                expect(there.keeper.unseen()).toBe(4);
                expect((await begun({ store: w.store })).keeper.unseen()).toBe(0);
            });
        });

        describe("what a press on a row opens", () => {
            it("the notice's place inside its app's own address", async () => {
                const { keeper } = await begun({ says: { ...SAYS(), files7: { count: 1, notices: [notice(2, T - 9, { path: "" })] } } });
                expect(keeper.place("wallet1", "41")).toBe("https://wallet1.example.org/pending/41");
                expect(keeper.place("talk3", "9007199254740993")).toBe("https://talk3.example.org/at/9007199254740993");
                // (No path: the app's front.)
                expect(keeper.place("files7", "2")).toBe("https://files7.example.org/");
            });
            it("nothing for a notice its app says no longer, for another app's notice, or for an app that is not followed", async () => {
                const { w, keeper } = await begun();
                w.say("wallet1", { count: 2, notices: [notice(38, T - 3 * DAY - 7200)] });
                expect([keeper.place("wallet1", "41"), keeper.place("talk3", "38"), keeper.place("nobody9", "1"), keeper.place("wallet1", "")]).toEqual([null, null, null, null]);
            });
            it("nothing where the app has no address the place could be inside", async () => {
                const { keeper } = await begun({ origin: () => "" });
                expect(keeper.place("wallet1", "41")).toBeNull();
            });
        });

        describe("whoever draws", () => {
            it("is told when an app's value comes, when the list is opened and put away, and when who is followed changes; and no more once it stops", async () => {
                const w = world({ user: ME, says: SAYS(), time: T });
                const keeper = badges(w.deps);
                let draws = 0;
                const stop = keeper.subscribe(() => draws++);
                const drawn = () => {
                    const was = draws;
                    draws = 0;
                    return was > 0;
                };
                keeper.follow(ME, APPS);
                expect(drawn()).toBe(true);
                await settled();
                expect(drawn()).toBe(true);
                w.say("files7", { count: 1, notices: [] });
                expect(drawn()).toBe(true);
                keeper.opened();
                expect(drawn()).toBe(true);
                keeper.closed();
                expect(drawn()).toBe(true);
                keeper.follow(ME, ["wallet1"]);
                expect(drawn()).toBe(true);
                keeper.follow(null, []);
                expect(drawn()).toBe(true);
                stop();
                keeper.follow(ME, APPS);
                await settled();
                expect(drawn()).toBe(false);
            });
            it("is told once when somebody is first followed, also where the chain's time is told as its watch is opened", () => {
                const w = world({ user: ME, says: SAYS(), time: T });
                const keeper = badges(w.deps);
                let draws = 0;
                keeper.subscribe(() => void draws++);
                keeper.follow(ME, APPS);
                expect(draws).toBe(1);
            });
            it("is told when an app says the same count with other words, another time, or one notice more; and not for a notice's place alone, which is not drawn", async () => {
                const { w, keeper } = await begun();
                let draws = 0;
                keeper.subscribe(() => draws++);
                const drawn = (value: unknown) => {
                    draws = 0;
                    w.say("letters2", value);
                    return draws;
                };
                expect(drawn({ count: 1203, notices: [notice(7, T - 3600, { title: "another title" })] })).toBe(1);
                expect(drawn({ count: 1203, notices: [notice(7, T - 3600, { title: "another title", text: "another text" })] })).toBe(1);
                expect(drawn({ count: 1203, notices: [notice(7, T - 7200, { title: "another title", text: "another text" })] })).toBe(1);
                expect(drawn({ count: 1203, notices: [notice(7, T - 7200, { title: "another title", text: "another text", path: "/elsewhere" })] })).toBe(0);
                expect(keeper.place("letters2", "7")).toBe("https://letters2.example.org/elsewhere");
                expect(drawn({ count: 1203, notices: [notice(8, T - 60), notice(7, T - 7200, { title: "another title", text: "another text", path: "/elsewhere" })] })).toBe(1);
                // (From a value that is the form to one that is not, with the same count and no notice either way.)
                expect(drawn({ count: 0, notices: [] })).toBe(1);
                expect(drawn({ count: 0, notices: "none" })).toBe(1);
            });
            it("is not told where nothing changed: the same account and the same apps again, nobody again, a list that was not open put away, a block that reveals nothing, a value said again as it was", async () => {
                const { w, keeper } = await begun();
                let draws = 0;
                keeper.subscribe(() => draws++);
                keeper.follow(ME, APPS);
                keeper.closed();
                w.block(T + 60);
                w.say("wallet1", SAYS().wallet1);
                expect(draws).toBe(0);
                keeper.follow(null, []);
                draws = 0;
                keeper.follow(null, APPS);
                expect(draws).toBe(0);
            });
        });

        describe("what is handed on to be announced", () => {
            const MORE = () => ({ count: 4, notices: [notice(50, T - 1), ...(SAYS().wallet1 as { notices: SaidNotice[] }).notices] });
            it("what was there when the device first looked is not news; what an app says after that is handed on once, under its app", async () => {
                const { w } = await begun();
                expect(w.announced).toEqual([]);
                w.say("wallet1", MORE());
                expect(w.announced).toEqual(["wallet1 50"]);
                // (The same value said again, and a block that reveals nothing: nothing is new.)
                w.say("wallet1", MORE());
                w.block(T + 30);
                expect(w.announced).toEqual(["wallet1 50"]);
            });
            it("on a device that kept how far an app was shown, what the app says beyond that is handed on at its first answer, the newest first", async () => {
                const first = await begun({ says: { wallet1: { count: 1, notices: [notice(38, T - 3 * DAY)] } } });
                const { w } = await begun({ store: first.w.store, says: { wallet1: MORE() } });
                expect(w.announced).toEqual(["wallet1 50,41"]);
            });
            it("an app that is followed no longer hands nothing on", async () => {
                const { w, keeper } = await begun();
                keeper.follow(ME, ["talk3"]);
                w.say("wallet1", MORE());
                expect(w.announced).toEqual([]);
            });
        });

        describe("a node that tells the page of no block: what is shown is brought up to date at a moment, and at nothing else", () => {
            /** Signed in at such a node: the time known, each app answered, and the read of the page's start over. */
            const atLimit = async (options: Partial<Parameters<typeof world>[0]> = {}) => {
                const at = await begun({ lost: true, ...options });
                at.w.read(T);
                await settled();
                return at;
            };
            /** How many times each app was asked `badge`. */
            const times = (asked: readonly string[]) => Object.fromEntries(APPS.map((app) => [app, asked.filter((one) => one === app).length]));
            const each = (n: number) => Object.fromEntries(APPS.map((app) => [app, n]));

            it("THE PAGE'S START for whoever is signed in is a moment: the head is read once, and each app is asked once, not a second time when the read comes back", async () => {
                const { w } = await begun({ lost: true });
                expect(w.reads()).toBe(1);
                w.read(T + 5);
                await settled();
                expect(times(w.asked)).toEqual(each(1));
                expect(w.reads()).toBe(1);
            });
            it("such a start with no time known: nobody is asked and nothing is shown until the head was read; then each app is asked, once", async () => {
                const { w, keeper } = await begun({ lost: true, time: undefined });
                expect(w.asked).toEqual([]);
                expect(keeper.known()).toBe(false);
                w.read(T);
                await settled();
                expect(times(w.asked)).toEqual(each(1));
                expect(listed(keeper)).toEqual(AT_START);
            });
            it("the page says again what it knows, for the same account in either spelling: that is no moment", async () => {
                const { w, keeper } = await atLimit();
                keeper.follow(ME, APPS);
                keeper.follow(ME_AGAIN, APPS);
                await settled();
                expect(w.reads()).toBe(1);
                expect(times(w.asked)).toEqual(each(1));
            });
            it("AN APP BROUGHT FORWARD (`moment`): the head is read once, and when it was, each followed app is asked once more", async () => {
                const { w, keeper } = await atLimit();
                keeper.moment();
                await settled();
                expect(w.reads()).toBe(2);
                expect(times(w.asked)).toEqual(each(1));
                w.read(T + 60);
                await settled();
                expect(times(w.asked)).toEqual(each(2));
                expect(w.reads()).toBe(2);
            });
            it("THE LIST OPENED is a moment: the same", async () => {
                const { w, keeper } = await atLimit();
                keeper.opened();
                expect(w.reads()).toBe(2);
                w.read(T + 60);
                await settled();
                expect(times(w.asked)).toEqual(each(2));
            });
            it("ANOTHER ACCOUNT IN USE is a moment: the head is read once, and that account's apps are asked once, not again when the read comes back", async () => {
                const { w, keeper } = await atLimit();
                w.runAs(OTHER, SAYS());
                keeper.follow(OTHER, APPS);
                await settled();
                expect(w.reads()).toBe(2);
                expect(times(w.asked)).toEqual(each(2));
                w.read(T + 60);
                await settled();
                expect(times(w.asked)).toEqual(each(2));
            });
            it("what an app showed stays until its answer; then what it says now is shown, and a notice above its mark is handed on to be announced, once", async () => {
                const { w, keeper } = await atLimit();
                w.holds("talk3", { count: 13, notices: [notice("9007199254740994", T + 30), notice("9007199254740993", T - 120)] });
                w.slow(true);
                keeper.moment();
                w.read(T + 60);
                await settled();
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 12, letters2: 1203 });
                expect(listed(keeper).length).toBe(AT_START.length);
                w.release();
                await settled();
                expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 13, letters2: 1203 });
                expect(listed(keeper)[0]).toBe("talk3 9007199254740994 now");
                expect(w.announced).toEqual(["talk3 9007199254740994"]);
                keeper.moment();
                w.read(T + 61);
                w.release();
                await settled();
                w.release();
                await settled();
                expect(w.announced).toEqual(["talk3 9007199254740994"]);
            });
            it("how long ago is counted from the head's time as it was read, and a notice held back until then is given", async () => {
                const { w, keeper } = await atLimit({ says: { wallet1: { count: 1, notices: [notice(9, T + 600)] } } });
                expect(listed(keeper)).toEqual([]);
                keeper.moment();
                w.read(T + 660);
                await settled();
                expect(listed(keeper)).toEqual(["wallet1 9 1m"]);
            });
            it("the list stands open there: its rows say another age only at a moment, by the time that was read for it; whoever draws is told once for it, and no app's answer as it was tells them again", async () => {
                const { w, keeper } = await atLimit();
                keeper.opened();
                w.read(T);
                await settled();
                let draws = 0;
                keeper.subscribe(() => draws++);
                // (No block is told, and nothing is read on a clock: the list says what it said.)
                expect(listed(keeper)).toEqual(AT_START);
                // (An app brought forward: the head is read ten minutes on.)
                keeper.moment();
                w.read(T + 600);
                await settled();
                expect(listed(keeper)).toEqual(["wallet1 41 10m", "talk3 9007199254740993 12m", "letters2 7 1h", "wallet1 38 3d"]);
                expect(draws).toBe(1);
            });
            it("A MOMENT WHILE AN APP'S ASK IS UNDER WAY asks that app nothing more; once it was answered, the next moment asks it again", async () => {
                const { w, keeper } = await atLimit();
                w.slow(true);
                keeper.moment();
                w.read(T + 60);
                await settled();
                keeper.moment();
                w.read(T + 120);
                await settled();
                expect(times(w.asked)).toEqual(each(2));
                w.release();
                await settled();
                keeper.moment();
                w.read(T + 180);
                await settled();
                expect(times(w.asked)).toEqual(each(3));
            });
            it("AN APP THAT WAS ASKED WHILE THE HEAD WAS BEING READ (its plugin was started again, and its follower asked it) was asked at that moment: it is not asked a second time when the read comes back", async () => {
                const { w, keeper } = await atLimit();
                keeper.moment();
                w.runAs(ME, SAYS());
                await settled();
                expect(times(w.asked)).toEqual(each(2));
                w.read(T + 60);
                await settled();
                expect(times(w.asked)).toEqual(each(2));
                // (The next moment asks it again.)
                keeper.moment();
                w.read(T + 120);
                await settled();
                expect(times(w.asked)).toEqual(each(3));
            });
            it("an app that is asked again is listened to by one follower: the one of before is stopped", async () => {
                const { w, keeper } = await atLimit();
                keeper.moment();
                w.read(T + 60);
                await settled();
                keeper.opened();
                w.read(T + 120);
                await settled();
                expect(APPS.map((app) => w.listeners(app))).toEqual(APPS.map(() => 1));
            });
            it("TWO MOMENTS WHILE THE HEAD IS BEING READ: one read, and each app is asked once more for them, not twice", async () => {
                const { w, keeper } = await atLimit();
                keeper.moment();
                keeper.opened();
                expect(w.reads()).toBe(2);
                w.read(T + 60);
                await settled();
                expect(times(w.asked)).toEqual(each(2));
            });
            it("the read fails: nobody is asked, and what is shown stays", async () => {
                const { w, keeper } = await atLimit();
                keeper.moment();
                w.readFails();
                await settled();
                expect(times(w.asked)).toEqual(each(1));
                expect(listed(keeper)).toEqual(AT_START);
            });
            it("a moment that the page's hooks cannot answer at all: nobody is asked, what is shown stays, and nothing is thrown where nobody takes it", async () => {
                const thrown: unknown[] = [];
                const note = (why: unknown) => void thrown.push(why);
                process.on("unhandledRejection", note);
                try {
                    const { w, keeper } = await begun({ lost: true, momentFails: true });
                    keeper.moment();
                    keeper.opened();
                    // (A turn of the event loop: what nobody took by then is said to be taken by nobody.)
                    await new Promise((turn) => setImmediate(turn));
                    expect(thrown).toEqual([]);
                    expect(times(w.asked)).toEqual(each(1));
                    expect(listed(keeper)).toEqual(AT_START);
                } finally {
                    process.off("unhandledRejection", note);
                }
            });
            it("the node tells the page of blocks again while the head is being read: nobody is asked again for that moment", async () => {
                const { w, keeper } = await atLimit();
                keeper.moment();
                w.back();
                w.read(T + 60);
                await settled();
                expect(times(w.asked)).toEqual(each(1));
            });
            it("FOLLOWED: a moment reads nothing and asks nobody a second time", async () => {
                const { w, keeper } = await begun();
                keeper.moment();
                keeper.opened();
                await settled();
                expect(w.reads()).toBe(0);
                expect(times(w.asked)).toEqual(each(1));
            });
            it("AN APP THAT IS NOT HANDED IN (its switch is off, or it was removed) is asked nothing at a moment", async () => {
                const { w, keeper } = await atLimit();
                keeper.follow(ME, ["wallet1", "files7"]);
                keeper.moment();
                w.read(T + 60);
                await settled();
                expect(times(w.asked)).toEqual({ ...each(1), wallet1: 2, files7: 2 });
            });
            it("NOBODY SIGNED IN: a moment reads nothing and asks nobody", async () => {
                const { w, keeper } = await atLimit();
                keeper.follow(null, []);
                keeper.moment();
                keeper.opened();
                await settled();
                expect(w.reads()).toBe(1);
                expect(times(w.asked)).toEqual(each(1));
            });
            it("signed out while the head is being read: nobody is asked when it comes back", async () => {
                const { w, keeper } = await atLimit();
                keeper.moment();
                keeper.follow(null, []);
                w.read(T + 60);
                await settled();
                expect(times(w.asked)).toEqual(each(1));
            });
            it("`notLive` says that what is shown is as of a moment, from when the time is handed as not followed until it is followed again; whoever draws is told at each turn, once", async () => {
                const { w, keeper } = await begun();
                let drawn = 0;
                keeper.subscribe(() => void (drawn += 1));
                expect(keeper.notLive()).toBe(false);
                w.lose();
                w.lose();
                expect(keeper.notLive()).toBe(true);
                expect(drawn).toBe(1);
                w.back();
                expect(keeper.notLive()).toBe(false);
                expect(drawn).toBe(2);
            });
            it("followed no longer, said together with a later time: whoever draws is told, once", async () => {
                const { w, keeper } = await begun();
                let drawn = 0;
                keeper.subscribe(() => void (drawn += 1));
                // (A second later: no row's "ago" is another by it.)
                w.hand({ pending: false, followed: false, data: T + 1 });
                expect(keeper.notLive()).toBe(true);
                expect(drawn).toBe(1);
                w.hand({ pending: false, followed: true, data: T + 2 });
                expect(keeper.notLive()).toBe(false);
                expect(drawn).toBe(2);
            });
            it("it is said for whoever is signed in from the first: a page that starts at such a node", async () => {
                const { keeper } = await begun({ lost: true });
                expect(keeper.notLive()).toBe(true);
            });
            it("it is not said while the time is not known, nor for nobody", async () => {
                const { w, keeper } = await begun({ lost: true, time: undefined });
                expect(keeper.notLive()).toBe(false);
                w.read(T);
                await settled();
                expect(keeper.notLive()).toBe(true);
                keeper.follow(null, []);
                expect(keeper.notLive()).toBe(false);
            });
        });

        describe("what the device keeps", () => {
            it("nothing for a text that is no account's name, and nothing of it is read", () => {
                const store = storeOf();
                const kept = keptMarks(store, "chain-a");
                kept.write("Not An Account!", new Map([["wallet1", { seen: 5n }]]));
                expect(store.texts.size).toBe(0);
                store.texts.set(MARKS_KEY, JSON.stringify({ "chain-a": { "0": { wallet1: { seen: "5" } } } }));
                expect(kept.read("Not An Account!").size).toBe(0);
            });
            it("only marks under an app's name are read", () => {
                const store = storeOf();
                store.texts.set(MARKS_KEY, JSON.stringify({ "chain-a": { [String(accountNumber(ME))]: { wallet1: { seen: "5" }, "Not An App": { seen: "6" }, "9lives": { seen: "7" } } } }));
                expect([...keptMarks(store, "chain-a").read(ME).keys()]).toEqual(["wallet1"]);
            });
            it("a browser that keeps nothing breaks nothing: nothing is read, and a write is let go", () => {
                const kept = keptMarks(storeOf(true), "chain-a");
                expect(kept.read(ME).size).toBe(0);
                expect(() => kept.write(ME, new Map([["wallet1", { seen: 5n }]]))).not.toThrow();
            });
        });
    });
}
