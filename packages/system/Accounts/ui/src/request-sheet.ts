// THE ONE DRAWING OF A REQUEST THAT WAITS: another app asks to replace an account's program, to publish its
// pages or to take them down. The Accounts page draws it for the request in front (page.ts) and the approval
// page for the one request its address names (approve.ts): the same elements, the same names, the same words.
// Every word of the question, of the line under it and of the box is the plugin's, shown as it is handed over.
//
// WHAT A PAGE HANDS IN is all that differs between the two: how the box stands, whether a press is taken,
// the words under the buttons, how many requests wait after this one; and what a press does.
//
// With it, the elements both pages are made of (`tools`): one of each for the package.
import { fingerprintWords } from "../../../../shared-ui/lib/fingerprint.ts";
import type { Waiting } from "./hooks";

/** A size for a person: "512 bytes", "47.1 KB", "2.4 MB". */
export const sizeWords = (bytes: number): string =>
    bytes < 1024 ? `${bytes} ${bytes === 1 ? "byte" : "bytes"}` : bytes < 1024 * 1024 ? `${(bytes / 1024).toFixed(1)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`;

/**
 * WHEN A REQUEST WAS ASKED: the day and the time. A request waits one hour, so the day alone tells the person
 * nothing. Only for that: every other date of the Accounts page is a day.
 */
export const momentWords = (seconds: number) => new Date(seconds * 1000).toLocaleString(undefined, { year: "numeric", month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });

/** The elements a page of Accounts is made of, for one document. */
export const tools = (doc: Document) => {
    const el = <K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string, testid?: string) => {
        const made = doc.createElement(tag);
        if (text !== undefined) made.textContent = text;
        if (className) made.className = className;
        if (testid) made.dataset.testid = testid;
        return made;
    };
    const button = (text: string, testid: string, press: () => void, primary = false, disabled = false) => {
        const made = el("button", text, primary ? "primary" : undefined, testid);
        made.type = "button";
        made.disabled = disabled;
        made.addEventListener("click", press);
        return made;
    };
    const link = (text: string, href: string, testid: string, className = "button primary") => {
        const made = el("a", text, className, testid);
        made.href = href;
        return made;
    };
    const facts = (rows: [string, string][]) => {
        const details = el("details", undefined, undefined, "details");
        details.append(el("summary", "Details"));
        const list = el("dl");
        for (const [name, value] of rows) list.append(el("dt", name), el("dd", value));
        details.append(list);
        return details;
    };
    const accountName = (name: string) => el("span", `@${name}`, "account-name");
    const actions = (...made: HTMLElement[]) => {
        const row = el("div", undefined, "actions");
        row.append(...made);
        return row;
    };
    /** A sentence with account names in it: "@name" becomes a name. */
    const sentence = (words: string, className?: string, testid?: string, tag: "p" | "h2" = "p") => {
        const made = el(tag, undefined, className, testid);
        made.append(...words.split(/(@[a-z0-9-]+)/).map((part) => (/^@[a-z0-9-]+$/.test(part) ? accountName(part.slice(1)) : part)));
        return made;
    };
    return { el, button, link, facts, accountName, actions, sentence };
};

/** What the page holds of the request it shows. */
export type SheetState = {
    /** The box, as it stands. */
    always: boolean;
    /** The answer is on its way or was taken: the buttons and the box take no press. */
    taken: boolean;
    /** What is said under the buttons; "": nothing. */
    note: string;
    /** How many requests wait after this one; 0: the line is not drawn. */
    more: number;
};
/** What a press does. */
export type SheetDoes = { always(on: boolean): void; answer(allow: boolean): void };

export const requestSheet = (doc: Document, { about, request }: Waiting, state: SheetState, does: SheetDoes): HTMLElement => {
    const { el, button, facts, actions } = tools(doc);
    const sheet = el("section", undefined, "request", "request");
    // (An item of the design: src/spec-status.ts has its row, and the mock marks its build status by it.)
    sheet.dataset.spec = "services.requests";
    sheet.setAttribute("aria-labelledby", "request-question");
    const asked = el("h2", request.question, undefined, "request-question");
    asked.id = "request-question";
    sheet.append(asked);
    // What allowing does, in the plugin's one line (a request about pages has one).
    if (about === "pages" && request.note) sheet.append(el("p", request.note, undefined, "request-does"));
    if (state.more > 0) sheet.append(el("p", `${state.more} more ${state.more === 1 ? "request waits" : "requests wait"} after this one.`, "note", "request-more"));

    // The box is the plugin's words for it: where it has none (taking pages down is asked every time), there is no box.
    if (request.always) {
        const check = el("label", undefined, "check");
        const box = el("input", undefined, undefined, "request-always");
        box.type = "checkbox";
        box.checked = state.always;
        box.disabled = state.taken;
        box.addEventListener("change", () => does.always(box.checked));
        check.append(box, el("span", request.always));
        sheet.append(check);
    }

    sheet.append(actions(button("Allow", "request-allow", () => does.answer(true), true, state.taken), button("Don't allow", "request-decline", () => does.answer(false), false, state.taken)));
    if (state.note) sheet.append(el("p", state.note, "note bad", "request-note"));
    if (about === "pages") {
        // The folder's id is the plugin's text of it, the one the file store shows for the folder; a request to
        // take pages down names no folder. (The same names as the plugin's terminal view gives them.)
        sheet.append(facts([["Asked", momentWords(request.askedAt)], ...(request.folderId ? ([["Folder id", request.folderId]] as [string, string][]) : [])]));
        return sheet;
    }
    // The hash of a request is the chain's: of the code as it is stored, not of a file. Its size is what the app
    // STATED for the code and nobody checked: it is named so, and nothing here calls the code a program. (The
    // same names as the plugin's terminal view gives them: packages/system/Accounts/cli-view/src/model.rs.)
    sheet.append(
        facts([
            ["Asked", momentWords(request.askedAt)],
            ["Size stated for the code", `${sizeWords(request.size)} (${request.size} bytes)`],
            ["Code hash (SHA-256 of the stored code)", fingerprintWords(request.codeHash)],
        ]),
    );
    return sheet;
};
