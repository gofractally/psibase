// THE APPS' BADGES AS HOME'S PAGE HOLDS THEM (badges-home.ts): whose are followed and of which apps, by what the page
// knows; that while the chain's time is not known no app is asked, no icon has a count and there is NO BELL; what is
// shown once it is known; what is raised as the system's notification, and what a press opens.
//
// The way to the plugins is the live one (badge-door.ts) on played plugins: `ask` and `hear` are the dock's question of
// a plugin and a plugin's event, as the test answers them. The browser's `Notification`, whether the window is in
// sight, and what the page does to bring an app forward are played too. The keeper, the notifier, the reader and the
// follower are their own (badges.ts, notify-core.ts, common-lib badge.ts).
//
// THE TESTS OF THE PAGE ARE PLAYED TWICE: signed in under a name whose number reads back as the name, and under one
// whose number is a hash (Tokens e2e/names.mjs).
import { describe, expect, it } from "vitest";

import { accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { hashedName, numberText, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { MARKS_KEY } from "./badge-core";
import { badgeDoor } from "./badge-door";
import { type FollowKnown, followPlan, homeBadges } from "./badges-home";
import { type Device, NOTIFY_KEY } from "./notify-core";

/** The dock's own app, as this test names it. */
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
/** Each app's listed name, as Home draws it. */
const NAMES: Record<string, string> = { wallet1: "Purse", talk3: "Talk", files7: "Papers" };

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
        /** Each question that waits is answered as its plugin would: the time by the dock's own, its badge by an app's (none: no such method). */
        answerAll(says: Record<string, unknown>, time: unknown) {
            for (const one of waiting.splice(0)) {
                if (one.app === DOCK) one.answer(time);
                else if (Object.hasOwn(says, one.app)) one.answer(structuredClone(says[one.app]));
                else one.fail(`${one.app} has no method ${one.method}`);
            }
        },
        tells: (app: string, event: string, record: unknown) => [...(heard.get(`${app} ${event}`) ?? [])].forEach((tell) => tell(record)),
    };
};
const settled = async () => {
    for (let n = 0; n < 8; n++) await Promise.resolve();
};
/** WHAT A DEVICE KEEPS, PLAYED: texts by key. */
const storeOf = () => {
    const texts = new Map<string, string>();
    return { texts, getItem: (key: string) => texts.get(key) ?? null, setItem: (key: string, value: string) => void texts.set(key, value), removeItem: (key: string) => void texts.delete(key) };
};
/** THE BROWSER'S `Notification`, PLAYED: its word for the permission, its own question (answered "granted", and counted), and what was raised. */
const deviceOf = (permission: string) => {
    const raised: { title: string; body: string; tag: string; press(): void }[] = [];
    const said = { permission, asked: 0 };
    class Played {
        onclick: (() => void) | null = null;
        constructor(title: string, options: { body: string; tag: string }) {
            raised.push({ title, ...options, press: () => this.onclick?.() });
        }
        static get permission() {
            return said.permission;
        }
        static async requestPermission() {
            said.asked += 1;
            return (said.permission = "granted");
        }
    }
    return { device: Played as unknown as Device, raised, said };
};

describe("whose badges are followed, and of which apps: by what the page knows", () => {
    const KNOWN: FollowKnown = { account: "somebody", parted: false, apps: APPS, listed: true, switches: undefined, settled: true };
    it("somebody signed in, their settings the ones to go by: that account, and every app they added", () => {
        expect(followPlan(KNOWN)).toEqual({ who: "somebody", apps: APPS });
    });
    it("nobody signed in: nobody's, and no app, whatever apps are handed in", () => {
        expect(followPlan({ ...KNOWN, account: null })).toEqual({ who: null, apps: [] });
    });
    it("this device's supervisor is not entered as the dock's account: nobody's, and no app", () => {
        expect(followPlan({ ...KNOWN, parted: true })).toEqual({ who: null, apps: [] });
    });
    it("the apps are what this device kept from before, not the store's word yet: that account, and no app", () => {
        expect(followPlan({ ...KNOWN, listed: false })).toEqual({ who: "somebody", apps: [] });
    });
    it("the account's settings are not the ones to go by yet: that account, and no app", () => {
        expect(followPlan({ ...KNOWN, settled: false })).toEqual({ who: "somebody", apps: [] });
    });
    it("an app whose switch is off is not among them; the others are, in their order", () => {
        expect(followPlan({ ...KNOWN, switches: { talk3: false } })).toEqual({ who: "somebody", apps: ["wallet1", "files7"] });
    });
});

