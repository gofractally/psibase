// THE RECORD OF WHAT THIS BROWSER SENT, AS IT IS DRAWN: the question and the notice (signed.tsx), read from the markup
// React makes of them, and the switches as rows of Home's settings (signed-settings.ts), built with a stand-in for the
// page's way of making an element. What is held here: THE QUESTION IS HOME'S FIXED WORDS AND NOTHING ELSE, with the
// app named by its account; the two sheets of the dock's take turns; and where nothing changed Home says so in its own
// sentence.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { BACKGROUND_SHEET, BackgroundSheet, timeOf } from "./background";
import { backgroundNotices, backgroundQuestions } from "./background-core";
import { backgroundRows } from "./background-settings";
import type { BackgroundActed, BackgroundAsked, BackgroundOver, SignedAsked, SignedElsewhere, SignedLine, SignedMissed, SignedOver, SignedSaid, SignedWhy } from "./hooks";
import { type SheetTurns, sheetTurns } from "./sheet-turns";
import { Notices, SIGNED_SHEET, SignedSheet, whenOf } from "./signed";
import { SIGNED_WORDS, type SignedSwitchesSaid, signedNotices, signedQuestions } from "./signed-core";
import { signedBeside, signedRows } from "./signed-settings";

/** The text of the element with this id, or of the first with this class, as the markup has it (still escaped); undefined: there is none. */
const inside = (html: string, mark: string) => new RegExp(`<([a-z]+)[^>]* (?:id|class)="${mark}"[^>]*>(.*?)</\\1>`).exec(html)?.[2];
const count = (html: string, piece: string) => html.split(piece).length - 1;
/** An app as the page names it: its account first, then what its listing calls it; the mark's letter is of the listing's name. */
const NAMED = (app: string) => ({ name: `@${app} (the ${app.toUpperCase()} app)`, label: app.toUpperCase() });
const turn = async () => {
    for (let i = 0; i < 4; ++i) await Promise.resolve();
};

/** The questions, with the hooks' events and answers in the test's hand, and the sheet's markup now. */
const sheet = (page: { covered?: boolean; turns?: SheetTurns; app?: typeof NAMED } = {}) => {
    let hear: ((event: SignedAsked | SignedOver) => void) | undefined;
    let clock = 0;
    let says: SignedSaid = { ok: true };
    const asks = (onEvent: (event: SignedAsked | SignedOver) => void) => {
        hear = onEvent;
        return () => undefined;
    };
    // (As a page mounts it: each question is given its place among the dock's sheets before it is kept.)
    const questions = signedQuestions({ signedAsks: page.turns ? page.turns.hearing(SIGNED_SHEET, asks) : asks, signedAnswer: () => Promise.resolve(says) }, () => clock);
    page.turns?.follow(SIGNED_SHEET, questions);
    questions.start();
    return {
        questions,
        asks: (app: string, ask = 1) => hear!({ kind: "dock-signed-ask", session: 4, ask, app }),
        later: (ms: number) => void (clock += ms),
        refuses: (why: SignedWhy) => void (says = { ok: false, why }),
        html: () => renderToStaticMarkup(createElement(SignedSheet, { questions, app: page.app ?? NAMED, under: () => undefined, covered: page.covered, turns: page.turns })),
    };
};
/** The other sheet of the dock's, with its questions in the test's hand. */
const otherSheet = (turns: SheetTurns) => {
    let hear: ((event: BackgroundAsked | BackgroundOver) => void) | undefined;
    const questions = backgroundQuestions(
        {
            backgroundAsks: turns.hearing(BACKGROUND_SHEET, (onEvent: (event: BackgroundAsked | BackgroundOver) => void) => {
                hear = onEvent;
                return () => undefined;
            }),
            backgroundAnswer: () => Promise.resolve({ ok: true }),
        },
        () => 0,
    );
    turns.follow(BACKGROUND_SHEET, questions);
    questions.start();
    return {
        questions,
        asks: (app: string, ask = 1) => hear!({ kind: "dock-background-ask", session: 4, ask, app, reason: "Fetch new mail" }),
        html: () => renderToStaticMarkup(createElement(BackgroundSheet, { questions, app: NAMED, under: () => undefined, turns })),
    };
};

