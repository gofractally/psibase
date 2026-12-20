// THE SYSTEM'S OWN NOTIFICATIONS AND THEIR SWITCH (notify-core.ts): what the switch shows, what a press on it does,
// what a device keeps, and which notices are raised, once, with whose name and which words. The browser's
// `Notification`, the device's store and the window are played here.
import { describe, expect, it } from "vitest";

import { type Device, NOTIFY_KEY, RAISED_MOST, bodyOf, keptNotify, notifier, notifyPress, notifyState } from "./notify-core";

type Made = { title: string; body: string; tag: string; onclick: (() => void) | null; closed: number };
/**
 * A BROWSER'S `Notification`, PLAYED. `permission`: its word now. `answer`: what the person answers when asked
 * (undefined: they put the question away, and the word stays). `throws`: it raises notifications only another way.
 * `refusesAsk`: its question cannot be asked.
 */
const browser = (permission: string, options: { answer?: string; throws?: boolean; refusesAsk?: boolean } = {}) => {
    const made: Made[] = [];
    const asked = { times: 0 };
    class Played {
        static permission = permission;
        static requestPermission(): Promise<string> {
            asked.times++;
            if (options.refusesAsk) return Promise.reject(new Error("not in a press"));
            return Promise.resolve().then(() => {
                if (options.answer !== undefined) Played.permission = options.answer;
                return Played.permission;
            });
        }
        title: string;
        body: string;
        tag: string;
        onclick: (() => void) | null = null;
        closed = 0;
        constructor(title: string, { body, tag }: { body: string; tag: string }) {
            if (options.throws) throw new TypeError("Illegal constructor");
            [this.title, this.body, this.tag] = [title, body, tag];
            made.push(this);
        }
        close() {
            this.closed++;
        }
    }
    return { device: Played as unknown as Device, made, asked };
};

/** A device's store. `broken`: a browser that keeps nothing (every call throws). */
const storeOf = (broken = false) => {
    const texts = new Map<string, string>();
    const sound = () => {
        if (broken) throw new Error("this browser keeps nothing");
    };
    return { texts, getItem: (key: string) => (sound(), texts.get(key) ?? null), setItem: (key: string, value: string) => (sound(), void texts.set(key, value)), removeItem: (key: string) => (sound(), void texts.delete(key)) };
};

describe("what the switch shows", () => {
    it("a browser with no such notifications: none, whatever is kept", () => {
        expect([notifyState(undefined, false), notifyState(undefined, true)]).toEqual(["none", "none"]);
    });
    it("the person was never asked: to ask, whatever is kept", () => {
        expect([notifyState({ permission: "default" }, false), notifyState({ permission: "default" }, true)]).toEqual(["ask", "ask"]);
    });
    it("the person refused the browser's question: refused, whatever is kept", () => {
        expect([notifyState({ permission: "denied" }, false), notifyState({ permission: "denied" }, true)]).toEqual(["refused", "refused"]);
    });
    it("allowed: on, and off where the person switched it off on this device", () => {
        expect([notifyState({ permission: "granted" }, false), notifyState({ permission: "granted" }, true)]).toEqual(["on", "off"]);
    });
    it("a word no browser says counts as never asked, not as allowed", () => {
        expect([notifyState({ permission: "" }, false), notifyState({ permission: "prompt" }, false)]).toEqual(["ask", "ask"]);
    });
});

