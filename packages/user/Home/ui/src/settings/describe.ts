// WHAT AN ACTION MEANS, IN ITS SERVICE'S WORDS (a mock; the owner: "always let the client plugin describe the
// transaction actions because home isn't qualified... but home can describe some parts: sender, fee payer, CPU
// charged, time, blockproof, account that got the message").
//
// TWO WALLS, as the supervisor's rules set them:
//   A. the plugin's string goes through an ALLOW-LIST and then into a frame that can do nothing: `sandbox` with
//      only the page's origin allowed (so that its height can be read; no scripts), a content policy first in its
//      head, no pointer events. Plugins bring no CSS: they use five
//      classes (amount, account, memo, warn, table) that the frame's own sheet, Home's, defines;
//   B. what Home itself says (the account that got the message, service.method, sender, fuel) stands OUTSIDE and
//      ABOVE the frame in Home's type; the frame is titled "@service describes this action:"; no button is ever in
//      it or over it. A long description is cut at a fixed height and grown by Home's own "Show all".
import { type Described, data } from "@/data";

import { h } from "./dom";
import { appTile, icon } from "./icons";
import "./describe.css";

/** The scheme in use: the one the person chose for every app (common-lib preferences.ts sets it on the page's root), else the device's. */
const schemeNow = (): "light" | "dark" => {
    const chosen = document.documentElement.dataset.scheme;
    return chosen === "light" || (chosen !== "dark" && matchMedia("(prefers-color-scheme: light)").matches) ? "light" : "dark";
};

const TAGS = new Set(["div", "span", "p", "b", "i", "em", "strong", "small", "code", "br", "ul", "ol", "li", "table", "tbody", "thead", "tr", "td", "th"]);
const CLASSES = new Set(["amount", "account", "memo", "warn", "table"]);
const escape = (text: string) => text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);

/**
 * A STAND-IN for the allow-list, for the mock only: the real one is to be an established sanitiser, not this.
 * Keeps text, the tags above and the five classes; everything else is DROPPED with all it holds (not escaped):
 * links, pictures, forms, buttons, scripts, style sheets and every `style` attribute. Counts the elements it dropped
 * (an attribute is dropped without a word).
 */
export const allowList = (html: string): { html: string; dropped: number } => {
    let dropped = 0;
    const walk = (node: Node): string => {
        if (node.nodeType === Node.TEXT_NODE) return escape(node.textContent ?? "");
        if (!(node instanceof Element)) return "";
        const tag = node.tagName.toLowerCase();
        if (!TAGS.has(tag)) return ((dropped += 1), "");
        const classes = [...node.classList].filter((name) => CLASSES.has(name));
        const inside = [...node.childNodes].map(walk).join("");
        return tag === "br" ? "<br>" : `<${tag}${classes.length ? ` class="${classes.join(" ")}"` : ""}>${inside}</${tag}>`;
    };
    // (A parsed document that is never shown: nothing in it runs or loads.)
    const parsed = new DOMParser().parseFromString(`<!doctype html><body>${html.slice(0, 8192)}`, "text/html");
    const out = [...parsed.head.childNodes, ...parsed.body.childNodes].map(walk).join("");
    return { html: out, dropped };
};

/** THE FRAME'S OWN SHEET: the look of every description. The scheme comes as a class on the root. */
const SHEET = `
html{color-scheme:light;color:#000;--dim:#6c6c70;--fill:rgba(118,118,128,.12);--line:rgba(60,60,67,.24);--warn:#c93400;--warn-fill:rgba(255,149,0,.14)}
html.dark{color-scheme:dark;color:#fff;--dim:#98989f;--fill:rgba(118,118,128,.24);--line:rgba(84,84,88,.6);--warn:#ff9f0a;--warn-fill:rgba(255,159,10,.16)}
body{margin:0;padding:12px 16px;font:15px/20px -apple-system,BlinkMacSystemFont,"Helvetica Neue",Helvetica,Arial,sans-serif;overflow:hidden;overflow-wrap:anywhere;-webkit-font-smoothing:antialiased}
p,ul,ol,table,div{margin:0 0 8px}
body>:last-child{margin-bottom:0}
ul,ol{padding-left:20px}
small{font-size:13px;line-height:18px;color:var(--dim)}
code{font:13px/18px ui-monospace,SFMono-Regular,Menlo,monospace}
.amount{font-size:28px;line-height:34px;font-weight:700;font-variant-numeric:tabular-nums;letter-spacing:-.01em}
.account{display:inline-block;padding:0 8px;border-radius:10px;background:var(--fill);font-weight:600;line-height:20px}
.account::before{content:"@"}
.memo{color:var(--dim);font-style:italic}
.memo::before{content:"\\201C"}
.memo::after{content:"\\201D"}
.warn{display:block;padding:8px 12px;border-radius:8px;background:var(--warn-fill);color:var(--warn);font-weight:600}
.table{width:100%;border-collapse:collapse}
.table td,.table th{padding:8px 0;border-top:1px solid var(--line);text-align:left;vertical-align:top;font-weight:400}
.table tr:first-child td,.table tr:first-child th{border-top:0}
.table td:first-child{width:36%;padding-right:12px;color:var(--dim)}
`;
/** The cap: about twelve lines. */
const CUT = 240;

