// "NEW ACCOUNT", DRAWN: the dock's own page on the stage (as the landing page is: not a frame, and not in the
// account's drop-down). The rules are new-account-core.ts; what the network answers is new-account-hooks.ts. Here:
// the page's one model as it changes (`pageOf`, no page in it), and its elements (`mount`).
import { type FieldWords, leaveField, quietField } from "../../../CommonApi/common/packages/common-lib/src/quiet-field";
import { type Model, type Picture, START, afterCreate, afterNotEntered, afterTaken, afterTyping, creating, mayAskTaken, mayCreate, picture, withRule } from "./new-account-core";
import type { NewAccountHooks } from "./new-account-hooks";

/** How long after the last key the network is asked whether the name is taken. Typing never waits for it. */
export const ASK_AFTER_MS = 350;

export interface Page {
    /** What the page shows now. */
    picture(): Picture;
    /** The field's text changed; answers what the field is to hold. */
    typed(text: string): string;
    /** "Create account". */
    create(): Promise<void>;
    /** "Use <name>": through the dock's own way into a role. */
    use(): Promise<void>;
    /** The page was left: nothing asked before is heard. */
    left(): void;
}

/**
 * THE PAGE'S MODEL AS IT CHANGES, for one opening of it. `owner`: the account signed in. `changed`: draw again.
 * `enter`: the dock's own way into a role (answers whether it was entered). `later`: a timer, answering its undoing.
 */
export const pageOf = (deps: { hooks: NewAccountHooks; owner: string; changed: () => void; enter: (account: string) => Promise<boolean>; later?: (run: () => void, ms: number) => () => void }): Page => {
    const later = deps.later ?? ((run, ms) => ((id) => () => clearTimeout(id))(setTimeout(run, ms)));
    let model: Model = START;
    let gone = false;
    let undo: (() => void) | undefined;
    const set = (next: Model) => {
        if (gone || next === model) return;
        model = next;
        deps.changed();
    };
    void deps.hooks.nameRule().then(
        (rule) => set(withRule(model, rule)),
        () => set(withRule(model, undefined)),
    );
    const askTaken = () => {
        undo?.();
        undo = undefined;
        if (!mayAskTaken(model)) return;
        const name = model.name;
        undo = later(() => void deps.hooks.exists(name).then((taken) => set(afterTaken(model, name, taken)), () => undefined), ASK_AFTER_MS);
    };
    return {
        picture: () => picture(model, deps.owner),
        typed: (text) => {
            set(afterTyping(model, text));
            askTaken();
            return model.name;
        },
        create: async () => {
            if (!mayCreate(model)) return;
            undo?.();
            const name = model.name;
            set(creating(model));
            let answer: Awaited<ReturnType<NewAccountHooks["create"]>>;
            try {
                answer = await deps.hooks.create(name);
            } catch (thrown) {
                answer = { ok: false, why: "refused", raw: thrown instanceof Error ? thrown.message : String(thrown) };
            }
            set(afterCreate(model, answer));
        },
        use: async () => {
            if (model.phase !== "created") return;
            const entered = await deps.enter(model.name).catch(() => false);
            if (!entered) set(afterNotEntered(model));
        },
        left: () => {
            gone = true;
            undo?.();
        },
    };
};

/** The field's words, as a password manager reads them: an example, and what a screen reader says. Refused, as made, if a manager would take it for a sign-in's. */
export const nameField = <T extends HTMLInputElement>(input: T, words: FieldWords): T => quietField(input, words);

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/**
 * THE PAGE'S ELEMENTS, in `root`, for one opening. The field is made ONCE and kept while the person types (a field
 * made anew at each key would lose its place); everything around it is set from the picture. Answers the way to
 * take it down. `done`: Cancel, Done, and after a role is entered.
 */
