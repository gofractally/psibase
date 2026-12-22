// Starting with new settings (settings-anew.ts): what one press does, with the page, the person and the settings
// played; and Home's question as a dialog, with the dialog played.
import { describe, expect, it } from "vitest";

import { type AnewAt, anewPress, askAnew } from "./settings-anew";
import { ANEW_ASK, ANEW_NO, ANEW_YES } from "./settings-rows";

/** A promise and what settles it. */
const waited = <T>() => {
    let settle!: { yes: (value: T) => void; no: (why: Error) => void };
    const promise = new Promise<T>((yes, no) => (settle = { yes, no }));
    return { promise, ...settle };
};
type Did = "written" | "changed" | "not-offered";
/** A page: its settings (offered or not; what the write answers), the person's answer, and what was said and drawn. */
const page = (offered = true) => {
    const p = {
        offered,
        asked: 0,
        writes: 0,
        said: [] as (string | undefined)[],
        /** Whether the press said it was busy, each time Settings was drawn. */
        drawn: [] as boolean[],
        answer: waited<boolean>(),
        write: waited<Did>(),
        mine: undefined as ReturnType<AnewAt["settings"]>,
    };
    p.mine = {
        get anewOffered() {
            return p.offered;
        },
        anew: () => (p.writes++, p.write.promise),
    };
    const press = anewPress({
        settings: () => p.mine,
        ask: () => (p.asked++, p.answer.promise),
        say: (words) => void p.said.push(words),
        draw: () => void p.drawn.push(press.busy),
    });
    return { p, press };
};

describe("the press that starts with new settings", () => {
    it("asks Home's question first, and writes nothing until the person said yes", async () => {
        const { p, press } = page();
        // (A write, were one sent, would be taken.)
        p.write.yes("written");
        const over = press.press();
        await Promise.resolve();
        expect([p.asked, p.writes, p.drawn, press.busy]).toEqual([1, 0, [], false]);
        p.answer.yes(false);
        await over;
        expect([p.asked, p.writes, p.said, p.drawn, press.busy]).toEqual([1, 0, [], [], false]);
    });

    it("after a yes: ONE write; while it is on its way the press is drawn busy; once written nothing more is said", async () => {
        const { p, press } = page();
        const over = press.press();
        p.answer.yes(true);
        await p.answer.promise;
        await Promise.resolve();
        expect([p.writes, p.drawn, press.busy]).toEqual([1, [true], true]);
        p.write.yes("written");
        await over;
        expect([p.writes, p.said, p.drawn, press.busy]).toEqual([1, [undefined], [true, false], false]);
    });

    it("somebody wrote meanwhile: one line says so; it could not be done: one line says why; either way the press is there again", async () => {
        const changed = page();
        changed.p.answer.yes(true);
        changed.p.write.yes("changed");
        await changed.press.press();
        expect([changed.p.said, changed.p.drawn]).toEqual([["Your settings were changed from somewhere else just now, so nothing was started anew. They are shown as they are."], [true, false]]);
        const failed = page();
        failed.p.answer.yes(true);
        failed.p.write.no(new Error("The vault is locked."));
        await failed.press.press();
        expect([failed.p.said, failed.p.drawn, failed.press.busy]).toEqual([["New settings were not started: The vault is locked."], [true, false], false]);
    });

    it("where it is not offered, or no settings are open, a press asks nothing", async () => {
        const not = page(false);
        const none = page();
        none.p.mine = undefined;
        // (Whoever were asked would say yes, and a write would be taken.)
        for (const { p } of [not, none]) {
            p.answer.yes(true);
            p.write.yes("written");
        }
        await Promise.allSettled([not.press.press(), none.press.press()]);
        expect([not.p.asked, not.p.writes, none.p.asked, none.p.writes]).toEqual([0, 0, 0, 0]);
    });

    it("a second press while the question stands, or while the write is on its way, is no second question and no second write", async () => {
        const { p, press } = page();
        const first = press.press();
        const second = press.press();
        expect(p.asked).toBe(1);
        p.answer.yes(true);
        await p.answer.promise;
        await Promise.resolve();
        const third = press.press();
        expect([p.asked, p.writes]).toEqual([1, 1]);
        p.write.yes("written");
        await Promise.all([first, second, third]);
        // Once it is over the press is taken again.
        p.answer = waited<boolean>();
        const again = press.press();
        p.answer.yes(false);
        await again;
        expect([p.asked, p.writes]).toEqual([2, 1]);
    });

    it("a yes that comes once it is no longer offered, or once another account's settings are open, writes nothing", async () => {
        const gone = page();
        const one = gone.press.press();
        gone.p.offered = false;
        const other = page();
        const two = other.press.press();
        other.p.mine = { anewOffered: true, anew: () => Promise.reject(new Error("another account's")) };
        // (A write, were one sent, would be taken.)
        for (const { p } of [gone, other]) {
            p.answer.yes(true);
            p.write.yes("written");
        }
        await Promise.all([one, two]);
        expect([gone.p.writes, gone.p.said, gone.p.drawn, other.p.writes, other.p.said, other.p.drawn]).toEqual([0, [], [], 0, [], []]);
    });

    it("what a write says once another account's settings are open is said to nobody", async () => {
        const { p, press } = page();
        const over = press.press();
        p.answer.yes(true);
        await p.answer.promise;
        await Promise.resolve();
        p.mine = undefined;
        p.write.yes("changed");
        await over;
        const failed = page();
        const two = failed.press.press();
        failed.p.answer.yes(true);
        await failed.p.answer.promise;
        await Promise.resolve();
        failed.p.mine = undefined;
        failed.p.write.no(new Error("late"));
        await two;
        expect([p.said, p.drawn, failed.p.said, failed.p.drawn]).toEqual([[], [true, false], [], [true, false]]);
    });

    it("a question that could not be put writes nothing, and the press is taken again", async () => {
        const { p, press } = page();
        p.answer.no(new Error("no question"));
        p.write.yes("written");
        await expect(press.press()).rejects.toThrow("no question");
        p.answer = waited<boolean>();
        p.answer.yes(true);
        await press.press();
        expect([p.asked, p.writes]).toEqual([2, 1]);
    });
});