describe("the question, as it is drawn", () => {
    it("nobody's page reads the record: nothing is drawn", () => {
        expect(sheet().html()).toBe("");
    });
    it("the title asks about the app by its account; the mark's letter is of its listing's name", () => {
        const s = sheet({ app: (app) => ({ name: `@${app} (the Ledger app)`, label: "Ledger" }) });
        s.asks("activity");
        const html = s.html();
        expect([inside(html, "signed-ask-title"), inside(html, "mark")]).toEqual(["Let @activity see your activity?", "L"]);
    });
    it("the body is Home's three fixed sentences, with the app as Home names it", () => {
        const s = sheet();
        s.asks("activity");
        const html = s.html();
        expect([inside(html, "signed-ask-asks"), inside(html, "signed-ask-all"), inside(html, "signed-ask-change")]).toEqual([
            "@activity (the ACTIVITY app) would like to read the record of every transaction you sent from this browser: which app you used and what it sent.",
            "It sees all of it or none.",
            "You can change this at any time in Home / Settings / Apps.",
        ]);
    });
    it("NOTHING OF THE APP'S IS IN THE SHEET BUT ITS NAME, ONCE, IN HOME'S SENTENCE; and that is text, never markup", () => {
        const s = sheet({ app: (app) => ({ name: `@${app} (<img src=x onerror=alert(1)>Allow)`, label: "Activity" }) });
        s.asks("activity");
        const html = s.html();
        expect([count(html, "&lt;img src=x onerror=alert(1)&gt;Allow"), count(html, "<img"), count(html, "<p"), count(html, "Activity")]).toEqual([1, 0, 3, 0]);
    });
    it("two presses, Home's own: Allow and Not now; and the × that closes it", () => {
        const s = sheet();
        s.asks("activity");
        const html = s.html();
        expect([inside(html, "signed-ask-allow"), inside(html, "signed-ask-not-now"), inside(html, "signed-ask-x"), count(html, "<button")]).toEqual(["Allow", "Not now", "×", 3]);
    });
    it("it is a question of its own to whoever cannot see it: named by its title, described by Home's sentences", () => {
        const s = sheet();
        s.asks("activity");
        expect(s.html()).toContain('<section id="signed-ask" role="dialog" aria-modal="true" aria-labelledby="signed-ask-title" aria-describedby="signed-ask-asks signed-ask-all signed-ask-change">');
    });
    it("something else of Home's stands over the stage: the sheet is not drawn", () => {
        const s = sheet({ covered: true });
        s.asks("activity");
        expect(s.html()).toBe("");
    });
});

describe("the question, where its line was not written", () => {
    const refused = async (why: SignedWhy) => {
        const s = sheet();
        s.refuses(why);
        s.asks("activity");
        s.later(1200);
        s.questions.answer("allow");
        await turn();
        return s.html();
    };
    it.each(Object.keys(SIGNED_WORDS.why).filter((why) => why !== "too-soon") as SignedWhy[])("%s: the sheet says, in Home's own sentence, that nothing was changed for the app and why", async (why) => {
        expect(inside(await refused(why), "signed-ask-refused")).toBe(`Nothing was changed for @activity (the ACTIVITY app). ${SIGNED_WORDS.why[why]}`);
    });
    it("the sentence is announced, and is what the sheet is described by", async () => {
        const html = await refused("unavailable");
        expect([count(html, '<p id="signed-ask-refused" role="alert">'), count(html, 'aria-describedby="signed-ask-refused"')]).toEqual([1, 1]);
    });
    it('one press, "Close", and the ×: no "Allow" is left, and none of the question\'s sentences', async () => {
        const html = await refused("unavailable");
        expect([inside(html, "signed-ask-done"), count(html, "<button"), count(html, "signed-ask-allow"), count(html, "signed-ask-asks")]).toEqual(["Close", 2, 0, 0]);
    });
    it("refused as too soon: the question is as it was, to be pressed again", async () => {
        const html = await refused("too-soon");
        expect([count(html, "signed-ask-refused"), inside(html, "signed-ask-allow")]).toEqual([0, "Allow"]);
    });
});

