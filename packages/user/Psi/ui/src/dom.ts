// Making elements, and the two things every section draws the same way: an
// account's name and an "i".

export type Child = Node | string | number | false | null | undefined | Child[];
type Attrs = Record<string, string | number | boolean | null | undefined | ((event: Event) => void)>;

const add = (node: Element, children: Child[]) => {
    for (const child of children) {
        if (Array.isArray(child)) add(node, child);
        else if (child !== null && child !== undefined && child !== false) node.append(typeof child === "number" ? String(child) : child);
    }
};

/**
 * An element: `on…` attributes are listeners, `true` an empty attribute,
 * false/null/undefined left out. `width` and `left` are set on the element's
 * style (the site's policy allows no style attribute). Text is set as text,
 * never parsed.
 */
export const h = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Attrs = {}, ...children: Child[]): HTMLElementTagNameMap[K] => {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) {
        if (value === false || value === null || value === undefined) continue;
        if (typeof value === "function") node.addEventListener(name.slice(2), value);
        else if (name === "class") node.className = String(value);
        else if (name === "width" || name === "left") node.style.setProperty(name, String(value));
        else if (value === true) node.setAttribute(name, "");
        else node.setAttribute(name, String(value));
    }
    add(node, children);
    return node;
};

const SVG = "http://www.w3.org/2000/svg";
export const svg = (name: string, attrs: Record<string, string | number> = {}, text?: string): SVGElement => {
    const node = document.createElementNS(SVG, name) as SVGElement;
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
    if (text !== undefined) node.textContent = text;
    return node;
};

/**
 * THE ONE PLACE an account's name is written on this page: `@name`, whole,
 * in the style kept for names. Only for names the page itself puts there.
 */
export const account = (name: string) => h("span", { class: "acct" }, `@${name}`);

/** A token's name as its issuer names it. */
export const token = (name: string) => h("span", { class: "token" }, name);

let shown: (() => void) | null = null;
/** Closes the "i" that is open, if one is. */
export const closeInfo = () => shown?.();

/** An "i": a sentence or two on hover, focus or a press, and a link to the part `part` of the write-up. */
export const info = (words: string, part?: string) => {
    const tip = h("span", { class: "info-tip", role: "note", hidden: true }, h("span", { class: "info-box" }, h("span", {}, words), part && h("a", { href: `#how/${part}` }, "How it works")));
    const button = h("button", { class: "info", type: "button", "aria-label": "What this is", "aria-expanded": "false" }, "i");
    const wrap = h("span", { class: "info-wrap" }, button, tip);
    let pinned = false;
    const close = () => {
        tip.hidden = true;
        pinned = false;
        button.setAttribute("aria-expanded", "false");
        if (shown === close) shown = null;
    };
    const open = () => {
        if (shown && shown !== close) shown();
        shown = close;
        tip.hidden = false;
        button.setAttribute("aria-expanded", "true");
        // Kept inside the page, whichever side of it the "i" is on.
        tip.style.left = "0px";
        const over = tip.getBoundingClientRect().right - (document.documentElement.clientWidth - 8);
        tip.style.left = `${Math.max(8 - wrap.getBoundingClientRect().left, over > 0 ? -over : 0)}px`;
    };
    wrap.addEventListener("pointerenter", (e) => e.pointerType === "mouse" && open());
    wrap.addEventListener("pointerleave", (e) => e.pointerType === "mouse" && !pinned && close());
    button.addEventListener("focus", open);
    button.addEventListener("click", () => {
        if (pinned) return close();
        pinned = true;
        open();
    });
    wrap.addEventListener("focusout", (e) => !wrap.contains(e.relatedTarget as Node | null) && close());
    wrap.addEventListener("keydown", (e) => e.key === "Escape" && close());
    return wrap;
};

/** A heading with its "i". */
export const head = (tag: "h1" | "h2" | "h3", text: string, words?: string, part?: string, attrs: Attrs = {}) => h(tag, attrs, text, words && info(words, part));
