// HOW MUCH HISTORY THIS DEVICE KEEPS, THE QUESTION AS IT IS DRAWN (signed-keep.tsx), read from the markup React makes
// of it: who asks in the title bar, Home's own words and figures in the body, the two presses, what is said where a
// yes was not taken, and that it takes its turn with Home's other sheet.
//
// Every test here is held against planted faults (signed-keep.faults.mjs): one that no fault turns red is not kept.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import type { SignedAsked, SignedKeepAsked, SignedKeepOver, SignedOver, SignedSaid } from "./hooks";
import { type SheetTurns, sheetTurns } from "./sheet-turns";
import { SIGNED_SHEET, SignedSheet } from "./signed";
import { signedQuestions } from "./signed-core";
import { KEEP_SHEET, KeepSheet } from "./signed-keep";
import { keepQuestions } from "./signed-keep-core";

const MB = 1024 * 1024;
/** What stands between the tags of the element with this id, as the markup has it (still escaped); undefined: there is none. */
const inside = (html: string, id: string) => new RegExp(`<([a-z0-9]+)[^>]* id="${id}"[^>]*>(.*?)</\\1>`).exec(html)?.[2];
/** The opening tag of the element with this id. */
const tagOf = (html: string, id: string) => new RegExp(`<[a-z0-9]+[^>]* id="${id}"[^>]*>`).exec(html)?.[0];
/** An app as the page names it: its account first, then what its listing calls it; the mark's letter is of the listing's name. */
const NAMED = (app: string) => ({ name: `@${app} (the ${app.toUpperCase()} app)`, label: `The ${app}` });
const turn = async () => {
    for (let i = 0; i < 6; ++i) await Promise.resolve();
};
const ASKED: Omit<SignedKeepAsked, "ask" | "app"> = { kind: "dock-signed-keep", session: 4, account: "alice1", was: { keepDays: 0, quota: 0 }, asked: { keepDays: 90, quota: 50 * MB }, removes: { toPruned: 12, toRemembered: 3, bytes: 4_404_019 } };

/** The questions, with the hooks' events and answers in the test's hand, and the sheet's markup now. */
const sheet = (page: { covered?: boolean; turns?: SheetTurns } = {}) => {
    let hear: ((event: SignedKeepAsked | SignedKeepOver) => void) | undefined;
    let clock = 0;
    let says: SignedSaid = { ok: true };
    const asks = (onEvent: (event: SignedKeepAsked | SignedKeepOver) => void) => {
        hear = onEvent;
        return () => undefined;
    };
    // (As a page mounts it: each question is given its place among the dock's sheets before it is kept.)
    const questions = keepQuestions({ signedKeepAsks: page.turns ? page.turns.hearing(KEEP_SHEET, asks) : asks, signedKeepAnswer: () => Promise.resolve(says) }, () => clock);
    page.turns?.follow(KEEP_SHEET, questions);
    questions.start();
    return {
        questions,
        asks: (app: string, ask = 1, more: Partial<SignedKeepAsked> = {}) => hear!({ ...ASKED, ask, app, ...more }),
        later: (ms: number) => void (clock += ms),
        refuses: (why: Exclude<SignedSaid, { ok: true }>["why"]) => void (says = { ok: false, why }),
        html: () => renderToStaticMarkup(createElement(KeepSheet, { questions, app: NAMED, under: () => undefined, covered: page.covered, turns: page.turns })),
    };
};
/** Home's other sheet about the record, with its questions in the test's hand. */
const otherSheet = (turns: SheetTurns) => {
    let hear: ((event: SignedAsked | SignedOver) => void) | undefined;
    const questions = signedQuestions(
        {
            signedAsks: turns.hearing(SIGNED_SHEET, (onEvent: (event: SignedAsked | SignedOver) => void) => {
                hear = onEvent;
                return () => undefined;
            }),
            signedAnswer: () => Promise.resolve({ ok: true }),
        },
        () => 0,
    );
    turns.follow(SIGNED_SHEET, questions);
    questions.start();
    return {
        questions,
        asks: (app: string, ask = 1) => hear!({ kind: "dock-signed-ask", session: 4, ask, app }),
        html: () => renderToStaticMarkup(createElement(SignedSheet, { questions, app: NAMED, under: () => undefined, turns })),
    };
};