export const mount = (root: HTMLElement, el: El, deps: { hooks: NewAccountHooks; owner: string; enter: (account: string) => Promise<boolean>; done: () => void }): (() => void) => {
    const title = el("h1", { id: "na-title", tabindex: "-1" });
    const input = el("input", { class: "na-field" });
    const hint = el("p", { class: "na-hint", id: "na-hint", role: "status" });
    const owned = el("p", { class: "na-line", id: "na-owned" });
    const cost = el("p", { class: "na-line dim", id: "na-cost" });
    const refusal = el("div", { class: "na-refusal", id: "na-refusal", role: "alert" });
    const primary = el("button", { class: "press", type: "submit", id: "na-go" });
    const plain = el("button", { class: "press quiet", type: "button", id: "na-cancel" });
    const form = el("form", { class: "na-form", novalidate: "" }, input, hint, owned, cost, refusal, el("div", { class: "row" }, primary, plain));
    const after = el("div", { class: "na-after" });
    root.replaceChildren(title, form, after);

    let was: Picture["show"] | undefined;
    const draw = () => {
        const p = page.picture();
        title.textContent = p.title;
        form.hidden = p.show !== "form";
        after.hidden = p.show === "form" || p.show === "waiting";
        if (p.show === "form") {
            nameField(input, { example: p.field.example, label: p.field.label });
            input.setAttribute("aria-describedby", "na-hint");
            if (input.value !== p.field.value) input.value = p.field.value;
            input.readOnly = p.field.locked;
            hint.textContent = p.hint || " ";
            hint.dataset.tone = p.tone;
            owned.textContent = p.owned;
            cost.textContent = p.cost;
            primary.textContent = p.primary.label;
            primary.disabled = !p.primary.enabled;
            plain.textContent = p.plain;
            // THE SERVICE'S OWN WORDS are behind "Details", closed; the line in front is the dock's plain one.
            refusal.hidden = !p.refusal;
            refusal.replaceChildren(...(p.refusal ? [el("p", {}, p.refusal.line), ...(p.refusal.details ? [el("details", {}, el("summary", {}, "Details"), el("p", { class: "dim" }, p.refusal.details))] : [])] : []));
        } else if (p.show === "created") {
            after.replaceChildren(
                el("p", { class: "na-line" }, p.line),
                ...(p.note ? [el("p", { class: "na-hint", role: "status" }, p.note)] : []),
                el("div", { class: "row" }, el("button", { class: "press", type: "button", id: "na-use" }, p.primary), el("button", { class: "press quiet", type: "button", id: "na-done" }, p.plain)),
            );
        } else if (p.show === "unavailable") {
            after.replaceChildren(el("p", { class: "na-line", id: "na-unavailable", role: "status" }, p.line), el("div", { class: "row" }, el("button", { class: "press quiet", type: "button", id: "na-done" }, p.plain)));
        }
        // (The view changed: the field is left, so that no list a browser drew over it stays; the eye and the keyboard go to the title.)
        if (was !== undefined && was !== p.show && p.show !== "form") {
            leaveField();
            title.focus({ preventScroll: true });
        }
        if (was !== p.show && p.show === "form") input.focus({ preventScroll: true });
        was = p.show;
    };
    const page = pageOf({ hooks: deps.hooks, owner: deps.owner, changed: () => draw(), enter: deps.enter });

    input.addEventListener("input", () => {
        const now = page.typed(input.value);
        if (input.value !== now) input.value = now;
    });
    form.addEventListener("submit", (event) => {
        event.preventDefault();
        void page.create();
    });
    const pressed = (event: Event) => {
        const at = (event.target as Element).closest<HTMLElement>("button");
        if (at?.id === "na-cancel" || at?.id === "na-done") deps.done();
        else if (at?.id === "na-use") void page.use();
    };
    root.addEventListener("click", pressed);
    draw();
    return () => {
        page.left();
        leaveField();
        root.removeEventListener("click", pressed);
        root.replaceChildren();
    };
};