describe("what a device keeps of the switch", () => {
    it("nothing kept: it is not switched off", () => {
        expect(keptNotify(storeOf()).off()).toBe(false);
    });
    it("switched off is kept under the one name, and on again keeps nothing", () => {
        const store = storeOf();
        const kept = keptNotify(store);
        kept.turn(false);
        expect([kept.off(), [...store.texts]]).toEqual([true, [[NOTIFY_KEY, "off"]]]);
        expect(NOTIFY_KEY).toBe("home.notify.v1");
        kept.turn(true);
        expect([kept.off(), [...store.texts]]).toEqual([false, []]);
    });
    it("something else under the name is not switched off", () => {
        const store = storeOf();
        store.texts.set(NOTIFY_KEY, "on");
        expect(keptNotify(store).off()).toBe(false);
        store.texts.set(NOTIFY_KEY, "");
        expect(keptNotify(store).off()).toBe(false);
    });
    it("a browser that keeps nothing: not switched off, and turning it throws nothing", () => {
        const kept = keptNotify(storeOf(true));
        expect(() => kept.turn(false)).not.toThrow();
        expect(() => kept.turn(true)).not.toThrow();
        expect(kept.off()).toBe(false);
    });
});

describe("a press on the switch", () => {
    it("NEVER ASKED: the browser asks the person, once, in the press's own turn; allowed, it is on", async () => {
        const { device, asked } = browser("default", { answer: "granted" });
        const kept = keptNotify(storeOf());
        const pressed = notifyPress(device, kept);
        // (Before anything was awaited: a browser lets a page ask only then.)
        expect(asked.times).toBe(1);
        await pressed;
        expect([asked.times, notifyState(device, kept.off())]).toEqual([1, "on"]);
    });
    it("allowed now, and it had been switched off here at a time the browser allowed it before: it is on", async () => {
        const { device } = browser("default", { answer: "granted" });
        const store = storeOf();
        store.texts.set(NOTIFY_KEY, "off");
        const kept = keptNotify(store);
        await notifyPress(device, kept);
        expect([notifyState(device, kept.off()), [...store.texts]]).toEqual(["on", []]);
    });
    it("the person refuses: refused, and nothing is kept", async () => {
        const { device, asked } = browser("default", { answer: "denied" });
        const store = storeOf();
        const kept = keptNotify(store);
        await notifyPress(device, kept);
        expect([asked.times, notifyState(device, kept.off()), [...store.texts]]).toEqual([1, "refused", []]);
    });
    it("the person puts the question away: still to ask, and what was kept stays", async () => {
        const { device } = browser("default");
        const store = storeOf();
        store.texts.set(NOTIFY_KEY, "off");
        const kept = keptNotify(store);
        await notifyPress(device, kept);
        expect([notifyState(device, kept.off()), [...store.texts]]).toEqual(["ask", [[NOTIFY_KEY, "off"]]]);
    });
    it("ON: switched off here, and the browser is asked nothing", async () => {
        const { device, asked } = browser("granted");
        const kept = keptNotify(storeOf());
        await notifyPress(device, kept);
        expect([asked.times, kept.off(), notifyState(device, kept.off())]).toEqual([0, true, "off"]);
    });
    it("OFF: on again, and the browser is asked nothing", async () => {
        const { device, asked } = browser("granted");
        const kept = keptNotify(storeOf());
        kept.turn(false);
        await notifyPress(device, kept);
        expect([asked.times, kept.off(), notifyState(device, kept.off())]).toEqual([0, false, "on"]);
    });
    it("REFUSED: a press changes nothing, and the browser is not asked again", async () => {
        const { device, asked } = browser("denied", { answer: "granted" });
        const store = storeOf();
        const kept = keptNotify(store);
        await notifyPress(device, kept);
        expect([asked.times, notifyState(device, kept.off()), [...store.texts]]).toEqual([0, "refused", []]);
    });
    it("no such notifications in this browser: a press changes nothing", async () => {
        const store = storeOf();
        await notifyPress(undefined, keptNotify(store));
        expect([...store.texts]).toEqual([]);
    });
    it("a browser whose question cannot be asked: nothing changed, and nothing is thrown", async () => {
        const { device, asked } = browser("default", { refusesAsk: true });
        const store = storeOf();
        const kept = keptNotify(store);
        await expect(notifyPress(device, kept)).resolves.toBeUndefined();
        expect([asked.times, notifyState(device, kept.off()), [...store.texts]]).toEqual([1, "ask", []]);
    });
});

