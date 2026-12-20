// HOME · THE MOCK'S QUESTION OF ANOTHER APP (launcher-mock.tsx): an app's page makes a call that needs another app's
// answer, and Home puts that app's own page up in its window over the app that asked. WHAT HOME DOES WITH EACH REQUEST,
// HOW A QUESTION ENDS AND WHAT THE BAR SAYS is Home's own rule, run here as Home's page runs it (question-ends.ts), and
// the bar and the cover are drawn and placed by what Home's page draws and places them with (question-window.ts),
// under Home's own style sheet. The window's frame is put together here as index.html has it.
//
// THE MOCK'S OWN: the page of the app that asks (a stand-in: an amount, "Withdraw", and under them what each of its
// calls was answered, AS THE PAGE WAS HANDED IT: the supervisor's part is played here, and hands the page the dock's
// word and nothing else); and the owning app's page in the window (a sample: its presses do nothing here).
//
// THE STATES (a fragment of the address; `-long` for the longest account there is and a long name):
//   #question            the app that asks is in front, and has asked nothing yet
//   #question-bar        its second question at once: the window is up WITH the bar's offer to block the app
//   #question-bar-long   the same, long
//   #question-reasons    the page of the app that asks lists, for each of the four ways a question ends with nothing
//                        decided, the word it is handed
//   #question-blocked    the account blocked the app that asks, and it has asked nothing since the page loaded: its
//                        first press brings the dock's one line over it, with "Allow again"
//   #question-blocked-long  the same, long
import type { Undecided } from "@psibase/common-lib/messaging";

import { askingWords } from "./arrive";
import { type Question, questionEnds } from "./question-ends";
import "./question-mock.css";
import { blockedLine, coverStage, offerBar, placeBar } from "./question-window";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

export type QuestionMockDeps = {
    el: El;
    mark(account: string, label: string): Node;
    nameOf(app: string): string;
    /** The app in front; undefined: one of Home's own screens. */
    front(): string | undefined;
    /** The stand-in for the app's page, while the app is open. */
    frame(app: string): HTMLElement | undefined;
    /** The app is brought to the front (and opened, where it is not). */
    show(app: string): void;
    /** The stage's children the mock draws its own sheets in: never under the window's cover. */
    free: readonly string[];
    /** The mock draws everything as it is now (this file's `draw` is part of that). */
    draw(): void;
};

/** The app whose page asks, and the app whose answer its call needs. */
const ASKER = "exchange";
const LONG_ASKER = "tool-library-cooperative";
const OWNER = "tokens";
/** The owning app's own page, as a sample: its own words and its own presses, in its own frame. */
const OWNER_PAGE = `<!doctype html><meta name="color-scheme" content="dark light"><body style="margin:0;padding:16px;font:14px/1.45 system-ui,sans-serif"><p style="margin:0 0 4px;font-weight:600">Send 25.0000 PSI?</p><p style="margin:0 0 14px;opacity:.75">From your balance, to the exchange's own account.</p><button type="button" style="padding:8px 14px;border-radius:8px;border:0;background:#2563eb;color:#fff;font:inherit">Approve</button> <button type="button" style="padding:8px 14px;border-radius:8px;border:1px solid #8884;background:none;color:inherit;font:inherit">Decline</button></body>`;
const OWNER_PAGE_TALL = 150;

/** What the page of the app that asks says for each word it is handed: ITS OWN WORDS, calm, and never the failure's text. */
const PAGE_SAYS: Record<Undecided, string> = {
    closed: "Nothing was sent. Withdraw when you are ready.",
    busy: "Answer the question that is open first, then withdraw.",
    blocked: "Home is blocking this app's requests. You can allow them again in Home's Settings.",
    "cannot-show": "The wallet's question could not be shown. Try again.",
};
/** The four ways, as the page that lists them says each. */
const WAYS: [how: Undecided, said: string][] = [
    ["closed", "The person closed the question"],
    ["busy", "Another question was up"],
    ["blocked", "The person blocked this app's requests"],
    ["cannot-show", "The question could not be shown"],
];

