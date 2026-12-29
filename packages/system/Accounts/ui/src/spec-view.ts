// THE MOCK'S TWO VIEWS OF THE BUILD STATUS (src/spec-status.ts), outside the
// product: the markers "Build status" puts on every item of the page, and
// the "What to build" list. Only the mock build has this file; the words in
// it are the builder's, and may name what things are made of.
import { SPEC, buildList, citeWords, markWords, specOf, under } from "./spec-status";

/** The marker of one item. An item the table has no row for says so (a test holds that there is none). */
const markOf = (doc: Document, id: string) => {
    const row = specOf(id);
    const made = doc.createElement("span");
    made.className = `spec-mark spec-${row?.class ?? "none"}`;
    made.dataset.specMark = id;
    made.textContent = row ? markWords(row) : `no row for ${id}`;
    if (row) made.title = [row.item, row.needs, ...row.evidence.map(citeWords)].filter(Boolean).join("\n");
    return made;
};

/** Puts a marker on every named item under `root` that has none yet. */
export const mark = (root: HTMLElement) => {
    for (const item of root.querySelectorAll<HTMLElement>("[data-spec]")) {
        const id = item.dataset.spec!;
        // A control keeps its own words: its marker comes after it. Anything else carries it inside.
        const outside = /^(BUTTON|INPUT|SELECT|TEXTAREA|A)$/.test(item.tagName) && !item.classList.contains("row");
        const has = outside ? (item.nextElementSibling as HTMLElement | null)?.dataset.specMark === id : [...item.children].some((child) => (child as HTMLElement).dataset.specMark === id);
        if (has) continue;
        const made = markOf(root.ownerDocument, id);
        if (outside) item.after(made);
        else if (item.tagName === "SECTION") item.prepend(made);
        else item.append(made);
        // What the item needs before it can be real: listed with it, each with its own status.
        const needs = under(id);
        if (!needs.length || root.querySelector(`[data-spec-needs="${id}"]`)) continue;
        const list = root.ownerDocument.createElement("div");
        list.className = "spec-needs";
        list.dataset.specNeeds = id;
        for (const row of needs) {
            const one = root.ownerDocument.createElement("span");
            one.className = `spec-mark spec-${row.class}`;
            one.dataset.specNeed = row.id;
            one.textContent = `${row.item}: ${markWords(row)}`;
            one.title = [row.needs, ...row.evidence.map(citeWords)].filter(Boolean).join("\n");
            list.append(one);
        }
        (outside ? made : item).after(list);
    }
};
export const unmark = (root: HTMLElement) => root.querySelectorAll("[data-spec-mark], [data-spec-needs]").forEach((made) => made.remove());

/** Marks the page now and after each time it draws itself. Returns the stop, which takes the markers away. */
export const markAlways = (root: HTMLElement) => {
    // The page draws by replacing its children: the markers, put deeper, do not wake this.
    const watcher = new (root.ownerDocument.defaultView!.MutationObserver)(() => mark(root));
    watcher.observe(root, { childList: true });
    mark(root);
    return () => {
        watcher.disconnect();
        unmark(root);
    };
};

/** "What to build": the table as the build list, by what is needed, each row naming the item it unblocks. */
export const buildView = (doc: Document) => {
    const el = (tag: string, text?: string, className?: string) => {
        const made = doc.createElement(tag);
        if (text !== undefined) made.textContent = text;
        if (className) made.className = className;
        return made;
    };
    const view = el("main", undefined, "build");
    view.dataset.testid = "build-view";
    const count = (status: string) => SPEC.filter((row) => row.class === status).length;
    view.append(
        el("h1", "What to build"),
        el("p", `Every item of the three tabs, by what stands between the design and the live page: ${count("c")} need chain support, ${count("b")} need a change in an app that exists (a plugin call, a page, a site setting), ${count("h")} need host support, ${count("a")} work today. From src/spec-status.ts; the same list is SPEC.md.`, "note"),
    );
    let kind = "";
    for (const group of buildList()) {
        if (group.kind !== kind) view.append(el("h2", (kind = group.kind)));
        const card = el("section");
        card.dataset.testid = "build-group";
        card.dataset.kind = group.kind;
        card.append(el("h3", group.what));
        for (const row of group.rows) {
            const line = el("div", undefined, "build-row");
            line.dataset.testid = "build-row";
            line.dataset.id = row.id;
            line.append(el("div", `${row.screen}: ${row.item}`, "build-item"));
            if (row.under) line.append(el("small", `A requirement of ${row.under}`));
            if (row.needs) line.append(el("div", row.needs));
            if (row.hooks.length) line.append(el("small", `Hooks: ${row.hooks.join(", ")}`));
            line.append(el("small", row.evidence.map(citeWords).join("; ")));
            card.append(line);
        }
        view.append(card);
    }
    return view;
};