describe("what a notification says", () => {
    it("the notice's title, and under it its text", () => {
        expect(bodyOf({ title: "12.00 USD from carol3", text: "Waiting for you to accept" })).toBe("12.00 USD from carol3\nWaiting for you to accept");
    });
    it("one line where the notice has one", () => {
        expect([bodyOf({ title: "bob22", text: "" }), bodyOf({ title: "", text: "3 new messages" }), bodyOf({ title: "", text: "" })]).toEqual(["bob22", "3 new messages", ""]);
    });
});

/** The names Home lists the apps under: not what an app calls itself. */
const NAMES: Record<string, string> = { "wallet-app3": "Purse", "talk-hub2": "Meeting Hall" };
const notice = (id: bigint, title = `title ${id}`, text = `text ${id}`) => ({ id, title, text, path: `/at/${id}`, at: 1_800_000_000 });
/** HOME'S WINDOW AND ITS SWITCH, PLAYED around a notifier: whether the window is hidden, who is signed in, and what a press on a notification did. */
const home = (permission: string, options: Parameters<typeof browser>[1] & { hidden?: boolean; off?: boolean; who?: string } = {}) => {
    const played = browser(permission, options);
    const at = { hidden: options.hidden ?? true, off: options.off ?? false, who: options.who ?? "49158" };
    const did: string[] = [];
    const tells = notifier({
        device: () => played.device,
        switchedOff: () => at.off,
        hidden: () => at.hidden,
        who: () => at.who,
        name: (app) => NAMES[app] ?? app,
        focus: () => void did.push("forward"),
        open: (app, id) => void did.push(`open ${app} ${id}`),
    });
    return { ...played, at, did, tells, said: () => played.made.map((one) => [one.title, one.body, one.tag]) };
};

describe("a notice that is new while Home's window is out of sight", () => {
    it("is raised as the system's own notification: titled with the app's LISTED NAME, which is Home's, over the notice's two lines", () => {
        const { tells, said } = home("granted");
        tells.announce("wallet-app3", [notice(41n, "12.00 USD from carol3", "Waiting for you to accept")]);
        expect(said()).toEqual([["Purse", "12.00 USD from carol3\nWaiting for you to accept", "badge 49158 wallet-app3 41"]]);
    });
    it("several at a step: one for each, the oldest first, so that the newest is on top", () => {
        const { tells, said } = home("granted");
        tells.announce("talk-hub2", [notice(9n), notice(8n), notice(5n)]);
        expect(said().map(([title, body]) => `${title}: ${body.split("\n")[0]}`)).toEqual(["Meeting Hall: title 5", "Meeting Hall: title 8", "Meeting Hall: title 9"]);
    });
    it("an id is a 64-bit number, said in digits: none is rounded to a page's number", () => {
        const { tells, said, made, did } = home("granted");
        tells.announce("talk-hub2", [notice(9007199254740993n)]);
        expect(said()[0][2]).toBe("badge 49158 talk-hub2 9007199254740993");
        made[0].onclick?.();
        expect(did).toEqual(["forward", "open talk-hub2 9007199254740993"]);
    });
    it("NEVER TWICE: a notice handed on again is not raised again", () => {
        const { tells, made } = home("granted");
        tells.announce("wallet-app3", [notice(41n)]);
        tells.announce("wallet-app3", [notice(42n), notice(41n)]);
        tells.announce("wallet-app3", [notice(42n), notice(41n)]);
        expect(made.map((one) => one.tag)).toEqual(["badge 49158 wallet-app3 41", "badge 49158 wallet-app3 42"]);
    });
    it("the same id of another app is another notice", () => {
        const { tells, made } = home("granted");
        tells.announce("wallet-app3", [notice(41n)]);
        tells.announce("talk-hub2", [notice(41n)]);
        expect(made.map((one) => `${one.title} ${one.tag}`)).toEqual(["Purse badge 49158 wallet-app3 41", "Meeting Hall badge 49158 talk-hub2 41"]);
    });
    it("the same app and id for another account is another notice", () => {
        const { tells, made, at } = home("granted");
        tells.announce("wallet-app3", [notice(41n)]);
        at.who = "7";
        tells.announce("wallet-app3", [notice(41n)]);
        expect(made.map((one) => one.tag)).toEqual(["badge 49158 wallet-app3 41", "badge 7 wallet-app3 41"]);
    });
    it("only so many are remembered as raised: beyond that the oldest is forgotten, and no newer one", () => {
        const { tells, made } = home("granted");
        for (let id = 1n; id <= BigInt(RAISED_MOST); ++id) tells.announce("wallet-app3", [notice(id)]);
        // (All of them are remembered still.)
        tells.announce("wallet-app3", [notice(1n), notice(BigInt(RAISED_MOST))]);
        expect(made.length).toBe(RAISED_MOST);
        tells.announce("wallet-app3", [notice(BigInt(RAISED_MOST) + 1n)]);
        // (The first is forgotten now; the second is not, nor the last.)
        tells.announce("wallet-app3", [notice(2n), notice(BigInt(RAISED_MOST) + 1n)]);
        expect(made.length).toBe(RAISED_MOST + 1);
        tells.announce("wallet-app3", [notice(1n)]);
        expect([made.length, made[made.length - 1].tag]).toEqual([RAISED_MOST + 2, "badge 49158 wallet-app3 1"]);
        expect(RAISED_MOST).toBe(512);
    });
});