describe("one sheet of the dock's at a time", () => {
    it("the other sheet's question came first: this one waits, not drawn, and the other is", () => {
        const turns = sheetTurns();
        const other = otherSheet(turns);
        const s = sheet({ turns });
        other.asks("mail");
        s.asks("activity");
        expect([s.html(), count(other.html(), 'id="bg-ask"')]).toEqual(["", 1]);
    });
    it("this one's came first: it is drawn, and the other waits", () => {
        const turns = sheetTurns();
        const other = otherSheet(turns);
        const s = sheet({ turns });
        s.asks("activity");
        other.asks("mail");
        expect([count(s.html(), 'id="signed-ask"'), other.html()]).toEqual([1, ""]);
    });
    it("the first is done with: the one that waited is drawn", () => {
        const turns = sheetTurns();
        const other = otherSheet(turns);
        const s = sheet({ turns });
        other.asks("mail");
        s.asks("activity");
        other.questions.answer("undecided");
        expect([count(s.html(), 'id="signed-ask"'), other.html()]).toEqual([1, ""]);
    });
});

/**
 * The notices, with the hooks' events in the test's hand, and the list's markup now. `missed`: what the supervisor
 * lists as applied while Home was closed. `role`: the account of the role the person acts in, which has a notice of
 * its own on the same hooks.
 */
const list = (lines: SignedLine[] = [], missed: SignedMissed = { ok: true, missed: [], more: false }, role?: string) => {
    const hearers = new Set<(event: SignedElsewhere) => void>();
    const hear = (event: SignedElsewhere) => {
        for (const one of [...hearers]) one(event);
    };
    let acted: ((event: BackgroundActed) => void) | undefined;
    const opened: string[] = [];
    const hooks: Parameters<typeof signedNotices>[0] = {
        signedElsewhere: (onEvent) => {
            hearers.add(onEvent);
            return () => void hearers.delete(onEvent);
        },
        signedList: (onItem) => {
            onItem({ pending: false, followed: true, data: lines });
            return () => undefined;
        },
        signedMissed: () => Promise.resolve(missed),
        signedTold: () => Promise.resolve({ ok: true }),
    };
    const seen = signedNotices(hooks, "alice1");
    const acting = role === undefined ? undefined : signedNotices(hooks, role, undefined, "role");
    acting?.start();
    const notices = backgroundNotices({
        backgroundActs: (onEvent) => {
            acted = onEvent;
            return () => undefined;
        },
    });
    seen.start();
    notices.start();
    return {
        seen,
        opened,
        acting,
        told: (n: number, account = "alice1") => hear({ kind: "dock-signed-elsewhere", session: 4, account, id: n.toString(16).padStart(64, "0"), block: 7, at: 1_800_000_000_000, name: n.toString(16).padStart(24, "0") }),
        acted: (app: string) => acted!({ kind: "dock-background-acted", session: 4, app, at: 1_800_000_000_000, fuel: "", applied: true, words: "" }),
        html: () => renderToStaticMarkup(createElement(Notices, { notices, seen, ...(acting ? { acting } : {}), app: NAMED, named: (app: string) => NAMED(app).name, capacity: () => undefined, open: (app: string) => void opened.push(app) })),
    };
};

