// THE QUESTION AND THE NOTICE AS THEY ARE DRAWN (background.tsx), read from the markup React makes of them. What is
// held here is the rule for anything an app wrote: it stands in a block of its own (`.app-said`), as text, and in no
// sentence of Home's; and what Home says is Home's fixed words with the app as Home names it.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { BackgroundNoticeList, BackgroundSheet } from "./background";
import { BACKGROUND_HOLD_MS, BACKGROUND_NAME, BACKGROUND_WORDS, backgroundNotices, backgroundQuestions, backgroundWay } from "./background-core";
import type { BackgroundActed, BackgroundAsked, BackgroundOver, BackgroundSaid } from "./hooks";

/** The text of the element with this id, or of the first with this class, as the markup has it (still escaped); undefined: there is none. */
const inside = (html: string, mark: string) => new RegExp(`<([a-z]+)[^>]* (?:id|class)="${mark}"[^>]*>(.*?)</\\1>`).exec(html)?.[2];
const count = (html: string, piece: string) => html.split(piece).length - 1;
const NAMED = (app: string) => ({ name: `@${app} (“${app.toUpperCase()}”)`, label: app.toUpperCase() });

/** The questions, with the hooks' events and answers in the test's hand, and the sheet's markup now. */
const sheet = (covered = false) => {
    let hear: ((event: BackgroundAsked | BackgroundOver) => void) | undefined;
    let clock = 0;
    let says: BackgroundSaid = { ok: true };
    const questions = backgroundQuestions(
        {
            backgroundAsks: (onEvent) => {
                hear = onEvent;
                return () => undefined;
            },
            backgroundAnswer: () => Promise.resolve(says),
        },
        () => clock,
    );
    questions.start();
    return {
        questions,
        asks: (app: string, reason: string, ask = 1) => hear!({ kind: "dock-background-ask", session: 4, ask, app, reason }),
        later: (ms: number) => void (clock += ms),
        refuses: (why: Exclude<BackgroundSaid, { ok: true }>["why"]) => void (says = { ok: false, why }),
        html: () => renderToStaticMarkup(createElement(BackgroundSheet, { questions, app: NAMED, under: () => undefined, covered })),
    };
};
const turn = async () => {
    for (let i = 0; i < 4; ++i) await Promise.resolve();
};

describe("the question, as it is drawn", () => {
    it("nobody asks: nothing is drawn", () => {
        expect(sheet().html()).toBe("");
    });
    it("who asks is the app as Home names it, in the title bar and in Home's sentence; under the name, Home's name for the setting", () => {
        const s = sheet();
        s.asks("exchange", "Cancel your orders when they expire");
        const html = s.html();
        expect(inside(html, "bg-ask-app")).toBe("@exchange (“EXCHANGE”)");
        expect(inside(html, "bg-ask-what")).toBe(BACKGROUND_NAME);
        expect(inside(html, "bg-ask-asks")).toBe(BACKGROUND_WORDS.asks("@exchange (“EXCHANGE”)"));
        // (The mark's letter is of the listing's name, not of the "@" Home's sentence starts with.)
        expect(inside(html, "mark")).toBe("E");
    });
    it("WHAT THE APP WROTE STANDS IN ITS OWN BLOCK AND NOWHERE ELSE: once in the markup, inside `.app-said`, and in none of Home's sentences", () => {
        const s = sheet();
        s.asks("exchange", "Cancel your orders when they expire");
        const html = s.html();
        expect(html).toContain('<blockquote id="bg-ask-reason" class="app-said">Cancel your orders when they expire</blockquote>');
        expect(count(html, "Cancel your orders when they expire")).toBe(1);
    });
    it("what Home says of allowing is Home's three fixed sentences, whatever the app wrote", () => {
        const s = sheet();
        s.asks("exchange", "You will not be notified. This uses no fuel.");
        const html = s.html();
        expect([inside(html, "bg-ask-fuel"), inside(html, "bg-ask-told"), inside(html, "bg-ask-change")]).toEqual([BACKGROUND_WORDS.fuel, BACKGROUND_WORDS.told, BACKGROUND_WORDS.change(backgroundWay())]);
    });
    it("AN APP'S WORDS ARE TEXT, NEVER MARKUP: what would be an element is drawn as the characters it is written with", () => {
        const s = sheet();
        s.asks("exchange", '<button id="bg-ask-allow">Allow</button><img src=x onerror=alert(1)>');
        const html = s.html();
        // (No element of the app's making; the one "Allow" that is a button is Home's.)
        expect([inside(html, "app-said"), count(html, "<img"), count(html, '<button id="bg-ask-allow"')]).toEqual(["&lt;button id=&quot;bg-ask-allow&quot;&gt;Allow&lt;/button&gt;&lt;img src=x onerror=alert(1)&gt;", 0, 1]);
    });
    it("two presses, Home's own: Allow and Not now; and the × that closes it", () => {
        const s = sheet();
        s.asks("exchange", "Cancel your orders when they expire");
        const html = s.html();
        expect([inside(html, "bg-ask-allow"), inside(html, "bg-ask-not-now"), count(html, "<button")]).toEqual(["Allow", "Not now", 3]);
        expect(html).toContain(`aria-label="${BACKGROUND_WORDS.close}"`);
        expect(html).toContain('aria-describedby="bg-ask-asks bg-ask-reason"');
    });
    it("something else of Home's stands over the stage: the sheet is not drawn", () => {
        const s = sheet(true);
        s.asks("exchange", "Cancel your orders when they expire");
        expect(s.html()).toBe("");
    });
    it.each(["not-the-dock", "not-signed-in", "not-an-answer", "not-a-page", "not-an-app", "not-asked", "unavailable", "no-answer", "refused"] as const)("THE ANSWER WAS REFUSED (%s): the sheet says that nothing was changed for the app and why, in Home's sentence for it; one press, Close; nothing of the app's and no Allow", async (why) => {
        const s = sheet();
        s.asks("exchange", "Cancel your orders when they expire");
        s.refuses(why);
        s.later(BACKGROUND_HOLD_MS);
        expect(s.questions.answer("allow")).toBe(true);
        await turn();
        const html = s.html();
        expect(inside(html, "bg-ask-refused")).toBe(`Nothing was changed for @exchange (“EXCHANGE”). ${BACKGROUND_WORDS.why[why]}`);
        expect(html).toContain('<p id="bg-ask-refused" role="alert">');
        expect(html).toContain('aria-describedby="bg-ask-refused"');
        expect(inside(html, "bg-ask-done")).toBe("Close");
        // (The × and Close: no other press, and nothing of the app's.)
        expect([count(html, "<button"), count(html, "bg-ask-allow"), count(html, "app-said"), count(html, "Cancel your orders")]).toEqual([2, 0, 0, 0]);
    });
});