describe("nothing is raised", () => {
    it("WHILE THE WINDOW IS IN SIGHT", () => {
        const { tells, made, at } = home("granted", { hidden: false });
        tells.announce("wallet-app3", [notice(41n)]);
        expect(made).toEqual([]);
        // (And the next one is, once the window is out of sight.)
        at.hidden = true;
        tells.announce("wallet-app3", [notice(42n)]);
        expect(made.map((one) => one.tag)).toEqual(["badge 49158 wallet-app3 42"]);
    });
    it("where the person switched Home's notifications off on this device", () => {
        const { tells, made, at } = home("granted", { off: true });
        tells.announce("wallet-app3", [notice(41n)]);
        expect(made).toEqual([]);
        at.off = false;
        tells.announce("wallet-app3", [notice(42n)]);
        expect(made.length).toBe(1);
    });
    it.each(["default", "denied"])("where the browser's word is %s, and THE PERMISSION IS NOT ASKED FOR", (permission) => {
        const { tells, made, asked } = home(permission, { answer: "granted" });
        tells.announce("wallet-app3", [notice(41n)]);
        expect([made, asked.times]).toEqual([[], 0]);
    });
    it("for nobody: with nobody signed in", () => {
        const { tells, made } = home("granted", { who: "" });
        tells.announce("wallet-app3", [notice(41n)]);
        expect(made).toEqual([]);
    });
    it("in a browser that raises them only another way, and nothing is thrown here", () => {
        const { tells, made } = home("granted", { throws: true });
        expect(() => tells.announce("wallet-app3", [notice(42n), notice(41n)])).not.toThrow();
        expect(made).toEqual([]);
    });
});

describe("a press on a notification", () => {
    it("brings Home's window forward, opens the notice as its row does, and puts the notification away; nothing before the press", () => {
        const { tells, made, did } = home("granted");
        tells.announce("wallet-app3", [notice(42n), notice(41n)]);
        expect([did, made.map((one) => one.closed)]).toEqual([[], [0, 0]]);
        // (The older of the two, which was raised first.)
        made[0].onclick?.();
        expect([did, made.map((one) => one.closed)]).toEqual([["forward", "open wallet-app3 41"], [1, 0]]);
    });
    it("of an account that is no longer the one signed in: the window comes forward, and nothing is opened", () => {
        const { tells, made, did, at } = home("granted");
        tells.announce("wallet-app3", [notice(41n)]);
        at.who = "7";
        made[0].onclick?.();
        expect([did, made[0].closed]).toEqual([["forward"], 1]);
    });
});