describe("the notice, as it is drawn", () => {
    it("nothing was told: nothing is drawn", () => {
        expect(list().html()).toBe("");
    });
    it("a transaction this browser did not send: Home's sentence with the account, and when it was heard of", () => {
        const l = list();
        l.told(1);
        const html = l.html();
        expect([inside(html, "bg-notice-what"), inside(html, "bg-notice-facts")]).toEqual(["A transaction was applied as @alice1 that was not sent from this browser.", whenOf(1_800_000_000_000)]);
    });
    it("more were applied while Home was closed than the supervisor lists: one line that says more than that many, with the count of those it knows", async () => {
        const row = (n: number) => ({ id: n.toString(16).padStart(64, "0"), block: 7, at: 1_800_000_000_000 + n, name: n.toString(16).padStart(24, "0") });
        const l = list([], { ok: true, missed: Array.from({ length: 50 }, (_, i) => row(50 - i)), more: true });
        await turn();
        const html = l.html();
        expect([count(html, "<article"), count(html, 'data-count="50"'), inside(html, "bg-notice-what")]).toEqual([1, 1, "More than 50 transactions were applied as @alice1 that were not sent from this browser."]);
    });
    it("several: one line, with their count", () => {
        const l = list();
        l.told(1);
        l.told(2);
        l.told(3);
        const html = l.html();
        expect([count(html, "<article"), count(html, 'data-count="3"'), inside(html, "bg-notice-what")]).toEqual([1, 1, "3 transactions were applied as @alice1 that were not sent from this browser."]);
    });
    it("an app may read the record: the words are the press that opens it, and say which app, as Home names it", () => {
        const l = list([{ app: "activity", allowed: true, at: 1 }]);
        l.told(1);
        const html = l.html();
        expect([count(html, '<button class="grow signed-open" id="signed-elsewhere-open" type="button" data-app="activity">'), inside(html, "signed-open-app"), count(html, "<button")]).toEqual([1, "Open @activity (the ACTIVITY app)", 2]);
    });
    it("no app may: words and the × only, nothing to press but that", () => {
        const l = list([{ app: "activity", allowed: false, at: 1 }]);
        l.told(1);
        const html = l.html();
        expect([count(html, "signed-elsewhere-open"), count(html, "signed-open-app"), count(html, "<button"), count(html, '<button class="ask-x" type="button" aria-label="Close">')]).toEqual([0, 0, 1, 1]);
    });
    it("it is Home's own line, first in the list of notices, before the lines of what apps submitted", () => {
        const l = list();
        l.acted("mail");
        l.told(1);
        const html = l.html();
        expect([count(html, '<section id="bg-notices"'), count(html, "<article"), html.indexOf('id="signed-elsewhere"') < html.indexOf('data-app="mail"')]).toEqual([1, 2, true]);
    });
    it("closed, the apps' lines stay as they were", () => {
        const l = list();
        l.acted("mail");
        l.told(1);
        l.seen.close();
        const html = l.html();
        expect([count(html, "signed-elsewhere"), count(html, 'data-app="mail"')]).toEqual([0, 1]);
    });
});

// IN A ROLE the role's account has a line of its own, under the person's: a line says one account.
describe("the notice of a role the person acts in, as it is drawn", () => {
    const ROLE = "acme-treasury";
    /** Each line drawn: its id, and Home's sentence in it. */
    const linesOf = (html: string) => [...html.matchAll(/<article class="bg-notice signed-notice" id="([^"]*)"[^>]*>.*?<b class="bg-notice-what">([^<]*)<\/b>/g)].map((line) => [line[1], line[2]]);
    it("a role is in use and nothing was applied as its account: no line of it, and the person's is as it is with no role", () => {
        const l = list([], undefined, ROLE);
        const none = l.html();
        l.told(1);
        expect([none, linesOf(l.html())]).toEqual(["", [["signed-elsewhere", "A transaction was applied as @alice1 that was not sent from this browser."]]]);
    });
    it("ONE APPLIED AS THE ROLE'S ACCOUNT: a line of its own UNDER THE PERSON'S, WHICH SAYS THE ROLE'S ACCOUNT; each counts its own", () => {
        const l = list([], undefined, ROLE);
        l.told(1);
        l.told(2, ROLE);
        l.told(3, ROLE);
        expect(linesOf(l.html())).toEqual([
            ["signed-elsewhere", "A transaction was applied as @alice1 that was not sent from this browser."],
            ["signed-elsewhere-role", "2 transactions were applied as @acme-treasury that were not sent from this browser."],
        ]);
    });
    it("only as the role's account: the role's line alone, first in the list of notices, before the lines of what apps submitted", () => {
        const l = list([], undefined, ROLE);
        l.acted("mail");
        l.told(1, ROLE);
        const html = l.html();
        expect([linesOf(html), count(html, "<article"), html.indexOf('id="signed-elsewhere-role"') < html.indexOf('data-app="mail"')]).toEqual([[["signed-elsewhere-role", "A transaction was applied as @acme-treasury that was not sent from this browser."]], 2, true]);
    });
    it("an app may read the record: the role's line is a press of its own, and the person's is theirs", () => {
        const l = list([{ app: "activity", allowed: true, at: 1 }], undefined, ROLE);
        l.told(1);
        l.told(2, ROLE);
        const html = l.html();
        expect([count(html, 'id="signed-elsewhere-open"'), count(html, 'id="signed-elsewhere-role-open"'), count(html, '<button class="ask-x" type="button" aria-label="Close">')]).toEqual([1, 1, 2]);
    });
    it("the role's line is closed: the person's stays as it was; the person's is closed: the role's stays", () => {
        const l = list([], undefined, ROLE);
        l.told(1);
        l.told(2, ROLE);
        l.acting!.close();
        const first = linesOf(l.html()).map(([id]) => id);
        l.told(3, ROLE);
        l.seen.close();
        expect([first, linesOf(l.html()).map(([id]) => id)]).toEqual([["signed-elsewhere"], ["signed-elsewhere-role"]]);
    });
    it("one applied as an account that is neither the person's nor the role's has no line", () => {
        const l = list([], undefined, ROLE);
        l.told(1, "bob22");
        expect(l.html()).toBe("");
    });
});