/**
 * THE WORD EACH WAY ENDS IN, by Home's own rule: a question of `asker`'s page is ended in that way, in a run of the
 * rule beside the one the page shows, and what the rule said of it is the answer. Nothing is drawn for it.
 */
const wordFor = (way: Undecided, asker: string): Undecided | undefined => {
    const at = { up: undefined as Question | undefined, front: asker as string | undefined, asks: undefined as Record<string, boolean> | undefined, now: 0 };
    let word: Undecided | undefined;
    const rule = questionEnds<Question>({
        up: () => at.up,
        front: () => at.front,
        loaded: () => true,
        mayShow: () => true,
        asks: () => at.asks,
        putAsks: (asks) => void (at.asks = asks),
        now: () => at.now,
        show: (asked) => void (at.up = asked),
        takeDown: () => void (at.up = undefined),
        undecided: (asked, how) => void (asked.request === "x" && (word = how)),
        draw: () => undefined,
    });
    const of = (request: string): Question => ({ app: OWNER, request, askerApp: asker, channel: `${asker}:1:main` });
    if (way === "closed") {
        rule.arrives(of("x"));
        rule.closed();
    } else if (way === "busy") {
        rule.arrives(of("first"));
        rule.arrives(of("x"));
    } else if (way === "blocked") {
        // (Its second question at once, and the person's press on Block.)
        rule.arrives(of("first"));
        rule.closed();
        rule.arrives(of("x"));
        rule.block();
    } else {
        at.front = undefined;
        rule.arrives(of("x"));
    }
    return word;
};