/** A dialog, played: what it was made of, whether it is up, and its listeners. */
class Played {
    inPage = false;
    up = false;
    removed = false;
    heard = new Map<string, ((event: unknown) => void)[]>();
    constructor(
        readonly tag: string,
        readonly attrs: Record<string, string>,
        readonly kids: unknown[],
    ) {}
    addEventListener(type: string, fn: (event: unknown) => void) {
        this.heard.set(type, [...(this.heard.get(type) ?? []), fn]);
    }
    showModal() {
        // (As the platform has it: only a dialog that is in the page can be shown.)
        if (!this.inPage) throw new Error("the dialog is not in the page");
        this.up = true;
    }
    close() {
        this.up = false;
        for (const fn of this.heard.get("close") ?? []) fn({});
    }
    remove() {
        this.removed = true;
    }
    /** A key pressed in it: whether the dialog kept it from what is under it. */
    key(key: string) {
        let kept = false;
        for (const fn of this.heard.get("keydown") ?? []) fn({ key, stopPropagation: () => void (kept = true) });
        return kept;
    }
    /** A press on what `does` names (undefined: on something of the dialog that is no press). */
    press(does: string | undefined) {
        const target = { closest: () => (does === undefined ? null : { getAttribute: () => does }) };
        for (const fn of this.heard.get("click") ?? []) fn({ target });
    }
}
const asking = () => {
    const put: Played[] = [];
    const el = ((tag: string, attrs: Record<string, string> = {}, ...kids: unknown[]) => new Played(tag, attrs, kids)) as never;
    const answer = askAnew(el, { body: { append: (node: Played) => void ((node.inPage = true), put.push(node)) } } as never);
    return { answer, question: put[0], put };
};
/** What the question has answered by now: it answers as it closes, and waits for nothing more. */
const byNow = (answer: Promise<boolean>) => Promise.race([answer, Promise.resolve("not answered" as const)]);

describe("Home's question, as a dialog", () => {
    it("is put in the page and shown over everything; a press of its yes answers yes and takes it away", async () => {
        const { answer, question, put } = asking();
        expect([put.length, question.tag, question.attrs.id, question.up, question.removed]).toEqual([1, "dialog", ANEW_ASK, true, false]);
        question.press(ANEW_YES);
        expect([await byNow(answer), question.up, question.removed]).toEqual([true, false, true]);
    });

    it("Cancel answers no; so does whatever else closes it (Escape); a press on anything else of it answers nothing", async () => {
        const cancelled = asking();
        cancelled.question.press(ANEW_NO);
        const escaped = asking();
        escaped.question.press(undefined);
        escaped.question.press("look-dark");
        expect(escaped.question.up).toBe(true);
        escaped.question.close();
        expect([await byNow(cancelled.answer), cancelled.question.up, cancelled.question.removed, await byNow(escaped.answer), escaped.question.removed]).toEqual([false, false, true, false, true]);
    });

    it("Escape is the question's own while it stands: nothing under it hears the key; any other key is heard as ever", () => {
        const { question } = asking();
        expect([question.key("Escape"), question.key("Enter"), question.key("a")]).toEqual([true, false, false]);
    });
});