describe("when the notice says it was: what was applied while Home was closed may be days old", () => {
    /** Moments of this device's own days, so that the day is the same whatever its zone. */
    const at = (year: number, month: number, day: number, hour: number, minute: number) => new Date(year, month - 1, day, hour, minute).getTime();
    const NOW = at(2026, 12, 19, 9, 30);
    const day = (moment: number, year = false) => new Date(moment).toLocaleDateString([], { day: "numeric", month: "short", ...(year ? { year: "numeric" } : {}) });
    it("today: the hour and the minute, as the other notices say them, from the first minute of the day to the last", () => {
        const [first, last] = [at(2026, 12, 19, 0, 0), at(2026, 12, 19, 23, 59)];
        expect([whenOf(first, NOW), whenOf(last, NOW)]).toEqual([timeOf(first), timeOf(last)]);
    });
    it("another day of this year, be it yesterday's last minute: the day before the hour and the minute, and no year", () => {
        const [yesterday, spring] = [at(2026, 12, 18, 23, 59), at(2026, 3, 19, 9, 30)];
        expect([whenOf(yesterday, NOW), whenOf(spring, NOW)]).toEqual([`${day(yesterday)}, ${timeOf(yesterday)}`, `${day(spring)}, ${timeOf(spring)}`]);
    });
    it("the same day of the month in another month is another day", () => {
        expect(whenOf(at(2026, 11, 19, 9, 30), NOW)).not.toBe(timeOf(at(2026, 11, 19, 9, 30)));
    });
    it("another year, be it the same day of it: the year too", () => {
        const before = at(2025, 12, 19, 9, 30);
        expect([whenOf(before, NOW), whenOf(before, NOW).includes("2025")]).toEqual([`${day(before, true)}, ${timeOf(before)}`, true]);
    });
});