const frameOf = (clean: string): string =>
    `<!doctype html><html class="${schemeNow()}"><head><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><meta charset="utf-8"><style>${SHEET}</style></head><body>${clean}</body></html>`;

/** Home's own table of an action's arguments, where the service says nothing: as the schema reads them, else their size and fingerprint. */
export const argsTable = (action: { args_json?: string | null; args_len?: number; args_sha256?: string; args?: string | null }) => {
    let read: Record<string, unknown> | null = null;
    try {
        read = action.args_json ? (JSON.parse(action.args_json) as Record<string, unknown>) : null;
    } catch {
        read = null;
    }
    if (read)
        return h(
            "div",
            {},
            h("table", { class: "args" }, ...Object.entries(read).map(([name, value]) => h("tr", {}, h("th", { scope: "row" }, name), h("td", {}, typeof value === "string" ? value : JSON.stringify(value))))),
            action.args_len !== undefined && h("p", { class: "args-none schema" }, "Shown with the current schema."),
        );
    if (action.args_len === undefined) return h("p", { class: "args-none" }, "The schema gives no readable arguments for it.");
    const size = action.args_len >= 1024 ? `${(action.args_len / 1024).toFixed(1)} KiB` : `${action.args_len} bytes`;
    const print = action.args_sha256 ? `fingerprint ${action.args_sha256.slice(0, 8)}…${action.args_sha256.slice(-8)}` : "";
    return h("p", { class: "args-none" }, action.args === null ? `The arguments were too large to keep — ${size}, ${print}.` : `Arguments: ${size}, ${print}. The schema gives no readable form.`);
};

type Shown = { service: string; method: string; args_json?: string | null; args_len?: number; args_sha256?: string; args?: string | null };

/**
 * THE BOX: the service's words, framed and attributed. `said`: what it answered; null: it does not describe the
 * action; "failed": it could not be asked. `stored`: this is the string kept from when it was signed.
 */
