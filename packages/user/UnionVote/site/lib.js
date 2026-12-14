// What Union Vote's pages share: drawing, reading (the query service, as text), sending (the plugin).
//
// READS are the union's public record: asked of this page's own host, which answers anybody the same.
// SENDS go through Union Vote's plugin, which the network's supervisor calls as the person who is signed in.
import { getSupervisor } from "/common/common-lib.js";

export const SERVICE = "union-vote";

/** An element. `attrs`: `class`, `text`, `on<event>`, `data` (an object), `vars` (CSS variables), anything else an attribute. */
export const h = (tag, attrs = {}, ...children) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
        if (v == null || v === false) continue;
        if (k === "class") e.className = v;
        else if (k === "text") e.textContent = v;
        else if (k === "data") Object.assign(e.dataset, v);
        else if (k === "vars") for (const [name, value] of Object.entries(v)) e.style.setProperty(name, value);
        else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
        else e.setAttribute(k, v === true ? "" : v);
    }
    for (const c of children.flat(Infinity)) if (c != null && c !== false) e.append(c);
    return e;
};

/**
 * THE BLOCK NOTHING OLDER THAN WHICH IS SHOWN. An event of the service is told with the block it is of, and the
 * node may still answer a question as of the block before for a moment: a page that read then would draw the old
 * record and never hear again. `readFrom(block)` raises the mark; `ask` takes no answer from before it.
 */
let notBefore = 0;
export const readFrom = (block) => void (Number.isSafeInteger(block) && block > notBefore && (notBefore = block));
/** How often, and how far apart, an answer from before the mark is asked for again: the node is a block behind for about a second. */
const BEHIND_TRIES = 20;
const BEHIND_MS = 250;

/** Asks the query service; the answer's data, as of the mark's block or after. A refusal is thrown in the service's words. */
export const ask = async (query) => {
    for (let n = 0; ; n++) {
        const reply = await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query });
        if (!reply.ok) throw new Error(`The network did not answer (${reply.status}).`);
        // (`Psibase-Block`: the block the node answered as of. An answer that does not say is taken as it is.)
        const at = Number(reply.headers.get("Psibase-Block") ?? NaN);
        if (at < notBefore) {
            if (n >= BEHIND_TRIES) throw new Error("The network has not caught up with a change yet. Read again in a moment.");
            await new Promise((done) => setTimeout(done, BEHIND_MS));
            continue;
        }
        const said = await reply.json();
        if (said.errors?.length) throw new Error(said.errors.map((e) => e.message).join("; "));
        return said.data;
    }
};

/** A function of Union Vote's plugin. */
export const plugin = (method, params = []) => getSupervisor().functionCall({ service: SERVICE, plugin: "plugin", intf: "api", method, params });

/** A field of a plugin record, whichever way its name was written on the way here. */
export const f = (o, name) => o?.[name] ?? o?.[name.replace(/-([a-z])/g, (_, c) => c.toUpperCase())] ?? undefined;

export const reasonOf = (e) => (e && typeof e === "object" && "message" in e ? String(e.message) : String(e));

/**
 * A send made in a role (a company voting through a person) may end as a proposal that waits for the others: the
 * host then answers the send as NOT sent, with a failure of the kind `proposed` ("proposed: Proposed for <name> —
 * waiting for approval"). The words to show for such a failure, in the host's wording without the kind; null for
 * any other failure. The kind is the literal start of the message and nothing else: the words after it are Home's.
 */
const PROPOSED = "proposed: ";
export const proposedNotice = (message) => (typeof message === "string" && message.startsWith(PROPOSED) ? message.slice(PROPOSED.length).trim() || "Proposed — waiting for approval" : null);

/** A time as the chain writes it. */
export const time = (t) => (t ? new Date(/[zZ]|[+-]\d\d:?\d\d$/.test(t) ? t : `${t}Z`) : null);
export const when = (date) => (date ? date.toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }) : "");
export const count = (n, one, many = `${one}s`) => `${n} ${Number(n) === 1 ? one : many}`;

/** "2 days 23 hours", "5 hours 10 minutes", "40 seconds". */
export const span = (seconds) => {
    const s = Math.max(0, Math.floor(seconds));
    const [d, hr, m] = [Math.floor(s / 86400), Math.floor((s % 86400) / 3600), Math.floor((s % 3600) / 60)];
    if (d > 0) return hr > 0 ? `${count(d, "day")} ${count(hr, "hour")}` : count(d, "day");
    if (hr > 0) return m > 0 ? `${count(hr, "hour")} ${count(m, "minute")}` : count(hr, "hour");
    if (m > 0) return count(m, "minute");
    return count(s, "second");
};

const hue = (s) => [...s].reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 360, 7);
export const face = (name) => h("span", { class: "uv-face", vars: { "--h": hue(name) }, "aria-hidden": "true" }, (name[0] ?? "?").toUpperCase());

/** The head of every page: the service named small, the union large, and who is voting. */
export const top = (union, me) => {
    const mine = union?.members.find((m) => m.account === me);
    return h(
        "header",
        { class: "uv-top" },
        h("span", { class: "uv-logo", "aria-hidden": "true", text: "U" }),
        h("div", {}, h("small", { text: "Union Vote" }), h("h1", { text: union ? union.account : "Your unions", data: union ? { union: union.account } : {} })),
        mine && h("span", { class: "uv-as", data: { votes: mine.votes } }, "Voting as ", h("b", { text: me }), ` · ${count(mine.votes, "vote")}`),
    );
};

/** Details: closed until asked for. What the plumbing calls things is said only in here. */
const opened = new Set();
export const details = (name, rows) => {
    const box = h("div", { class: "uv-disc", data: { details: name } });
    const draw = () => {
        const on = opened.has(name);
        box.replaceChildren(h("button", { type: "button", "aria-expanded": String(on), onclick: () => (on ? opened.delete(name) : opened.add(name), draw()) }, h("span", { text: on ? "▾" : "▸" }), "Details"));
        if (on) box.append(h("table", {}, rows.map(([k, v]) => h("tr", {}, h("td", { text: k }), h("td", {}, h("code", { text: v }))))));
    };
    draw();
    return box;
};

export const MOTION = "id account proposer title opened closes yes no total needed passed cannotPass executed closed state ended secondsLeft votes { member yes votes when } notVoted { account votes } actions { sender service method rawData }";
export const UNION = "account totalVotes needed period governed changes changed members { account votes }";

/** One word for where a motion stands, and whether it is the good end. */
export const standing = (m) =>
    m.executed ? ["Carried out", "ok"] : m.state === "withdrawn" ? ["Withdrawn", "off"] : m.closed ? [m.passed ? "Passed, not sent in time" : "Did not pass", "off"] : m.passed ? ["Passed", "ok"] : ["Voting open", ""];

/**
 * Whether a page that shows something of the unions `shows` reads again when `account`'s members or votes
 * changed: only for a union it shows, and never under somebody's typing.
 */
export const redrawsOn = (shows, account, typing) => typeof account === "string" && shows.includes(account) && !typing;