// THE ROWS OF THE SETTINGS (signed-settings.ts), built with the page's own way of making an element: here one that
// keeps what it was asked for.
describe("the switches as rows of Home's settings", () => {
    type Made = { tag: string; attrs: Record<string, string>; kids: (Made | string)[] };
    const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: (Made | string)[]) => ({ tag, attrs, kids })) as unknown as Parameters<typeof signedRows>[0];
    const app = (account: string) => ({ name: `App ${account}`, mark: { tag: "mark", attrs: { of: account }, kids: [] } as unknown as Node });
    const alone = (lines: SignedLine[], said: SignedSwitchesSaid = {}, beside: string[] = []) => signedRows(el, lines, said, app, new Set(beside)) as unknown as Made[];
    const under = (lines: SignedLine[], account: string, said: SignedSwitchesSaid = {}, apart?: boolean) => signedBeside(el, lines, said, app)(account, apart) as unknown as Made[];
    const MAIL: SignedLine = { app: "mail", allowed: true, at: 1 };
    const CHAT: SignedLine = { app: "chat", allowed: false, at: 2 };
    const HEAD = [
        { tag: "div", attrs: { class: "rule" }, kids: [] },
        { tag: "div", attrs: { class: "head" }, kids: [{ tag: "span", attrs: {}, kids: ["Your activity"] }] },
    ];
    const SWITCH = (line: SignedLine, also: boolean) => ({
        tag: "button",
        attrs: { class: `item switch-row signed-row${also ? " also" : ""}`, type: "button", role: "switch", "aria-checked": String(line.allowed), "aria-label": `App ${line.app}: Can see your activity`, "data-do": "signed", "data-app": line.app },
        kids: [
            also ? { tag: "span", attrs: { class: "mark none", "aria-hidden": "true" }, kids: [] } : { tag: "mark", attrs: { of: line.app }, kids: [] },
            also ? { tag: "div", attrs: {}, kids: ["Can see your activity"] } : { tag: "div", attrs: {}, kids: [`App ${line.app}`, { tag: "small", attrs: {}, kids: ["Can see your activity"] }] },
            { tag: "span", attrs: { class: `switch${line.allowed ? " on" : ""}`, "aria-hidden": "true" }, kids: [] },
        ],
    });

    it("no app has a line: no row, not even the group's name", () => {
        expect(alone([])).toEqual([]);
    });
    it("an app that has only this switch: under Home's name for it, a row with the app's mark and name and the switch's words, on or off as its line says", () => {
        expect(alone([MAIL, CHAT])).toEqual([...HEAD, SWITCH(MAIL, false), SWITCH(CHAT, false)]);
    });
    it("an app that has another switch is not listed again here; where every app has, there is no group", () => {
        expect([alone([MAIL, CHAT], {}, ["mail"]), alone([MAIL, CHAT], {}, ["mail", "chat"])]).toEqual([[...HEAD, SWITCH(CHAT, false)], []]);
    });
    it("under an app's other switch: this switch with the same words and no second mark, named for whoever cannot see it; for an app with no line, nothing", () => {
        expect([under([MAIL, CHAT], "chat"), under([MAIL], "chat")]).toEqual([[SWITCH(CHAT, true)], []]);
    });
    it("a line of Home's stands between an app's other switch and this one: this one says whose it is, with the app's mark and name", () => {
        expect(under([MAIL, CHAT], "chat", {}, true)).toEqual([SWITCH(CHAT, false)]);
    });
    it("its line was not written: Home says so under that app's row and under no other, in its own sentence, announced", () => {
        const said: SignedSwitchesSaid = { refused: { app: "chat", why: "unavailable" } };
        const note = { tag: "p", attrs: { class: "said", id: "signed-refused", role: "alert" }, kids: ["Nothing was changed for App chat. This browser is not letting Home keep settings on this device. A private window, or blocked site data, can cause this."] };
        expect([alone([MAIL, CHAT], said), under([MAIL, CHAT], "chat", said), under([MAIL, CHAT], "mail", said)]).toEqual([[...HEAD, SWITCH(MAIL, false), SWITCH(CHAT, false), note], [SWITCH(CHAT, true), note], [SWITCH(MAIL, true)]]);
    });
    it.each(Object.keys(SIGNED_WORDS.whySwitch) as SignedWhy[])("a switch refused as %s: Home's sentence for a switch", (why) => {
        expect(under([CHAT], "chat", { refused: { app: "chat", why } })[1].kids).toEqual([`Nothing was changed for App chat. ${SIGNED_WORDS.whySwitch[why]}`]);
    });
    it("the list could not be read: under Home's name for it, Home's sentence with why, and the press that reads it again; no switch", () => {
        expect(alone([], { failed: { why: "unavailable", retry: () => undefined } })).toEqual([
            ...HEAD,
            { tag: "p", attrs: { class: "said", id: "signed-failed", role: "alert" }, kids: ["The apps that asked could not be listed. This browser is not letting Home keep settings on this device. A private window, or blocked site data, can cause this."] },
            { tag: "button", attrs: { class: "item", type: "button", id: "signed-again", "data-do": "signed-again" }, kids: [{ tag: "div", attrs: {}, kids: ["Try again"] }] },
        ]);
    });
    it("it could not be read for a reason Home has no sentence for: that it could not, and no more", () => {
        expect(alone([], { failed: { why: undefined, retry: () => undefined } })[2].kids).toEqual(["The apps that asked could not be listed."]);
    });
    it("in the rows of the other switches, what stands beside an app's row comes directly under it, before the next app's; it is told where Home's sentence that the row was not turned stands between", () => {
        const rows = backgroundRows(
            el as unknown as Parameters<typeof backgroundRows>[0],
            [
                { app: "mail", on: true, reason: "Fetch new mail", at: 1 },
                { app: "chat", on: false, reason: "Deliver messages", at: 2 },
                { app: "psitube", on: false, reason: "Finish uploads", at: 3 },
            ],
            { refused: { app: "mail", why: "unavailable" } },
            app,
            (account, apart) => under([MAIL, CHAT], account, {}, apart) as unknown as Node[],
        ) as unknown as Made[];
        expect(rows.slice(3).map((row) => `${row.attrs.id ?? row.attrs["data-do"]} ${row.attrs["data-app"] ?? ""} ${row.attrs.class?.includes(" also") ? "under" : ""}`.trim())).toEqual(["background mail", "bg-refused", "signed mail", "background chat", "signed chat under", "background psitube"]);
    });
});