export const describedBox = (action: Shown, said: Described | null | "failed" | "pending" | "gone", stored = false, current = false): HTMLElement => {
    const by = said && typeof said !== "string" ? said.by : action.service;
    const head = (words: string) => h("div", { class: "said-head" }, appTile(by, by, "small"), h("span", {}, words));
    // (Not asked yet: a place of the frame's least height, so that nothing jumps when the words come.)
    if (said === "pending") return h("div", { class: "said-by none" }, head(`@${by} has not described this action yet`), h("div", { class: "said-own waiting" }, h("p", { class: "args-none" }, "Home asks the plugin that was loaded when you signed, when it is idle or when you look. It is made once.")));
    if (!said || typeof said === "string") {
        const slot = h("div", { class: "said-slot" });
        const again = h(
            "button",
            {
                class: "said-more",
                type: "button",
                onclick: () =>
                    void data.describe(action.service, action.method, action.args_json ?? null).then(
                        (now) => (again.remove(), slot.replaceChildren(describedBox(action, now, false, true))),
                        () => slot.replaceChildren(describedBox(action, "failed")),
                    ),
            },
            "Describe with the current version",
        );
        return h(
            "div",
            { class: "said-wrap" },
            h(
                "div",
                { class: "said-by none" },
                head(said === "failed" ? `@${by}'s description could not be loaded` : said === "gone" ? `@${by}'s description from that version is no longer available` : `@${by} does not describe this action`),
                h("div", { class: "said-own" }, h("p", { class: "args-lead" }, "What Home can read of it:"), argsTable(action)),
                said === "gone" && again,
            ),
            slot,
        );
    }
    const { html, dropped } = allowList(said.html);
    const scheme = schemeNow();
    // ONE FRAME. It is given the page's origin and nothing else (no scripts, no forms, no way out), only so that Home
    // can read how tall its words are.
    const frame = h("iframe", { class: "said-frame", sandbox: "allow-same-origin", style: `color-scheme:${scheme};height:0`, srcdoc: frameOf(html), tabindex: "-1", scrolling: "no", title: `@${by} describes this action` });
    const more = h("button", { class: "said-more", type: "button", hidden: true }, "Show all");
    const box = h(
        "div",
        { class: `said-by${current ? " current" : ""}` },
        current && h("p", { class: "said-note" }, "Described by the current version — not the one that was loaded when you signed."),
        head(stored ? `@${by} described this action, as kept from when it was signed:` : `@${by} describes this action:`),
        h("div", { class: "said-hold" }, frame),
        more,
        dropped > 0 && h("p", { class: "said-dropped" }, `@${by}'s description contained ${dropped} ${dropped === 1 ? "thing" : "things"} Home does not show.`),
    );
    frame.addEventListener("load", () => {
        const tall = frame.contentDocument?.documentElement.scrollHeight ?? CUT;
        frame.style.height = `${Math.min(tall, CUT)}px`;
        if (tall <= CUT) return;
        box.classList.add("cut");
        more.hidden = false;
        // (Home's own press, outside the frame: it raises the cap for this one.)
        more.onclick = () => {
            const open = box.classList.toggle("open");
            box.classList.toggle("cut", !open);
            frame.style.height = `${open ? tall : CUT}px`;
            more.textContent = open ? "Show less" : "Show all";
        };
    });
    return box;
};

/** HOME'S LINE FOR ONE ACTION: the account that got the message, and service.method. `added`: Home put it in itself. */
export const actionHead = (n: number, action: { service: string; method: string; sender?: string }, added = false) =>
    h(
        "div",
        { class: "action-head" },
        h("span", { class: "action-n", "aria-hidden": "true" }, String(n)),
        h("div", {}, h("span", {}, h("b", {}, `@${action.service}`), " got this message", action.sender ? ` from @${action.sender}` : ""), h("code", {}, `${action.service}.${action.method}`)),
        added && h("span", { class: "chip home" }, "Added by Home"),
    );

/** One action, whole: Home's line, then the service's box. */
export const actionShown = (n: number, action: Shown & { sender?: string }, said: Described | null | "failed" | "pending" | "gone", opts: { stored?: boolean; added?: boolean } = {}) =>
    h("div", { class: "action" }, actionHead(n, action, opts.added), describedBox(action, said, opts.stored));

/**
 * One action ON A SHEET, before signing: Home's line, and one row "What @service says about this" that the person
 * may open. Shut unless the person chose, in Settings, to see descriptions before approving.
 */
export const actionAsked = (n: number, action: { service: string; method: string; sender?: string; args?: string | null }, open: boolean, added = false) => {
    const shown = { service: action.service, method: action.method, args_json: action.args ?? null };
    const slot = h("div", { class: "said-slot" });
    const row = h("button", { class: "said-ask", type: "button", "aria-expanded": "false" }, h("span", {}, `What @${action.service} says about this`), icon("chevron", "icon go"));
    let asked = false;
    const toggle = () => {
        const now = row.getAttribute("aria-expanded") !== "true";
        row.setAttribute("aria-expanded", String(now));
        row.querySelector(".go")?.classList.toggle("down", now);
        slot.hidden = !now;
        if (!now || asked) return;
        asked = true;
        void data.describe(action.service, action.method, action.args ?? null).then(
            (said) => slot.replaceChildren(describedBox(shown, said)),
            () => slot.replaceChildren(describedBox(shown, "failed")),
        );
    };
    row.onclick = toggle;
    slot.hidden = true;
    if (open) toggle();
    return h("div", { class: "action" }, actionHead(n, action, added), row, slot);
};

/** HOME'S OWN FACTS of a transaction, in Home's type: label and value, a row each. */
export const facts = (...rows: ([string, Node | string] | false)[]) =>
    h("dl", { class: "facts" }, ...rows.filter((row): row is [string, Node | string] => row !== false).map(([label, value]) => h("div", {}, h("dt", {}, label), h("dd", {}, value))));
