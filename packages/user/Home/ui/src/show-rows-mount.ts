// STORED ACTIONS THAT AN APP'S PAGE HAS SHOWN: HOME'S ROWS, IN A DOCUMENT. The rule is show-rows.ts; this file is
// the document's part of it and DECIDES NOTHING: it draws the rows of the page in front from the rule's picture,
// hears the press on a row, makes and takes away the owners' frames to match the rule's list, hands each frame's
// load and what its page says to the rule, and says how tall the rows are. It notes how far a row's list was
// scrolled when the row was opened, for the rule's word on moving that list; and where a draw takes what held the
// keyboard out of the document (a row's button, an owner's page), it puts the keyboard on the button the rule names.
// ONLY THERE: a list that goes to the back stays in the document, not displayed, so the rule is not asked then, nor
// when that list comes to the front again. Nothing here notes what held the keyboard in such a list or gives the
// keyboard back to it: where the keyboard is from then on is the browser's.
// Everything of the browser and of Home is handed in (`ShowRowsDeps`), so that Home's page and the dummy page run
// this same file: the dummy page hands in stand-ins (show-rows-mock.ts).
//
// WHAT IS DRAWN, in the element handed in (dock.css, "stored actions"): one list for each page that has rows, and
// only the list of the page in front is shown. EACH LIST SCROLLS BY ITSELF: where a page's rows were scrolled to is
// that page's own while another page's list is the one shown. THAT IS THE BROWSER'S DOING, not this file's: a list
// that is not displayed is given its place back when it is shown again, and nothing here notes or restores it; it
// is so in the two engines the walk runs in. A row is ONE LINE: the owner's picture, the rule's line, and on a row
// that opens the turn that says so. A row that opens is one button, the whole line; a row that opens nothing is no
// button. Under the line of an open row: a bar while its page has not said hello; the rule's sentence where its
// page failed; else the owner's own page in its frame. A FRAME IS NEVER MOVED IN THE DOCUMENT (a frame that is
// moved loads again): a row's element stays where it is while the rule calls it the same one (show-rows.ts
// `elementOf`: its ticket, its owner and its kind), and a row whose kind is another is made again in its place.
import {
    type FrameDid,
    ROW_FRAME,
    type RowPicture,
    type ShowCame,
    type ShowFrame,
    allGone,
    bringsToSight,
    elementOf,
    frameLoaded,
    frameSaid,
    framesOf,
    keysGoTo,
    knowsOf,
    noRows,
    pageFailed,
    pageGone,
    pageGreeted,
    pictureOf,
    rowPressed,
    ruledAgain,
    showCame,
    showOver,
    waitOver,
} from "./show-rows";
import { type Slot, slotMade } from "./slot";
import type { Known } from "./what-goes";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

export type ShowRowsDeps = {
    /** The rows' element, in the stage. Everything drawn here is in it. */
    on: HTMLElement;
    el: El;
    /** An app's picture, as Home draws an app everywhere. */
    mark(app: string): Node;
    /** What the app's listing calls it, as Home knows it; "": it knows none. */
    name(app: string): string;
    /**
     * Whether the account's own list is read since Home started as it, and what Home knows now of the reasons a page
     * may be framed by: the two `knowsOf` is handed (show-rows.ts). THE MOUNT ASKS FOR BOTH ANEW AT EACH OF ITS THREE
     * ASKERS (a press of a row, a show that comes, the word that what Home may frame changed), hands them to the rule
     * for that one event and keeps neither: what is handed here is read when it is asked. Between two askers the rows
     * are what the rule last made of them.
     */
    listRead(): boolean;
    known(): Known;
    /** Home's clock (ms). */
    now(): number;
    /** The page in front, by Home's number for it. Undefined: no app's page is. */
    front(): number | undefined;
    /** The origin of an app's pages. */
    origin(app: string): string;
    /** A fresh random word, for one load. */
    word(): string;
    /** A FRAME WAS MADE for an open row and is not in the document yet: it is given its page. */
    start(frame: HTMLIFrameElement, made: ShowFrame): void;
    /** THE FRAME WAS TAKEN AWAY: what was kept for it is let go. */
    gone(frame: HTMLIFrameElement, made: ShowFrame): void;
    /** Something is said to the frame's page, for a document of `origin` only. */
    post(frame: HTMLIFrameElement, said: unknown, origin: string): void;
    /** Home's wait for a frame's hello begins: `over` is called when it has run out. */
    wait(over: () => void): void;
    /** THE FRAME'S PAGE WAS GREETED: Home's answer to its hello is said to it. */
    hello(frame: HTMLIFrameElement, made: ShowFrame): void;
    /** How tall the rows are now (px; 0: none are drawn). The frame of the page in front ends where they begin. */
    tall(px: number): void;
};

/** A frame there is: what it is for, its element in its holder, its slot, and how far its row's list was scrolled when the row was opened. */
type Framed = { made: ShowFrame; frame: HTMLIFrameElement; holder: HTMLElement; slot: Slot; placed: number };