describe("the question, as it is drawn", () => {
    it("nobody asks: nothing is drawn", () => {
        expect(sheet().html()).toBe("");
    });
    it("it is drawn in the frame of Home's question about the record, and says which question it is", () => {
        const t = sheet();
        t.asks("activity");
        expect(t.html().startsWith(`<section id="signed-ask" data-asks="keep" role="dialog" aria-modal="true"`)).toBe(true);
    });
    it("the title bar says who asks: the app as Home names it", () => {
        const t = sheet();
        t.asks("activity");
        expect(inside(t.html(), "signed-ask-title")).toBe("@activity (the ACTIVITY app)");
    });
    it("the title bar has the app's mark, its letter of the listing's name", () => {
        const t = sheet();
        t.asks("mail");
        expect(/<header[^>]*><span class="mark"[^>]*>(.)<\/span>/.exec(t.html())?.[1]).toBe("T");
    });
    it("the body asks Home's question", () => {
        const t = sheet();
        t.asks("activity");
        expect(inside(t.html(), "signed-keep-asks")).toBe("Keep less history on this device?");
    });
    it("the sheet is named by who asks and by the question, and described by what changes and what would go", () => {
        const t = sheet();
        t.asks("activity");
        expect([/aria-labelledby="([^"]*)"/.exec(t.html())?.[1], /aria-describedby="([^"]*)"/.exec(t.html())?.[1]]).toEqual(["signed-ask-title signed-keep-asks", "signed-keep-changes signed-keep-today"]);
    });
    it("a line for each setting that changes: the new value stands out, the present one follows it in brackets", () => {
        const t = sheet();
        t.asks("activity");
        expect(inside(t.html(), "signed-keep-changes")).toBe(`<li data-setting="days"><b>Keep for 90 days</b> <span>(now: no limit)</span></li><li data-setting="space"><b>Use at most 50 MB</b> <span>(now: no limit)</span></li>`);
    });
    it("a setting that does not change has no line", () => {
        const t = sheet();
        t.asks("activity", 1, { was: { keepDays: 0, quota: 50 * MB }, asked: { keepDays: 30, quota: 50 * MB } });
        expect(inside(t.html(), "signed-keep-changes")).toBe(`<li data-setting="days"><b>Keep for 30 days</b> <span>(now: no limit)</span></li>`);
    });
    it("what would go today is said after what changes", () => {
        const t = sheet();
        t.asks("activity");
        const html = t.html();
        expect([inside(html, "signed-keep-today"), html.indexOf(`id="signed-keep-changes"`) < html.indexOf(`id="signed-keep-today"`)]).toEqual(["Today 12 transactions would be kept in a shorter form and 3 only as the date they were sent. That frees 4.2 MB.", true]);
    });
    it("a question that is asked for the first time does not say that the figures changed", () => {
        const t = sheet();
        t.asks("activity");
        expect(inside(t.html(), "signed-keep-again")).toBeUndefined();
    });
    it("one that comes again says so in one line, and it is read out", () => {
        const t = sheet();
        t.asks("activity", 2, { again: true });
        const html = t.html();
        expect([inside(html, "signed-keep-again"), tagOf(html, "signed-keep-again")]).toEqual(["The figures changed. Nothing has been removed.", `<p id="signed-keep-again" role="status">`]);
    });
    it("two presses: \"Keep less\" first and the one primary, \"Not now\" quiet", () => {
        const t = sheet();
        t.asks("activity");
        expect([...t.html().matchAll(/<button id="([^"]*)" class="([^"]*)" type="button">([^<]*)<\/button>/g)].map(([, id, cls, says]) => [id, cls, says])).toEqual([
            ["signed-keep-yes", "press", "Keep less"],
            ["signed-keep-no", "press quiet", "Not now"],
        ]);
    });
    it("the × is named Close", () => {
        const t = sheet();
        t.asks("activity");
        expect(tagOf(t.html(), "signed-ask-x")).toBe(`<button id="signed-ask-x" class="ask-x" type="button" aria-label="Close">`);
    });
    it("something else of the page's stands over the stage: the sheet is not drawn", () => {
        const t = sheet({ covered: true });
        t.asks("activity");
        expect(t.html()).toBe("");
    });
});

describe("where a yes was not taken", () => {
    const refused = async (why: Exclude<SignedSaid, { ok: true }>["why"]) => {
        const t = sheet();
        t.asks("activity");
        t.refuses(why);
        t.later(2000);
        t.questions.answer("yes");
        await turn();
        return t.html();
    };
    it("the sheet says that nothing changed, and why, in Home's own sentence", async () => {
        expect(inside(await refused("unavailable"), "signed-keep-refused")).toBe("Your history is kept as it was. This browser is not letting Home keep settings on this device. A private window, or blocked site data, can cause this.");
    });
    it("where no answer came, the sentence asks for nothing that the sheet has no press for", async () => {
        expect(inside(await refused("no-answer"), "signed-keep-refused")).toBe("Your history is kept as it was. No answer came. Close this, then choose again in the app.");
    });
    it("that is read out, and the sheet is described by it", async () => {
        const html = await refused("not-signed-in");
        expect([tagOf(html, "signed-keep-refused"), /aria-describedby="([^"]*)"/.exec(html)?.[1]]).toEqual([`<p id="signed-keep-refused" role="alert">`, "signed-keep-refused"]);
    });
    it("its one press is \"Close\", drawn as a primary press that takes a press at once; the question and its two answers are gone", async () => {
        const html = await refused("not-asked");
        expect([[...html.matchAll(/<button id="([^"]*)" class="([^"]*)" type="button">([^<]*)<\/button>/g)].map(([, id, cls, says]) => [id, cls, says]), /<div class="([^"]*)"><button id="signed-keep-done"/.exec(html)?.[1], inside(html, "signed-keep-asks")]).toEqual([[["signed-keep-done", "press", "Close"]], "row done", undefined]);
    });
    it("who asked is still in the title bar", async () => {
        expect(inside(await refused("unavailable"), "signed-ask-title")).toBe("@activity (the ACTIVITY app)");
    });
});

describe("one sheet of Home's at a time", () => {
    it("another sheet's question came first: this one waits, not drawn", () => {
        const turns = sheetTurns();
        const [other, t] = [otherSheet(turns), sheet({ turns })];
        other.asks("explorer");
        t.asks("activity");
        expect([other.html().includes(`id="signed-ask-allow"`), t.html()]).toEqual([true, ""]);
    });
    it("when that one is done with, this one is drawn", async () => {
        const turns = sheetTurns();
        const [other, t] = [otherSheet(turns), sheet({ turns })];
        other.asks("explorer");
        t.asks("activity");
        other.questions.answer("closed");
        await turn();
        expect([other.html(), inside(t.html(), "signed-keep-asks")]).toEqual(["", "Keep less history on this device?"]);
    });
});