for (const [kind, draw] of [
    ["readable", readableName],
    ["hashed", hashedName],
] as const) {
    describe(`Home's page and the apps' badges, signed in under a ${kind} name`, () => {
        const ME = draw("bhm");
        /**
         * Home's page: the live door on played plugins, `ME` signed in, the dock's own host live and each app's host
         * running as `ME`; the page has said what it knows (`known` over: `ME`, not parted, the three apps as the store
         * says them, no switch off, settled). The browser allows notifications unless `permission` says otherwise.
         */
        const page = (known: Partial<FollowKnown> = {}, more: { permission?: string; store?: ReturnType<typeof storeOf>; chain?: string } = {}) => {
            const plugins = played();
            const door = badgeDoor({ own: DOCK, ask: plugins.ask, hear: plugins.hear, head: plugins.head });
            door.began(ME);
            const store = more.store ?? storeOf();
            const browser = deviceOf(more.permission ?? "granted");
            const win = { hidden: false, focused: 0, shown: [] as string[] };
            const home = homeBadges({
                hooks: door,
                storage: store,
                chain: more.chain ?? "net.example",
                origin: (app) => `https://${app}.net.example`,
                device: () => browser.device,
                hidden: () => win.hidden,
                name: (app) => NAMES[app],
                focus: () => void (win.focused += 1),
                show: (app, place) => void win.shown.push(`${app} ${place}`),
            });
            const knows = (now: Partial<FollowKnown> = {}) => home.follow({ account: ME, parted: false, apps: APPS, listed: true, switches: undefined, settled: true, ...known, ...now });
            knows();
            door.hostRuns(DOCK, ME, false, true);
            for (const app of APPS) door.hostRuns(app, ME, false, true);
            /** The chain's time is told, and each app that was asked has answered. */
            const told = async (says = SAYS()) => {
                plugins.answerAll(says, T);
                await settled();
                plugins.answerAll(says, T);
                await settled();
            };
            return { ...plugins, door, home, store, browser, win, knows, told };
        };
        /** What a person is shown: the icons' counts, the bell (undefined: none), and the rows. */
        const shown = (home: ReturnType<typeof homeBadges>) => [home.counts(), home.bell(), home.rows().map((row) => `${row.app} ${row.id} ${row.ago}`)];
        const BADGES = APPS.map((app) => `${app} badge`).sort();

        describe("while the chain's time is not known", () => {
            it("NO APP IS ASKED FOR ITS BADGE, NO ICON HAS A COUNT, THERE IS NO BELL and no alert: Home's own plugin was asked the time, and answered none", async () => {
                const { asked, home, answerAll } = page();
                answerAll(SAYS(), null);
                await settled();
                expect(asked).toEqual([`${DOCK} chain_time`]);
                expect(shown(home)).toEqual([{}, undefined, []]);
            });
        });

        describe("once it is known", () => {
            it("EACH APP THE PERSON ADDED IS ASKED ONCE, and its count, the number by the bell and its alerts are shown", async () => {
                const { asked, home, told } = page();
                await told();
                expect(asked.slice(1).sort()).toEqual(BADGES);
                expect(shown(home)).toEqual([{ wallet1: 3, talk3: 12 }, 3, ["wallet1 41 now", "talk3 9 2m", "wallet1 38 2h"]]);
            });
            it("the list opened is seeing: the bell stays, with no number; put away, no row is drawn as new the next time", async () => {
                const { home, told } = page();
                await told();
                home.opened();
                expect(home.bell()).toBe(0);
                expect(home.rows().map((row) => row.fresh)).toEqual([true, true, true]);
                home.closed();
                expect(home.rows().map((row) => row.fresh)).toEqual([false, false, false]);
            });
            it("whoever draws is told when what is shown is another; stopped, no more", async () => {
                const { home, told, tells } = page();
                let drawn = 0;
                const stop = home.subscribe(() => void (drawn += 1));
                await told();
                const before = drawn;
                expect(before).toBeGreaterThan(0);
                stop();
                tells("talk3", "badge_changed", { badge: { count: 13, notices: [] } });
                expect(home.counts()).toEqual({ wallet1: 3, talk3: 13 });
                expect(drawn).toBe(before);
            });
            it("what is held can be read by whoever looks: whose, that it can be shown, each count, the number not seen, and what was refused of an app's value", async () => {
                const { home, told } = page();
                await told({ ...SAYS(), talk3: { count: 2, notices: [{ ...notice(9, T - 120), path: "at/9" }] } });
                expect(home.reading()).toEqual({ as: ME, known: true, notLive: false, counts: { wallet1: 3 }, unseen: 2, refused: { talk3: "path" } });
            });
        });

        describe("whose, and of which apps", () => {
            it("THE ACCOUNT'S SETTINGS ARE NOT THE ONES TO GO BY YET: the time is known and no app is asked; once they are, each is asked", async () => {
                const { asked, home, knows, told } = page({ settled: false });
                await told();
                expect(asked).toEqual([`${DOCK} chain_time`]);
                expect(shown(home)).toEqual([{}, 0, []]);
                knows({ settled: true });
                expect(asked.slice(1).sort()).toEqual(BADGES);
            });
            it("AN APP WHOSE SWITCH IS OFF IS ASKED NOTHING, and has no count and no alert; switched on, it is asked", async () => {
                const { asked, home, knows, told } = page({ switches: { wallet1: false } });
                await told();
                expect(asked.slice(1).sort()).toEqual(["files7 badge", "talk3 badge"]);
                expect(shown(home)).toEqual([{ talk3: 12 }, 1, ["talk3 9 2m"]]);
                knows({ switches: {} });
                expect(asked.slice(3)).toEqual(["wallet1 badge"]);
            });
            it("an app switched off while it is shown: its count and its alerts are gone at once", async () => {
                const { home, knows, told } = page();
                await told();
                knows({ switches: { wallet1: false } });
                expect(shown(home)).toEqual([{ talk3: 12 }, 1, ["talk3 9 2m"]]);
            });
            it("THIS DEVICE'S SUPERVISOR IS NOT ENTERED AS THE DOCK'S ACCOUNT: nothing of anybody is shown, and there is no bell", async () => {
                const { home, knows, told } = page();
                await told();
                knows({ parted: true });
                expect(shown(home)).toEqual([{}, undefined, []]);
            });
            it("NOBODY SIGNED IN: no plugin is asked anything, and there is no bell", async () => {
                const { asked, home } = page({ account: null });
                await settled();
                expect(asked).toEqual([]);
                expect(shown(home)).toEqual([{}, undefined, []]);
            });
        });

        describe("a notice's press", () => {
            it("brings its app forward AT THE NOTICE'S PLACE, an address inside the app's own", async () => {
                const { home, win, told } = page();
                await told();
                expect(home.open("wallet1", "41")).toBe(true);
                expect(win.shown).toEqual(["wallet1 https://wallet1.net.example/at/41"]);
            });
            it("a notice its app says no longer opens nothing", async () => {
                const { home, win, told } = page();
                await told();
                expect(home.open("wallet1", "40")).toBe(false);
                expect(win.shown).toEqual([]);
            });
        });

        describe("the system's notifications", () => {
            const NEW = { badge: { count: 13, notices: [notice(10, T - 1), notice(9, T - 120)] } };
            it("A NOTICE THAT IS NEW WHILE THE WINDOW IS OUT OF SIGHT IS RAISED: under the app's listed name, the notice's two lines, once, for the account BY ITS NUMBER, however the page spells it", async () => {
                // (The page says the account in its other spelling: the text of its number.)
                const { browser, win, told, tells } = page({ account: numberText(ME) });
                await told();
                win.hidden = true;
                tells("talk3", "badge_changed", NEW);
                tells("talk3", "badge_changed", NEW);
                expect(browser.raised.map(({ title, body, tag }) => ({ title, body, tag }))).toEqual([{ title: "Talk", body: "title 10\ntext 10", tag: `badge ${accountNumberFromString(ME)} talk3 10` }]);
            });
            it("its press brings Home's window forward and opens the notice's place", async () => {
                const { browser, win, told, tells } = page();
                await told();
                win.hidden = true;
                tells("talk3", "badge_changed", NEW);
                browser.raised[0].press();
                expect(win.focused).toBe(1);
                expect(win.shown).toEqual(["talk3 https://talk3.net.example/at/10"]);
            });
            it("nothing is raised while the window is in sight", async () => {
                const { browser, told, tells } = page();
                await told();
                tells("talk3", "badge_changed", NEW);
                expect(browser.raised).toEqual([]);
            });
            it("THE SWITCH: never asked, a press has the browser ask, once, and it is on; pressed again it is off, kept on this device, and nothing is raised", async () => {
                const { home, browser, store, win, told, tells } = page({}, { permission: "default" });
                await told();
                expect(home.notifyNow()).toBe("ask");
                await home.notifyPress();
                expect([browser.said.asked, home.notifyNow()]).toEqual([1, "on"]);
                await home.notifyPress();
                expect([browser.said.asked, home.notifyNow(), store.texts.get(NOTIFY_KEY)]).toEqual([1, "off", "off"]);
                win.hidden = true;
                tells("talk3", "badge_changed", NEW);
                expect(browser.raised).toEqual([]);
            });
        });

        describe("what this device keeps", () => {
            it("what was seen is kept for the account ON THIS CHAIN: the same device on another chain has seen nothing of it", async () => {
                const first = page();
                await first.told();
                first.home.opened();
                expect(first.store.texts.get(MARKS_KEY)).toContain("net.example");
                const again = page({}, { store: first.store });
                await again.told();
                expect(again.home.bell()).toBe(0);
                const other = page({}, { store: first.store, chain: "other.example" });
                await other.told();
                expect(other.home.bell()).toBe(3);
            });
        });

        describe("a node that tells the page of no block (it is at its limit, or the connection to it is lost)", () => {
            /** Home's own host says its state, as the Carrier hands it on: the state first, then who it runs as and whether it is live. */
            const says = (door: ReturnType<typeof badgeDoor>, status: string) => {
                door.hostState(DOCK, status, 1);
                door.hostRuns(DOCK, ME, false, status === "live");
            };
            /** The page at a node that works: Home's host live by its own word, the time known, each app answered. */
            const working = async (known: Partial<FollowKnown> = {}) => {
                const at = page(known);
                says(at.door, "live");
                await at.told();
                return at;
            };
            /** How many times each app was asked `badge`. */
            const times = (asked: readonly string[]) => Object.fromEntries(APPS.map((app) => [app, asked.filter((one) => one === `${app} badge`).length]));
            const SHOWN = [{ wallet1: 3, talk3: 12 }, 3, ["wallet1 41 now", "talk3 9 2m", "wallet1 38 2h"]];

            it("NOT LIVE is said from when Home's host says it is not connected until it says that it is; what is shown stays as it was last seen, the bell with it", async () => {
                const { door, home } = await working();
                expect([home.notLive(), home.reading().notLive]).toEqual([false, false]);
                says(door, "not live");
                expect([home.notLive(), home.reading().notLive]).toEqual([true, true]);
                expect(shown(home)).toEqual(SHOWN);
                says(door, "starting");
                says(door, "live");
                expect(home.notLive()).toBe(false);
                expect(shown(home)).toEqual(SHOWN);
            });
            it("whoever draws is told when that turns", async () => {
                const { door, home } = await working();
                let drawn = 0;
                home.subscribe(() => void (drawn += 1));
                says(door, "not live");
                expect(drawn).toBe(1);
                says(door, "starting");
                says(door, "live");
                expect(drawn).toBe(2);
            });
            it("AN APP OPENED OR BROUGHT FORWARD (`moment`) there: the node's head is read once, and each app is then asked once more", async () => {
                const { asked, door, home, heads } = await working();
                says(door, "not live");
                home.moment();
                expect(heads.length).toBe(1);
                heads[0].answer(T + 60);
                await settled();
                expect(times(asked)).toEqual({ wallet1: 2, talk3: 2, files7: 2 });
            });
            it("THE LIST OPENED there: the same, and it is seen as ever", async () => {
                const { asked, door, home, heads } = await working();
                says(door, "not live");
                home.opened();
                expect(home.bell()).toBe(0);
                expect(heads.length).toBe(1);
                heads[0].answer(T + 60);
                await settled();
                expect(times(asked)).toEqual({ wallet1: 2, talk3: 2, files7: 2 });
            });
            it("CONNECTED: neither reads the head nor asks any app a second time", async () => {
                const { asked, home, heads } = await working();
                home.moment();
                home.opened();
                await settled();
                expect(heads.length).toBe(0);
                expect(times(asked)).toEqual({ wallet1: 1, talk3: 1, files7: 1 });
            });
            it("AN APP WHOSE SWITCH IS OFF is asked nothing at a moment either", async () => {
                const { asked, door, home, heads } = await working({ switches: { talk3: false } });
                says(door, "not live");
                home.moment();
                heads[0].answer(T + 60);
                await settled();
                expect(times(asked)).toEqual({ wallet1: 2, talk3: 0, files7: 2 });
            });
            it("NOBODY SIGNED IN, or this device's supervisor entered as another account: a moment reads nothing and asks nobody", async () => {
                for (const now of [{ account: null }, { parted: true }]) {
                    const { asked, door, home, heads, knows } = await working();
                    says(door, "not live");
                    knows(now);
                    const before = asked.length;
                    home.moment();
                    home.opened();
                    await settled();
                    expect(heads.length).toBe(0);
                    expect(asked.length).toBe(before);
                    expect(home.notLive()).toBe(false);
                }
            });
        });
    });
}