export const mountShowRows = (deps: ShowRowsDeps) => {
    const { on, el } = deps;
    let state = noRows();
    /** The frames there are, by load. */
    const frames = new Map<number, Framed>();
    /** What Home knows now, as the rule is handed it. */
    const knowing = () => ({ listRead: deps.listRead(), known: deps.known() });

    /** A row's element: its line (a button where the row opens), the bar, and the sentence under the line. */
    const rowEl = (row: RowPicture, key: string): HTMLElement => {
        // (An owner Home cannot name has no app's picture: a blank one.)
        const inside = [row.app ? deps.mark(row.app) : el("span", { class: "mark plain", "aria-hidden": "true" }), el("span", { class: "show-words" })];
        const line = row.at ? el("button", { class: "show-line", type: "button" }, ...inside, el("span", { class: "show-turn", "aria-hidden": "true" }, "›")) : el("div", { class: "show-line" }, ...inside);
        // (The sentence's place is a status region, in the document from the row's first drawing and empty until there is a sentence.)
        return el("div", { class: "show-row", "data-ticket": row.ticket.toString(), "data-key": key }, line, el("div", { class: "show-wait", "aria-hidden": "true" }, el("i")), el("p", { class: "show-under", role: "status" }));
    };

    /** The frame of an open row is made, with its slot, and put under the row's line. */
    const make = (made: ShowFrame, row: Element | null): Framed => {
        // (As an approval page's frame: given no press and no key until its hello is taken.)
        const frame = el("iframe", { sandbox: "allow-scripts allow-same-origin allow-forms", title: made.title, inert: "" });
        const holder = el("div", { class: "show-page" }, frame);
        holder.style.height = `${ROW_FRAME.least}px`;
        const one: Framed = { made, frame, holder, slot: slotMade(deps.word(), made.path), placed: 0 };
        frames.set(made.load, one);
        frame.addEventListener("load", () => did(one, frameLoaded(one.slot)));
        deps.start(frame, made);
        row?.append(holder);
        // (The wait begins as the frame is made: a frame that never loads has an end too.)
        deps.wait(() => {
            state = waitOver(state, made.load);
            draw();
        });
        return one;
    };

    /** The list a frame's row is in (a frame's holder is under its row's line). None: the frame is out of the document. */
    const listOf = (one: Framed) => one.holder.parentElement?.parentElement;

    /**
     * What of the rows holds the keyboard: the element, its row's list, the row's place in it and the row's ticket,
     * and whether the row's button holds it ("line") or the owner's page under its line ("page"). Undefined: nothing
     * of the rows.
     */
    const keysAt = () => {
        const node = on.ownerDocument.activeElement;
        const row = node?.closest<HTMLElement>(".show-row");
        const list = row?.parentElement;
        return node && row && list ? { node, list, at: [...list.children].indexOf(row), ticket: BigInt(row.dataset.ticket ?? ""), held: node.matches("iframe") ? ("page" as const) : ("line" as const) } : undefined;
    };

    /** The document is made to say what the rule says now. */
    const draw = (): void => {
        const keys = keysAt();
        const want = framesOf(state);
        // (A frame is there only while its row is open and its page waits or is shown.)
        for (const [load, one] of frames) {
            if (want.some((made) => made.load === load)) continue;
            frames.delete(load);
            one.holder.remove();
            deps.gone(one.frame, one.made);
        }
        const front = deps.front();
        for (const list of [...on.children]) if (!state.pages.some((shown) => String(shown.page) === (list as HTMLElement).dataset.page)) list.remove();
        for (const shown of state.pages) {
            const list = on.querySelector<HTMLElement>(`:scope > [data-page="${shown.page}"]`) ?? on.appendChild(el("div", { class: "shows-of", "data-page": String(shown.page) }));
            list.hidden = shown.page !== front;
            const picture = pictureOf(state, shown.page, deps.name);
            picture.forEach((row, i) => {
                const key = elementOf(row);
                const was = list.children[i] as HTMLElement | undefined;
                const at = was?.dataset.key === key ? was : rowEl(row, key);
                if (was && was !== at) was.replaceWith(at);
                else if (!was) list.append(at);
                // ("": the row opens nothing, and is drawn as not offered.)
                at.dataset.at = row.at ?? "";
                const [line, bar, under] = [...at.children] as HTMLElement[];
                (line.children[1] as HTMLElement).textContent = row.line;
                if (row.at) line.setAttribute("aria-expanded", String(row.at !== "closed"));
                // (The bar has no words: a row whose page Home waits for carries `aria-busy`, and stops carrying it
                // before the words of a sentence are written under its line.)
                if (row.at === "waiting") at.setAttribute("aria-busy", "true");
                else at.removeAttribute("aria-busy");
                bar.hidden = row.at !== "waiting";
                // (The sentence's place is there before its words: never hidden, with nothing in it while there is
                // no sentence, and written only when the words are other words, so that a draw that changes nothing
                // of the sentence changes nothing of the region. These lines set the element and its attributes;
                // what a screen reader says of them is not held by them.)
                const words = row.under ?? "";
                if (under.textContent !== words) under.textContent = words;
            });
            while (list.children.length > picture.length) list.lastElementChild?.remove();
        }
        const fresh = want.filter((made) => !frames.has(made.load)).map((made) => make(made, on.querySelector(`:scope > [data-page="${made.page}"] > [data-ticket="${made.ticket}"]`)));
        on.hidden = ![...on.children].some((list) => !(list as HTMLElement).hidden);
        deps.tall(on.hidden ? 0 : on.offsetHeight);
        // (What held the keyboard is out of the document now, a row's button made again or an owner's page taken:
        // the rule says which row's button takes the keyboard, if any. The list is not moved to that button: where the
        // person scrolled to is theirs also when the keyboard is handed over at an event that is not theirs. SO THE
        // KEYBOARD MAY REST ON A BUTTON THAT IS OUT OF SIGHT, AND THAT IS A CHOICE. Nothing here brings that button
        // into sight, and the person's next key that goes from control to control is no promise of it: a browser
        // shows the control the keyboard COMES TO, which is another control than that button, and from the last
        // row's button, where no page is shown under its line, the forward key leaves the rows. That button is shown
        // by the browser where the keyboard comes back to it by such a key. A Space or Enter presses the button
        // unseen, and where that opens its row, the page's first showing moves the list to the row as
        // `bringsToSight` rules.)
        const to = keys && !keys.node.isConnected ? keysGoTo(pictureOf(state, Number(keys.list.dataset.page), deps.name), keys.at, keys.held, keys.ticket) : undefined;
        if (keys && to !== undefined) (keys.list.children[to]?.firstElementChild as HTMLElement | null)?.focus({ preventScroll: true });
        // (Where its list stands as a row is opened, once all of this is drawn: the rule moves the list to that row at
        // its page's first showing only where the list stands there still.)
        for (const one of fresh) one.placed = listOf(one)?.scrollTop ?? 0;
    };

    /** What the rule says about a frame is done (show-rows.ts `FrameDid`). */
    const did = (one: Framed, what: FrameDid): void => {
        one.slot = what.slot;
        if (what.word !== undefined) deps.post(one.frame, { dock: 1, type: "word", word: what.word }, deps.origin(one.made.app));
        if (what.tall !== undefined) one.holder.style.height = `${what.tall}px`;
        if (what.now === "failed") state = pageFailed(state, one.made.load);
        if (what.now === "greeted") {
            state = pageGreeted(state, one.made.load);
            one.frame.removeAttribute("inert");
            deps.hello(one.frame, one.made);
        }
        if (!what.now && what.tall === undefined) return;
        draw();
        // (The rule says when a page's list is moved to the row, and is handed how far the list was scrolled when the
        // row was opened and how far it is now: the row is brought to the top of its own list, which is what
        // scrolls, so that the page under its line is in sight.)
        const row = one.holder.parentElement;
        const list = listOf(one);
        if (row && list && bringsToSight(what, one.made.page, deps.front(), { was: one.placed, is: list.scrollTop })) list.scrollTop += row.getBoundingClientRect().top - list.getBoundingClientRect().top;
    };

    on.addEventListener("click", (event) => {
        const row = (event.target as Element).closest("button.show-line")?.parentElement;
        const list = row?.parentElement;
        if (!row || !list) return;
        state = rowPressed(state, Number(list.dataset.page), BigInt(row.dataset.ticket ?? ""), knowing());
        draw();
    });

    return {
        /** A show comes for a page, to be drawn now (after show-rows.ts `showWaits`, where Home waits before it draws). */
        came: (show: ShowCame): void => {
            const now = knowing();
            state = showCame(state, show, { knows: (app) => knowsOf(app, now), at: deps.now(), inFront: deps.front() === show.page });
            draw();
        },
        /** What Home may frame changed: each row is what the rule says of it now. */
        ruled: (): void => {
            state = ruledAgain(state, knowing());
            draw();
        },
        /** The show is over on a channel. */
        over: (page: number, channel: string): void => {
            state = showOver(state, page, channel);
            draw();
        },
        /** The page that asked is gone. */
        gone: (page: number): void => {
            state = pageGone(state, page);
            draw();
        },
        /** Another account, or nobody. */
        clear: (): void => {
            state = allGone(state);
            draw();
        },
        /** Another page is in front, a name is known now, the window is another size: drawn and measured again. */
        draw,
        /** The page in a row's frame said something (`frame`: the frame whose own window said it; `origin`: as the browser reports it). */
        heard: (frame: HTMLIFrameElement, origin: string, said: unknown): void => {
            const one = [...frames.values()].find((each) => each.frame === frame);
            if (one) did(one, frameSaid(one.slot, origin, deps.origin(one.made.app), said));
        },
    };
};