export const questionMock = (m: QuestionMockDeps) => {
    const { el } = m;
    const $ = (id: string) => document.getElementById(id);
    /** One of this file's states is what the page shows; and which app asks in it. */
    let on = false;
    let asker = ASKER;
    let reasons = false;
    let up: Question | undefined;
    /** The account's word on each app's requests: the mock's own memory. */
    let asks: Record<string, boolean> | undefined;
    /** The calls the asking page made, and what each was answered: the word it was handed, or nothing yet. */
    let calls: { request: string; how?: Undecided }[] = [];
    let seenFront: string | undefined;
    let barIs = "";
    /** The window and the bar this file put in the page. */
    let made: HTMLElement[] = [];

    const rule = questionEnds<Question>({
        up: () => up,
        front: m.front,
        loaded: (app) => !!m.frame(app),
        mayShow: () => true,
        asks: () => asks,
        putAsks: (next) => void (asks = next),
        now: () => Date.now(),
        show: (asked) => {
            const ask = $("ask");
            const body = $("ask-body");
            if (!ask || !body) return;
            up = asked;
            const words = askingWords({ app: asked.app, name: m.nameOf(asked.app), asker: { app: asked.askerApp, name: m.nameOf(asked.askerApp) } });
            $("ask-mark")?.replaceChildren(m.mark(asked.app, m.nameOf(asked.app)));
            ($("ask-app") as HTMLElement).textContent = words.app;
            ($("ask-why") as HTMLElement).textContent = words.why;
            $("ask-x")?.setAttribute("aria-label", words.close);
            ask.style.setProperty("--ask-h", `${OWNER_PAGE_TALL}px`);
            body.replaceChildren(el("iframe", { title: words.title, srcdoc: OWNER_PAGE }));
            // (As Home's page: what is under the window takes no press and no key, and the window's title bar has the keys.)
            const stage = $("stage");
            if (stage) coverStage(stage, true, m.free);
            ask.hidden = false;
            ask.querySelector<HTMLElement>("header")?.focus({ preventScroll: true });
        },
        takeDown: () => {
            up = undefined;
            const stage = $("stage");
            if (stage) coverStage(stage, false, m.free);
            $("ask-body")?.replaceChildren();
        },
        // (The supervisor's part: the page that asked is handed the dock's word with its call's failure, and nothing else.)
        undecided: (asked, how) => {
            const call = calls.find((one) => one.request === asked.request);
            if (call) call.how = how;
        },
        draw: () => m.draw(),
    });

    /** The asking page's press on "Withdraw": a call of its own, which needs the wallet's answer. */
    const call = () => {
        const request = `r${calls.length + 1}`;
        calls.push({ request });
        rule.arrives({ app: OWNER, request, askerApp: asker, channel: `${asker}:1:main` });
        m.draw();
    };

    /** The page of the app that asks: put together once in the app's stand-in, and what its calls were answered drawn as it is now. */
    const drawAsker = () => {
        const frame = m.frame(asker);
        if (!frame) return;
        let page = frame.querySelector<HTMLElement>("#mock-asker");
        if (!page) {
            page = el(
                "section",
                { id: "mock-asker" },
                el("label", { for: "mock-amount" }, "Amount"),
                el("input", { id: "mock-amount", type: "text", inputmode: "decimal", value: "25", autocomplete: "off" }),
                el("button", { class: "press", type: "button", id: "mock-withdraw" }, "Withdraw"),
                el("p", { id: "mock-status", role: "status" }),
                el("ol", { id: "mock-calls", "aria-label": "What each call of this page was answered" }),
                el("table", { id: "mock-reasons" }),
            );
            frame.prepend(page);
        } else if (frame.firstElementChild !== page) frame.prepend(page);
        const last = calls.at(-1);
        (page.querySelector("#mock-status") as HTMLElement).textContent = !last ? "" : last.how ? PAGE_SAYS[last.how] : "Waiting for your answer in the wallet's question.";
        page.querySelector("#mock-calls")?.replaceChildren(
            ...calls.map((one, n) => el("li", { "data-request": one.request, "data-undecided": one.how ?? "" }, `Withdraw ${n + 1}: `, one.how ? el("code", {}, `undecided: "${one.how}"`) : "held for the wallet's question")),
        );
        const table = page.querySelector<HTMLElement>("#mock-reasons");
        if (!table) return;
        table.hidden = !reasons;
        if (reasons && !table.childElementCount)
            table.replaceChildren(
                el("caption", {}, "What this page is handed when the wallet's question ends with nothing decided"),
                el("thead", {}, el("tr", {}, el("th", {}, "How it ended"), el("th", {}, "The word"), el("th", {}, "What this page says"))),
                el(
                    "tbody",
                    {},
                    ...WAYS.map(([way, said]) => {
                        const word = wordFor(way, asker);
                        return el("tr", { "data-way": way, "data-undecided": word ?? "" }, el("td", {}, said), el("td", {}, el("code", {}, word ? `undecided: "${word}"` : "nothing")), el("td", {}, word ? PAGE_SAYS[word] : ""));
                    }),
                ),
            );
    };

    return {
        /** The state the fragment names; one that names none of this file's: what was up of them is gone. */
        state(hash: string) {
            const [, word, long] = /^#question(-bar|-reasons|-blocked)?(-long)?$/.exec(hash) ?? [];
            const stage = $("stage");
            if (up && stage) coverStage(stage, false, m.free);
            for (const one of made) one.remove();
            made = [];
            // (As a page loaded anew: nothing was said of any app yet.)
            rule.forget();
            up = undefined;
            asks = undefined;
            calls = [];
            barIs = "";
            on = /^#question/.test(hash) && !!stage;
            // (The stand-in page is drawn small in these states: what it says of its calls is in sight under the window.)
            document.documentElement.toggleAttribute("data-question-on", on);
            if (!on || !stage) return;
            asker = long ? LONG_ASKER : ASKER;
            reasons = word === "-reasons";
            // (The window's frame, as index.html has it; and the dock's bar at its own place, after the stage.)
            made = [
                el(
                    "section",
                    { id: "ask", hidden: "", role: "dialog", "aria-modal": "true", "aria-labelledby": "ask-app", "aria-describedby": "ask-why" },
                    el("header", { tabindex: "-1" }, el("span", { id: "ask-mark" }), el("div", { class: "grow" }, el("b", { id: "ask-app" }), el("small", { id: "ask-why" })), el("button", { class: "ask-x", id: "ask-x", type: "button", "data-do": "ask-close" }, "×")),
                    el("div", { id: "ask-body" }),
                ),
                el("div", { id: "bar", hidden: "" }),
            ];
            stage.append(made[0]);
            stage.after(made[1]);
            m.frame(asker)?.querySelector("#mock-asker")?.remove();
            m.show(asker);
            seenFront = m.front();
            // (The account's own word, from its settings: the app that asks is blocked.)
            if (word === "-blocked") asks = { [asker]: false };
            if (word === "-bar") {
                // (Its question, closed by the person, and its next one at once: Home's own two seconds are not over.)
                call();
                rule.closed();
                call();
            }
            m.draw();
        },
        /** Part of the mock's draw: the window, the bar and the asking page, as they are now. */
        draw() {
            const [ask, bar, stage] = [$("ask"), $("bar"), $("stage")];
            if (!on || !ask || !bar || !stage) return;
            const front = m.front();
            // (As Home's page says it when the person goes somewhere: `show`, `showDesktop`.)
            const went = front !== seenFront;
            seenFront = front;
            if (went) rule.goes(front);
            // (And as Home's page says it at every draw: a question is up only while the app that asked is in front.)
            rule.seen(front);
            ask.hidden = !up;
            const narrow = document.body.dataset.width === "narrow";
            const said = rule.bar();
            // (Drawn again only when it says something else: a press on its way in it is not cut off.)
            const is = said ? `${said.kind} ${said.askerApp} ${narrow}` : "";
            const named = said ? { app: said.askerApp, name: m.nameOf(said.askerApp) } : undefined;
            if (is !== barIs) bar.replaceChildren(...(!said || !named ? [] : said.kind === "offer" ? offerBar(el, named, narrow) : said.kind === "blocked" ? blockedLine(el, named, narrow) : []));
            barIs = is;
            bar.hidden = !said;
            placeBar(bar, ask, stage, !ask.hidden && !bar.hidden);
            drawAsker();
            document.documentElement.dataset.question = JSON.stringify({ up: up?.request ?? null, asks: asks ?? {}, calls: calls.map((one) => one.how ?? null) });
        },
        /** A press in the page: true where it was one of this file's. */
        click(target: Element): boolean {
            if (!on) return false;
            if (target.closest("#mock-withdraw")) return call(), true;
            const press = target.closest<HTMLElement>("#ask [data-do], #bar [data-do]");
            const pressed = press?.dataset.do;
            if (pressed === "ask-close") rule.closed();
            else if (pressed === "block-yes") rule.block();
            else if (pressed === "block-no") rule.notNow();
            else if (pressed === "asks-allow" && press?.dataset.app) rule.allow(press.dataset.app);
            else return false;
            return true;
        },
        /**
         * A press anywhere in the page, heard after it was acted on: one that is not in the dock's bar takes the line
         * over a blocked app away. NOT ONE INSIDE AN APP'S OWN PAGE: on a network that page is another site's in a
         * frame, and its presses are not the dock's to see (here it is a stand-in in this document).
         */
        pressed(event: MouseEvent) {
            const bar = $("bar");
            const path = event.composedPath();
            if (!on || !bar || path.includes(bar) || path.some((node) => node instanceof Element && node.classList.contains("mock-frame"))) return;
            rule.pressedElsewhere();
        },
        /** A key in the page: true where it was this file's (Escape: the bar's offer first, then the window). */
        key(event: KeyboardEvent): boolean {
            return on && event.key === "Escape" && rule.escape(true);
        },
    };
};