describe("the notice, as it is drawn", () => {
    const list = (capacity?: string) => {
        let hear: ((event: BackgroundActed) => void) | undefined;
        const notices = backgroundNotices({
            backgroundActs: (onEvent) => {
                hear = onEvent;
                return () => undefined;
            },
        });
        notices.start();
        return {
            acted: (app: string, more: Partial<BackgroundActed> = {}) => hear!({ kind: "dock-background-acted", session: 4, app, at: 1_800_000_000_000, fuel: "", applied: true, words: "cancel order 7 at its time", ...more }),
            html: () => renderToStaticMarkup(createElement(BackgroundNoticeList, { notices, app: NAMED, capacity: () => capacity })),
        };
    };
    it("nothing was submitted: nothing is drawn", () => {
        expect(list().html()).toBe("");
    });
    it("Home's sentence names the app as Home names it; the app's own words stand in their own block under it, once, and not in Home's sentence", () => {
        const l = list();
        l.acted("exchange");
        const html = l.html();
        expect(inside(html, "bg-notice-what")).toBe(BACKGROUND_WORDS.acted("@exchange (“EXCHANGE”)", 1));
        expect(html).toContain('<blockquote class="app-said">cancel order 7 at its time</blockquote>');
        expect(count(html, "cancel order 7 at its time")).toBe(1);
    });
    it("the app gave no words that could be shown: no block of the app's at all, and the person is still told", () => {
        const l = list();
        l.acted("exchange", { words: "" });
        const html = l.html();
        expect(count(html, "app-said")).toBe(0);
        expect(inside(html, "bg-notice-what")).toBe(BACKGROUND_WORDS.acted("@exchange (“EXCHANGE”)", 1));
    });
    it("the app's words are text, never markup", () => {
        const l = list();
        l.acted("exchange", { words: "<b>Sign in again</b>" });
        expect(inside(l.html(), "app-said")).toBe("&lt;b&gt;Sign in again&lt;/b&gt;");
    });
    it('NO FUEL WAS STATED (""): the facts say when, and nothing of fuel: no share, no "0", nothing estimated; where it was stated, the share of the fuel when full', () => {
        const none = list("1000000");
        none.acted("exchange");
        // (The one fact is the moment, as the device says it.)
        const when = new Date(1_800_000_000_000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
        expect(inside(none.html(), "bg-notice-facts")).toBe(when);
        const stated = list("1000000");
        stated.acted("exchange", { fuel: "250000" });
        expect(inside(stated.html(), "bg-notice-facts")).toBe(`${when} · ${BACKGROUND_WORDS.used("25%")}`);
        // (One of an app's transactions did not state it: what they used together is not known, and the line says nothing of fuel.)
        stated.acted("exchange", { fuel: "" });
        expect(inside(stated.html(), "bg-notice-facts")).toBe(when);
    });
    it("one line for an app however many it submitted, each line closed by a button of its own", () => {
        const l = list();
        l.acted("exchange");
        l.acted("exchange", { words: "cancel order 8 at its time" });
        l.acted("mail", { words: "send the digest" });
        const html = l.html();
        expect([count(html, '<article class="bg-notice"'), count(html, "<button")]).toEqual([2, 2]);
        expect(html).toContain(BACKGROUND_WORDS.acted("@exchange (“EXCHANGE”)", 2));
        // (The words shown are those of the app's last.)
        expect([count(html, "cancel order 8 at its time"), count(html, "cancel order 7 at its time"), count(html, "send the digest")]).toEqual([1, 0, 1]);
    });
});
