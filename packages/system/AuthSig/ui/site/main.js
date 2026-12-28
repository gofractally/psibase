// THE ACCOUNT PAGE of an account that signs with a key: three tabs.
//
//   Sign-in & security   REAL. Read from auth-sig through its plugin (security-data.js). What a recovery partner
//                        answers is sent from here; what only the owner key may sign is done in "Account & keys",
//                        which this page opens and re-reads after.
//   People, Waiting      Behind the one hooks module (hooks.js), which answers with SAMPLE DATA today.
//
// Under every tab one line says which of the two the tab is showing (`dataNote`).
//
// WORDS. On the screen: account, key, people, View / Propose / Approve. The plumbing's own words (what checks a key,
// its sequence) are said only inside a card's Details.
//
// WHAT IS APPROVED (Waiting). An approval is taken on a proposal's own page and nowhere else, and that page says, in
// the page's own words, what is approved: `hooks.describe` works it out from each action itself, in full, and this
// file only draws it (it reads no packed data). Words somebody wrote (the proposer's reason, a label, another
// service's line about its own action) are shown set apart, in quotes, under the name of whoever wrote them
// (`theirs`), and are never a title. The approving controls stay in the window however long the description is
// (`.decide`); what must be known before approving is in view beside them.
import { account, dock, leaveField, ownsTab, quietField } from "/common/common-lib.js";
import { SAMPLE, hooks } from "/hooks.js";
// WHICH PAGE THIS IS (page-config.js, each service's own): its tabs, and whether the page is about the person signed
// in (auth-sig) or about a shared account named in the address (auth-multi: #/<account>/<tab>).
import { config } from "/page-config.js";
const security = config.tabs.includes("security") ? await import("/security-data.js") : null;

// ------------------------------------------------------------------ drawing

/** An element. `attrs`: `class`, `text`, `on<event>`, `data` (an object), `vars` (CSS variables), anything else an attribute. */
const h = (tag, attrs = {}, ...children) => {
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
const svg = (paths) => {
    const span = h("span");
    span.innerHTML = `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;
    return span.firstChild;
};
const KEY = `<circle cx="8" cy="15" r="4.5"/><path d="M11.5 11.5 20 3M16 7l3 3"/>`;
const SHIELD = `<path d="M12 3 4.5 6v5.5c0 4.6 3.1 8 7.5 9.5 4.4-1.5 7.5-4.9 7.5-9.5V6z"/>`;

const hue = (s) => [...s].reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 360, 7);
const face = (name, cls = "", tick) => h("span", { class: `pic ${cls}`, vars: { "--h": hue(name) } }, (hooks.nameOf(name)[0] ?? "?").toUpperCase(), tick);
const mark = (service) => h("span", { class: "mark big", vars: { "--h": service === "tokens" ? 150 : 228 } }, service === "tokens" ? "◎" : "◈");

const when = (date) => (date ? date.toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }) : "");
const count = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const hours = (n) => (n % 24 === 0 && n >= 48 ? count(n / 24, "day") : count(n, "hour"));
const days = (n) => (Number.isInteger(n) ? count(n, "day") : count(Math.round(n * 24), "hour"));
const orList = (names) => (names.length > 1 ? `${names.slice(0, -1).join(", ")} or ${names.at(-1)}` : names[0] ?? "");

const go = (label, cls, attrs = {}) => h("button", { class: `go ${cls ?? ""}`, type: "button", text: label, ...attrs });

/**
 * A card's Details: closed until asked for. `opened` (a set of names) keeps what the person opened across a re-read.
 * A row's value is text; or what checks a key (security-data.js `checkedBy`: `said`, and where no account holds the
 * code, the hash's beginning `short` and all of it `whole`). THE HASH'S BEGINNING IS PRESSED TO READ ALL OF IT, in the
 * same place, and pressed again to read its beginning: the same kind of control as Details itself, kept the same way.
 */
const opened = new Set();
const details = (name, rows) => {
    const box = h("div", { class: "disc", data: { details: name } });
    const value = (k, v) => {
        if (typeof v === "string") return h("code", { text: v });
        if (!v.whole) return h("code", { text: v.said });
        const all = `${name}/${k}`;
        const on = opened.has(all);
        return [h("code", { text: `${v.said} · ` }), h("button", { class: "plain", type: "button", "aria-expanded": String(on), data: { hash: on ? "whole" : "short" }, onclick: () => (on ? opened.delete(all) : opened.add(all), draw()) }, h("span", { text: on ? "▾ " : "▸ " }), h("code", { text: on ? v.whole : v.short }))];
    };
    const draw = () => {
        const on = opened.has(name);
        box.replaceChildren(h("button", { class: "sum", type: "button", "aria-expanded": String(on), onclick: () => (on ? opened.delete(name) : opened.add(name), draw()) }, h("span", { text: on ? "▾" : "▸" }), "Details"));
        if (on) box.append(h("div", { class: "inner" }, h("table", {}, rows.map(([k, v]) => h("tr", {}, h("td", { text: k }), h("td", {}, value(k, v)))))));
    };
    draw();
    return box;
};

/** Where a tab's data came from. The one function that says it. */
const dataNote = (sample) =>
    h("p", { class: "data-note", data: { source: sample ? "sample" : "live" }, text: sample ? "Sample data. Nothing on this tab is read from or sent to this network yet." : "Live data from this network." });

// -------------------------------------------------------------------- state

const TABS = [
    ["security", "Sign-in & security", "Security", "◈"],
    ["people", "People", "People", "⚇"],
    ["waiting", "Waiting", "Waiting", "◔"],
].filter(([k]) => config.tabs.includes(k));
const page = document.getElementById("page");
let me = null;
let waitingCount = 0;
const ACCOUNT_NAME = /^[a-z][a-z0-9-]{0,23}$/;
const tabNow = () => {
    const parts = location.hash.replace(/^#\/?/, "").split("/");
    const role = config.shared ? (ACCOUNT_NAME.test(parts[0] ?? "") ? parts.shift() : (parts.shift(), null)) : null;
    const [name, id] = parts;
    return { role, tab: TABS.some(([k]) => k === name) ? name : TABS[0][0], id: id ? Number(id) : undefined };
};
/** The account the page is about: the shared account of the address, or the person signed in. */
const subject = () => (config.shared ? tabNow().role : me);
/**
 * THE PERSON the service answers. On a person's own page: who is signed in. On a shared account's page the account
 * is the address's and the person is whoever the SERVICE answers as (hooks.answeredAs): the name this page is told
 * may be the role Home is showing, which is not who its questions are answered for.
 */
const answered = new Map();
const personNow = async () => {
    if (!config.shared) return me;
    const key = `${me} ${subject()}`;
    if (!answered.has(key)) answered.set(key, hooks.answeredAs(subject(), me).catch(() => me));
    return answered.get(key);
};
/** The address of a tab (and a proposal) of the account the page is about. */
const at = (tab, id) => `#/${config.shared ? `${tabNow().role}/` : ""}${tab}${id === undefined ? "" : `/${id}`}`;

const shell = (body, sample) => {
    const { tab } = tabNow();
    // (What was drawn goes, and a field the person was in with it: the field is left first, so that a list a browser
    // drew over it goes too. The library's `leaveField`.)
    leaveField();
    const badge = () => waitingCount > 0 && h("span", { class: "n", text: String(waitingCount) });
    const top = h("div", { class: "ptabs", role: "tablist" }, TABS.map(([k, label]) => h("button", { class: `tab${k === tab ? " on" : ""}`, type: "button", role: "tab", "aria-selected": String(k === tab), data: { tab: k }, onclick: () => (location.hash = at(k)) }, label, k === "waiting" && badge())));
    const bottom = h("nav", { class: "sa-tabs three" }, TABS.map(([k, , short, ico]) => h("button", { class: `sa-tab${k === tab ? " on" : ""}`, type: "button", data: { tab: k }, onclick: () => (location.hash = at(k)) }, h("span", { class: "ico", text: ico }), short, k === "waiting" && badge())));
    page.replaceChildren(h("div", { class: "acct-top" }, face(subject(), config.shared ? "lg sq" : "lg"), h("div", {}, h("h1", { text: subject(), data: { account: subject() } }), h("p", { class: "dim", text: config.shared ? "Shared account" : "Your account" }))), top, h("div", { id: "tab", data: { tab } }, body, dataNote(sample)), bottom);
};

/**
 * The place for what just happened (a refusal, "nothing was sent"): the top of the tab, or, on a proposal's own
 * page, beside its controls, which stay in the window (`#said-here`).
 */
let said;
let sayNext; // what to say once the page it leads to is drawn
const say = (text, bad = false, kind) => {
    said = text ? { text, bad } : undefined;
    document.getElementById("said")?.remove();
    if (said) (document.getElementById("said-here") ?? document.getElementById("tab"))?.prepend(h("p", { id: "said", class: `said-line${bad ? " bad" : ""}`, role: "status", data: kind ? { kind } : {}, text }));
};
const reasonOf = (e) => (e && typeof e === "object" && "message" in e ? String(e.message) : String(e));
/**
 * WHY SOMETHING WAS REFUSED, IN PLAIN WORDS. A refusal travels as `kind: words` (the client plugin's kinds, and the
 * host's for a role's send: "node-refused: …"); the kind is a program's and is never shown. An account that cannot
 * pay for its send is "out of fuel", the word Home has for it. (Only a kind is taken off: words that begin with an
 * account's name and a colon stay whole.)
 */
const KIND = /^(?:(?:declined|chain|unknown-outcome|instance-ended|not-signed-in|host|needs-user|no-place|lost|too-slow|reset|refused|key-replaced|out-of-fuel|not-allowed|vault-locked|vault-apart|other-passkey|not-auth-service|one-action|sender|service|claims|outside-call|rate|node-refused|not-built): )+/;
const NO_FUEL = /^(\S+) has insufficient resource balance\b/;
const why = (e) => {
    const words = reasonOf(e).replace(KIND, "").trim();
    const broke = NO_FUEL.exec(words);
    if (broke) return `${hooks.nameOf(broke[1])} is out of fuel.`;
    return /[.!?…]$/.test(words) ? words : `${words}.`;
};
/**
 * A send that did not go through, said. In a role the host turns a send into a PROPOSAL and answers it as not sent,
 * with the kind `proposed` ("proposed: Proposed for <name> — waiting for approval"): that is said as it is, calmly
 * (it waits for others; nothing failed). Anything else is a failure, under `lead` ("Not sent", "Not done").
 */
const PROPOSED = "proposed: ";
const sayNot = (lead, e) => {
    const reason = reasonOf(e);
    if (!reason.startsWith(PROPOSED)) return say(`${lead}: ${why(e)}`, true, "refused");
    say(reason.slice(PROPOSED.length).trim() || "Proposed — waiting for approval", false, "proposed");
};

// ------------------------------------------------------ Sign-in & security

/**
 * TO "ACCOUNT & KEYS". What only the owner key may sign is done there, with the passkey: this page starts nothing
 * and names no action (an address cannot start one). In the dock the dock shows it in this frame's place; this page
 * reads again when it is shown again (`reread`).
 */
const toKeys = () => void account.manage({ path: "/#/security" });

const SENTENCE = {
    "replace-owner-key": (x) => `@${x.account} wants to replace their owner key`,
    "change-partner": (x) => (x.partner ? `@${x.account} wants @${x.partner} as their recovery partner` : `@${x.account} wants to have no recovery partner`),
    "change-waits": (x) => `@${x.account} wants to change how long their changes wait`,
    paused: (x) => `@${x.account} paused their account`,
    recover: (x) => `@${x.account} asks to be let back in with new keys`,
    frozen: (x) => `@${x.account} froze their account`,
};
const PENDING = {
    "replace-owner-key": () => "A new owner key is waiting.",
    "change-partner": (p) => (p.partner ? `A change of recovery partner to @${p.partner} is waiting.` : "Removing the recovery partner is waiting."),
    "change-waits": (p) => `New wait lengths are waiting${p.pauseHours != null ? `: ${hours(p.pauseHours)} before a change, ${days(p.freezeDays)} to freeze after` : ""}.`,
    change: () => "A change is waiting.",
};
const ANSWER = {
    confirm: { label: "Confirm", busy: "Confirming…", cls: "", run: (x) => security.confirmFor(x.account) },
    reject: { label: "Reject", busy: "Rejecting…", cls: "danger", run: (x) => security.rejectFor(x.account) },
    "end-pause": { label: "End pause", busy: "Ending the pause…", cls: "", run: (x) => security.endPauseFor(x.account) },
    unfreeze: { label: "Unfreeze", busy: "Unfreezing…", cls: "", run: (x) => security.unfreezeFor(x.account, x.requestId) },
    "reject-recovery": { label: "Reject", busy: "Rejecting…", cls: "danger", run: (x) => security.rejectRecoveryFor(x.account, x.requestId) },
};

let securityRead; // what the tab last drew, as text: a re-read that changed nothing redraws nothing
/** What a read came to, APART from every other read: `{ value }`, or `{ failed }` with what it threw. */
const apart = (reading) => reading.then((value) => ({ value }), (failed) => ({ failed }));
const drawSecurity = async ({ quiet = false } = {}) => {
    const who = me;
    let r, partnerOf, help;
    try {
        r = await security.record(who);
        // WHOSE RECOVERY PARTNER THE PERSON IS, AND WHAT WAITS FOR THEM: two lists, each told to them alone, and each
        // read APART from the record and from the other. A list that cannot be read is said in ITS OWN place (below,
        // "People you can help"); it never takes the record's cards with it, nor the other list.
        [partnerOf, help] = r ? await Promise.all([apart(security.partnerOf(who)), apart(security.helping(who))]) : [{ value: [] }, { value: [] }];
    } catch (e) {
        if (quiet) return;
        securityRead = undefined;
        return shell(h("div", { class: "alert", data: { card: "unread" } }, h("span", { text: "⚠" }), h("div", {}, h("b", { text: "This account could not be read. " }), why(e))), false);
    }
    if (who !== me || tabNow().tab !== "security") return;
    /** The lists that could not be read, each with its reason in plain words. */
    const unread = [["accounts", partnerOf], ["requests", help]].filter(([, list]) => "failed" in list).map(([list, { failed }]) => ({ list, reason: why(failed) }));
    // (A re-read nobody asked for that could not read a list changes nothing, as one that could not read the record:
    // what is drawn stays.)
    if (quiet && unread.length) return;
    const read = JSON.stringify([who, r, partnerOf.value, help.value, unread]);
    if (quiet && read === securityRead) return;
    securityRead = read;
    if (!r)
        return shell(h("div", { class: "pcard", data: { card: "status", state: "none" } }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico", text: "?" }), h("div", { class: "pc-words" }, h("h3", { text: "This account does not sign in with a key" }), h("p", { class: "sub2", text: "Its sign-in and security are kept somewhere else." })))), false);

    const partner = r.recovery.partner;
    const signIn = r.keys.find((k) => k.use === "sign-in"), owner = r.keys.find((k) => k.use === "owner");
    const st = r.status;
    const head = (ico, title, sub, extra) => h("div", { class: "pc-head" }, ico, h("div", { class: "pc-words" }, h("h3", { text: title }), h("p", { class: "sub2", text: sub })), extra);

    const status =
        st.state === "ok"
            ? head(h("span", { class: "pc-ico ok", text: "✓" }), "Your account is protected", "Nothing needs your attention.")
            : st.state === "paused"
              ? head(
                    h("span", { class: "pc-ico warn", text: "⏸" }),
                    `Paused until ${when(st.until)}`,
                    `${r.pending ? `${(PENDING[r.pending.what] ?? PENDING.change)(r.pending)} It takes effect then${partner ? `, or sooner if @${partner} confirms it. @${partner} can also reject it` : ""}.` : `Nothing can be done as this account until then${partner ? `, unless @${partner} ends the pause` : ""}.`} Nothing else can be changed meanwhile.`,
                )
              : head(h("span", { class: "pc-ico warn", text: "❄" }), st.until ? `Frozen until ${when(st.until)}` : "Frozen", partner ? `Nothing can be done as this account. Only @${partner} can release it, with new keys.` : "Nothing can be done as this account, and it has no recovery partner to release it.");

    const body = [
        h("div", { class: "pcard", data: { card: "status", state: st.state } }, status),

        h(
            "div",
            { class: "pcard", data: { card: "sign-in-key", sequence: String(signIn.sequence) } },
            head(h("span", { class: "pc-ico" }, svg(KEY)), "Sign-in key", "Signs what you do day to day, on every device you use."),
            h("div", { class: "pc-acts" }, go("Update key", "", { data: { do: "update-key" }, onclick: toKeys })),
            h("p", { class: "pays", text: "Opens Account & keys: “Sign out other devices” there makes the new key, and you confirm with your passkey. It takes effect at once; your other devices get it the next time they sign in." }),
            details("sign-in-key", [["Key", `ends ${signIn.ending}`], ["Checked by", signIn.checkedBy], ["Sequence", String(signIn.sequence)]]),
        ),

        h(
            "div",
            { class: "pcard", data: { card: "owner-key", sequence: String(owner.sequence) } },
            head(h("span", { class: "pc-ico" }, svg(SHIELD)), "Owner key", "Used only to change who controls this account."),
            !partner && h("div", { class: "alert", data: { warning: "no-partner" } }, h("span", { text: "⚠" }), h("div", {}, h("b", { text: "You have no recovery partner. " }), "If this account is frozen, nobody can release it.")),
            h("div", { class: "pc-acts" }, go("Replace owner key", "quiet off", { disabled: true, data: { do: "replace-owner-key" }, "aria-describedby": "why-not-owner" })),
            h("p", { class: "reason", id: "why-not-owner", text: "Not available yet: this network has no way to ask for a new owner key today." }),
            h("p", { class: "pays", text: partner ? `It would take effect after ${hours(r.recovery.pauseHours)}, or at once if @${partner} confirms.` : `It would take effect after ${hours(r.recovery.pauseHours)}. Nobody could make it sooner.` }),
            h("div", { class: "pc-row" }, h("div", {}, h("b", { text: "In an emergency" }), h("small", { text: `Pause stops every change for ${hours(r.recovery.pauseHours)}. Freeze stops the whole account for ${days(r.recovery.freezeDays)}${partner ? `, or until @${partner} releases it` : ""}.` }))),
            h("div", { class: "pc-acts" }, go("Pause", "quiet", { data: { do: "pause" }, onclick: toKeys }), go("Freeze", "danger", { data: { do: "freeze" }, onclick: toKeys })),
            h("p", { class: "pays", text: "Both open Account & keys (Security), where you confirm with your passkey." }),
            details("owner-key", [["Key", `ends ${owner.ending}`], ["Checked by", owner.checkedBy], ["Sequence", String(owner.sequence)]]),
        ),

        h(
            "div",
            { class: "pcard", data: { card: "recovery", partner: partner ?? "" } },
            head(h("span", { class: "pc-ico" }, partner ? h("span", { class: "ppic", vars: { "--h": hue(partner) }, text: partner[0].toUpperCase() }) : "?"), "Recovery", partner ? `@${partner} can help you recover this account.` : "Nobody can help you recover this account.", go(partner ? "Change" : "Choose someone", "quiet", { data: { do: "change-partner" }, onclick: toKeys })),
            h("div", { class: "pc-row" }, h("div", {}, h("b", { text: "Wait before a change takes effect" })), h("span", { class: "val", data: { wait: "pause" }, text: hours(r.recovery.pauseHours) })),
            h("div", { class: "pc-row" }, h("div", {}, h("b", { text: "Time you can still freeze after a change" })), h("span", { class: "val", data: { wait: "freeze" }, text: days(r.recovery.freezeDays) })),
        ),
    ];

    // PEOPLE YOU CAN HELP: whose recovery partner the person is, and what waits for them. The section is there for a
    // person who is somebody's partner, and where that could not be read. A LIST THAT COULD NOT BE READ is said by one
    // card, in plain words, with "Try again"; why is behind Details. Nothing is said of what such a list would have
    // told: never "Nothing is waiting for you" where what waits was not read, and no account is named as the
    // person's to help where that was not read.
    const accounts = partnerOf.value ?? [], waits = help.value ?? [];
    const noAccounts = unread.some((u) => u.list === "accounts"), noWaits = unread.some((u) => u.list === "requests");
    const partnerOfWords = `You are the recovery partner of ${accounts.map((a) => `@${a}`).join(", ")}.`;
    if (noAccounts || accounts.length) {
        body.push(h("h2", { text: "People you can help" }));
        if (unread.length) {
            const [title, under] =
                noAccounts && noWaits
                    ? ["The people you can help could not be read just now", "Until they are, this page cannot say whether anything is waiting for you."]
                    : noAccounts
                      ? ["Whose recovery partner you are could not be read just now", waits.length ? "What is waiting for you is shown below." : "Nothing is waiting for you."]
                      : ["What is waiting for you could not be read just now", partnerOfWords];
            // (Why, once: the two lists mostly fail for one reason.)
            const reasons = [...new Set(unread.map((u) => u.reason))].join(" ");
            body.push(
                h(
                    "div",
                    { class: "pcard", data: { card: "help-unread", unread: unread.map((u) => u.list).join(" ") } },
                    head(h("span", { class: "pc-ico warn", text: "⚠" }), title, under),
                    h("div", { class: "pc-acts" }, go("Try again", "quiet", { data: { do: "read-again" }, onclick: () => void drawSecurity() })),
                    details("help-unread", [["Reason", reasons]]),
                ),
            );
        } else if (!waits.length)
            body.push(h("div", { class: "pcard", data: { card: "help-none", accounts: accounts.join(" ") } }, head(h("span", { class: "pc-ico ok", text: "✓" }), "Nothing is waiting for you", `${partnerOfWords} What they ask of you shows here.`)));
        for (const x of waits) {
            const sub =
                x.what === "paused"
                    ? `It stays paused until ${when(x.takesEffect)}. End the pause only if @${x.account} asked you to.`
                    : x.what === "frozen"
                      ? `There is nothing to answer until @${x.account} sends new keys.`
                      : x.what === "recover"
                        ? `Asked ${when(x.asked)}. Unfreezing gives the account to whoever sent these keys. Do it only if @${x.account} told you about it themselves.`
                        : `Asked ${when(x.asked)}. It takes effect ${when(x.takesEffect)} unless you answer. Confirm only if @${x.account} told you about it themselves.`;
            const card = h("div", { class: "pcard", data: { card: "help", account: x.account, what: x.what } }, head(face(x.account), SENTENCE[x.what](x), sub));
            const acts = h("div", { class: "pc-acts" });
            acts.style.justifyContent = "flex-end";
            for (const name of x.can) {
                const a = ANSWER[name];
                acts.append(
                    go(a.label, a.cls, {
                        data: { do: name },
                        onclick: async (event) => {
                            for (const b of acts.children) b.disabled = true;
                            event.currentTarget.textContent = a.busy;
                            try {
                                await a.run(x);
                                // (What is read can trail the transaction by a block.)
                                await new Promise((done) => setTimeout(done, 1500));
                                await drawSecurity();
                            } catch (e) {
                                await drawSecurity();
                                sayNot("Not done", e);
                            }
                        },
                    }),
                );
            }
            if (x.can.length) card.append(acts);
            body.push(card);
        }
    }
    shell(body, false);
};

/**
 * READ AGAIN WHEN THE PAGE IS SHOWN AGAIN: the person may have been to Account & keys, or another device changed
 * something. NO TIMER READS: nothing tells this page that the record or a list changed (the key service says no
 * event), so what changed elsewhere is seen when the page is next shown, at "Try again", and after the person's
 * own answer.
 */
const reread = () => {
    if (me && document.visibilityState === "visible" && tabNow().tab === "security") void drawSecurity({ quiet: true });
};
// SHOWN AGAIN, by the library's one answer to "shown or not": in the dock that is the dock's word (this app is in
// front again; the document's own word does not change there), and at the page's own address, with no dock around
// it, the document's own `visibilitychange`, which the library hears itself.
dock.onVisibility((shown) => shown && reread());
window.addEventListener("focus", reread);
window.addEventListener("pageshow", reread);

/**
 * WHAT WAITS IN A SHARED ACCOUNT CHANGES BY WHAT ITS OTHER PEOPLE DO, AND THE HOOKS TELL IT (`onWaitingChanged`).
 * NO TIMER READS. While the Waiting tab of a shared account is shown the page has ONE watch open, for the account
 * of its address. At the watch's first word and at each change it tells after that, the list is read again if it
 * is in front (the list only: an open proposal and anything just said are left alone). The watch is CLOSED when the
 * page is no longer shown, at another tab, at another account and when nobody is signed in: nothing of this page is
 * left asking. Shown again, a watch is opened anew, and its first word reads the list again.
 *
 * WHERE CHANGES DO NOT ARRIVE BY THEMSELVES (the watch says `followed: false`: the node's events are not reaching
 * this browser, or the account is not one of the person's own) nothing reads by the clock either. The watch is
 * opened anew when the person comes back to the page (focus, a page shown again from the browser's cache), and in
 * between the list is as of its last read.
 */
let inFront = document.visibilityState === "visible"; // from here on by the library's one answer to "shown or not"
let watched; // the one watch that is open: { key, followed, stop }
const watchWaiting = (anew = false) => {
    const key = !SAMPLE && config.shared && me && inFront && subject() && tabNow().tab === "waiting" ? `${me} ${subject()}` : undefined;
    if (watched?.key === key && !(anew && key)) return;
    watched?.stop();
    watched = undefined;
    if (!key) return;
    const watch = (watched = { key, followed: true, stop: () => {} });
    watch.stop = hooks.onWaitingChanged(subject(), ({ followed }) => {
        if (watched !== watch) return;
        watch.followed = followed;
        if (document.visibilityState === "visible" && tabNow().id === undefined && !said) void drawWaiting().catch(() => {});
    });
};
dock.onVisibility((now) => ((inFront = now), watchWaiting()));
const cameBack = () => {
    if (watched && !watched.followed && document.visibilityState === "visible") watchWaiting(true);
};
window.addEventListener("focus", cameBack);
window.addEventListener("pageshow", cameBack);

// -------------------------------------------------------------------- People

const LEVELS = [["view", "View"], ["propose", "Propose"], ["approve", "Approve"]];
const WORD = Object.fromEntries(LEVELS);
/**
 * WHAT "PUBLIC" OPENS (the owner, 2026-12-14): everything a member with View sees, in every app. There is no lesser
 * public, in words or in code. Said where the switch is, BEFORE the change is proposed; the service's plugin says
 * the same to every approver (`cautions`).
 */
const PUBLIC_MEANS = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";
const PRESETS = [
    ["just-me", "Just me", "You sign, it happens. As now."],
    ["second", "Me, with a second approval for everything", "2 of 2, with another person or a second device."],
    ["shared", "Shared account", "Pick the people. 2 of 3 is a good start."],
    ["public", "Public account", "Just me acting; anyone signed in can see all of it."],
];
/**
 * WHO TO ADD is typed into a field that takes an account's name and is NOBODY'S SIGN-IN. What such a field says to a
 * browser and a password manager is the library's (`quietField`): an example for a placeholder, never a description
 * ("account name" is read as a sign-in's first field, and the manager lays its saved accounts over the page), no
 * `name`, and none of a manager's words in its id or in what a screen reader is told.
 */
const ADD_WORDS = { example: "frank", id: "add-person", label: "Add a person" };
let peopleEdit; // what the person changed on the People tab and has not saved
const drawPeople = async () => {
    const asked = me, who = subject();
    const person = await personNow();
    const r = await hooks.record(who);
    if (asked !== me || who !== subject() || tabNow().tab !== "people") return;
    if (!r) return shell(h("div", { class: "pcard", data: { card: "no-record" } }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico", text: "?" }), h("div", { class: "pc-words" }, h("h3", { text: `${who} is not shown to you` }), h("p", { class: "sub2", text: "Its people are shown to its people. If you are one of them, sign in as yourself." })))), SAMPLE);
    peopleEdit ??= { preset: "just-me", public: r.public, levels: {}, added: [], removed: [], needed: r.approvalsNeeded, confirm: false };
    const edit = peopleEdit;
    const redraw = () => ((edit.confirm = false), void drawPeople());
    const nameOf = (m) => m.account ?? m.label;
    const mayChange = !r.definedBy && r.yourLevel === "approve";

    // THE RECORD AS IT WOULD BE: the arguments of `setRecord`. Somebody added here is INVITED (`inviteMembers`) and
    // is a member once they accept: `setRecord` adds no account, so they are not in its list and count for nothing.
    const invited = r.invited ?? [];
    const members = [...r.members.filter((m) => !edit.removed.includes(nameOf(m))).map((m) => ({ ...m, level: edit.levels[nameOf(m)] ?? m.level })), ...edit.added.map((a) => ({ account: a.account, level: a.level, label: "", added: true }))];
    const approvers = members.filter((m) => !m.added && m.level === "approve").length;
    const solo = members.length === 1;
    const needed = Math.max(1, Math.min(edit.needed, approvers));
    const said = [];
    for (const a of edit.added) said.push(`${a.account} is invited with ${WORD[a.level]}`);
    for (const a of edit.removed) said.push(`${a} is removed`);
    for (const [a, level] of Object.entries(edit.levels)) said.push(`${a} goes to ${WORD[level]}`);
    if (needed !== r.approvalsNeeded) said.push(`approvals needed become ${needed} of ${approvers}`);
    if (edit.public !== r.public) said.push(edit.public ? "the account becomes public" : "the account is no longer public");
    const changed = said.length > 0;
    // (What `setRecord` is proposed for: anything but an invitation.)
    const recordChanged = said.length > edit.added.length;
    // (Who may view is not who controls: only the list, the levels and the count are.)
    const control = said.length > (edit.public !== r.public ? 1 : 0);
    /** @type {import("/hooks.js").NewRecord} */
    const next = { members: members.filter((m) => !m.added).map((m) => ({ ...(m.account ? { account: m.account } : { key: { checker: m.checker, rawData: m.key } }), level: m.level, label: m.label })), needed, control: Math.min(r.controlNeeded, approvers), public: edit.public, lifetime: r.lifetime };

    const level = (m, fixed) =>
        h("span", { class: `lv${fixed ? " fixed" : ""}`, role: "group", "aria-label": `Level of ${nameOf(m)}` }, LEVELS.map(([k, label]) => h("button", { type: "button", class: m.level === k ? "on" : "", disabled: fixed, text: label, onclick: () => (m.added ? (edit.added.find((a) => a.account === m.account).level = k) : k === r.members.find((x) => nameOf(x) === nameOf(m)).level ? delete edit.levels[nameOf(m)] : (edit.levels[nameOf(m)] = k), redraw()) })));
    const rows = members.map((m) => {
        const isKey = !m.account, isMe = m.account === person;
        const fixed = !mayChange || isKey || (isMe && solo);
        return h(
            "div",
            { class: `prow${m.added || edit.levels[nameOf(m)] ? " changed" : ""}`, data: { member: nameOf(m), level: m.level } },
            isKey ? h("span", { class: "pic sq" }, svg(KEY)) : face(nameOf(m)),
            h("div", { class: "nm" }, h("b", { text: nameOf(m) }), isMe && h("span", { class: "you", text: "you" }), isKey && h("small", { text: "A key, not a person · always Approve" }), isMe && solo && !config.shared && h("small", { text: "Your passkey" }), m.added && h("small", { text: "Not saved yet" })),
            level(m, fixed),
            mayChange && !isMe && h("button", { class: "rm plain", type: "button", "aria-label": `Remove ${nameOf(m)}`, text: "✕", onclick: () => (m.added ? (edit.added = edit.added.filter((a) => a.account !== m.account)) : edit.removed.push(nameOf(m)), redraw()) }),
        );
    });
    // Who is invited and has not accepted: no member, and nothing to set here.
    const waiting = invited.map((i) => h("div", { class: "prow", data: { invited: i.account, level: i.level } }, face(i.account), h("div", { class: "nm" }, h("b", { text: i.account }), h("span", { class: "you", text: "Invited" })), level({ account: i.account, level: i.level }, true)));
    const flat = (row) => (Object.assign(row.style, { border: "0", margin: "0", padding: "0" }), row);

    const body = [];
    if (r.definedBy) body.push(h("div", { class: "banner" }, h("span", { class: "ico", text: "i" }), h("div", {}, h("b", { text: `Members are set by @${r.definedBy}` }), h("small", { text: `This list cannot be changed here. It follows @${r.definedBy} and is always up to date.` }))));
    if (r.members.length === 1 && mayChange)
        body.push(
            h("h2", { class: "first", text: "Start from" }),
            h("div", { class: "presets", role: "radiogroup" }, PRESETS.map(([k, title, sub]) => h("button", { class: `preset${edit.preset === k ? " on" : ""}`, type: "button", role: "radio", "aria-checked": String(edit.preset === k), data: { preset: k }, onclick: () => (Object.assign(edit, { preset: k, public: k === "public", needed: k === "second" || k === "shared" ? 2 : 1 }), redraw()) }, h("span", { class: "radio" }), h("div", {}, h("b", { text: title }), h("small", { text: sub }))))),
            h("h2", { text: "People" }),
        );
    body.push(h("div", { class: "list" }, rows, waiting));
    if (mayChange) {
        const input = quietField(h("input", { class: "plain-input", maxlength: "18" }), ADD_WORDS);
        const add = () => {
            const name = input.value.trim().toLowerCase();
            if (!ACCOUNT_NAME.test(name)) return say("That is not an account name.", true);
            if (members.some((m) => m.account === name) || invited.some((i) => i.account === name)) return say(`${name} is already here.`, true);
            edit.added.push({ account: name, level: edit.preset === "second" || edit.preset === "shared" ? "approve" : "view" });
            redraw();
        };
        input.addEventListener("keydown", (event) => event.key === "Enter" && add());
        body.push(h("label", { class: "field" }, h("span", { class: "box" }, input, go("Add", "quiet", { data: { do: "add" }, onclick: add }))));
        const hoped = approvers + edit.added.filter((a) => a.level === "approve").length;
        if ((edit.preset === "second" && hoped < 2) || (edit.preset === "shared" && hoped < 3)) body.push(h("p", { class: "reason", text: edit.preset === "second" ? "Add the other person, or your second device's account, above." : "Add the people who share this account above." }));
    }
    const settings = h("div", { class: "pcard" });
    settings.style.marginTop = "14px";
    if (!solo)
        settings.append(
            flat(
                h(
                    "div",
                    { class: "pc-row" },
                    h("div", {}, h("b", { text: "Approvals needed" }), h("small", { text: r.definedBy ? `Set by @${r.definedBy}` : "Counted over people with Approve." })),
                    mayChange
                        ? h("span", { class: "step" }, h("span", { class: "stepper" }, h("button", { class: "plain", type: "button", "aria-label": "Fewer", text: "−", disabled: needed <= 1, onclick: () => ((edit.needed = needed - 1), redraw()) }), h("span", { class: "v", data: { needed: String(needed) }, text: String(needed) }), h("button", { class: "plain", type: "button", "aria-label": "More", text: "＋", disabled: needed >= approvers, onclick: () => ((edit.needed = needed + 1), redraw()) })), h("span", { text: `of ${approvers}` }))
                        : h("span", { class: "val", text: `${needed} of ${approvers}` }),
                ),
            ),
        );
    const publicRow = h("div", { class: "pc-row" }, h("div", {}, h("b", { text: "Public" }), h("small", { data: { public: String(edit.public) }, text: edit.public ? "Anyone signed in sees all of this account. Nobody can act for it without being listed above." : "Only the people listed above see this account." })), h("button", { class: `switch${edit.public ? " on" : ""}`, type: "button", role: "switch", "aria-checked": String(edit.public), "aria-label": "Public", disabled: !mayChange, onclick: () => ((edit.public = !edit.public), redraw()) }));
    settings.append(solo ? flat(publicRow) : publicRow);
    // TURNING IT ON says what it opens at once, under the switch, before anything is saved or proposed. Turning it
    // off is plain.
    if (edit.public && !r.public) settings.append(h("div", { class: "banner warn", data: { publicWarning: "" } }, h("span", { class: "ico", text: "!" }), h("div", {}, h("b", { text: `This makes ${who} public.` }), h("small", { text: PUBLIC_MEANS }))));
    if (!solo && !r.definedBy) settings.append(h("div", { class: "pc-row" }, h("div", {}, h("b", { text: "Changes to this page need" })), h("span", { class: "val", text: r.controlNeeded >= r.approvers ? "all approvers" : `${r.controlNeeded} of ${r.approvers} approvers` })));
    body.push(settings);
    if (r.changes > 0) body.push(h("p", { class: "pays", text: `Changed ${count(r.changes, "time")}, last ${when(r.changed)}.` }));
    if (edit.confirm)
        body.push(h("div", { class: "banner warn", data: { preview: "" } }, h("span", { class: "ico", text: "!" }), h("div", {}, h("b", { text: `${said.join("; ").replace(/^./, (c) => c.toUpperCase())}.` }), h("small", { text: `${edit.public && !r.public ? `${PUBLIC_MEANS} ` : ""}${control ? "This changes who controls the account. " : ""}${r.approvers > 1 ? `It becomes a proposal: ${r.controlNeeded >= r.approvers ? "all approvers" : `${r.controlNeeded} of ${r.approvers} approvers`} must agree.` : "You are its only approver, so it needs nobody else."}` }))));
    if (mayChange)
        body.push(
            h(
                "div",
                { class: "acts" },
                go("Cancel", "lg quiet", { disabled: !changed, onclick: () => ((peopleEdit = undefined), void drawPeople()) }),
                go(edit.confirm ? "Confirm and save" : "Save", `lg${changed ? "" : " off"}`, {
                    disabled: !changed,
                    data: { do: "save" },
                    onclick: async (event) => {
                        if (!edit.confirm) return (edit.confirm = true), void drawPeople();
                        // ON ITS WAY, until the chain shows it (the hooks' part): the button says so, and nothing of
                        // the form can be pressed or typed in meanwhile. However long that takes, nothing else is said.
                        for (const control of document.querySelectorAll("#tab button, #tab input")) control.disabled = true;
                        event.currentTarget.textContent = "Saving…";
                        // (The proposal made last: its number, and whether the person's own send is all it still takes.)
                        let made;
                        try {
                            if (edit.added.length) made = await hooks.proposeInviteMembers(who, edit.added.map((a) => ({ account: a.account, level: a.level })), "");
                            if (recordChanged) made = await hooks.proposeSetRecord(who, next, "");
                        } catch (e) {
                            // REFUSED: said, and nothing more is sent. What the person changed stays on the page as it
                            // is (drawn again, its controls back), to be saved again.
                            if (made === undefined) {
                                await drawPeople();
                                return sayNot("Not saved", e);
                            }
                            // THE INVITES WERE TAKEN, and the record's change was refused after them: that proposal
                            // stands, and is said by its number. The people invited are no longer unsaved (pressing
                            // again proposes the rest alone, and nobody twice); the tab is drawn again from the
                            // record, where they show as invited once it lists them.
                            edit.added = [];
                            await drawPeople();
                            return say(`Proposed as number ${made.id}: the people invited. The other changes were not saved: ${why(e)}`, true, "refused");
                        }
                        peopleEdit = undefined;
                        // A SAVE PROPOSES, AND NOTHING TAKES EFFECT BEFORE ITS PROPOSAL IS SENT: "Saved" is said of
                        // none. What it still takes is the hooks' word of that proposal (`sendable`, from the answer
                        // of what waits that showed it), not a count of the record drawn here.
                        const proposed = `Proposed as number ${made.id}. It takes effect when`;
                        // THE PERSON'S OWN SEND IS ALL IT STILL TAKES: the page opens that proposal, where "Send now"
                        // is, and says so there. Its address is one more entry of the window's history: Back is this
                        // tab. (Only from this tab, where the person pressed: not from wherever they went meanwhile.
                        // There it is said where they are, with where "Send now" is: no such control is in view.)
                        if (made.sendable && !SAMPLE) {
                            const words = `${proposed} you press Send now`;
                            if (asked !== me || who !== subject() || tabNow().tab !== "people") return say(`${words}: see Waiting.`);
                            return (sayNext = `${words}.`), void (location.hash = at("waiting", made.id));
                        }
                        await drawPeople();
                        say(SAMPLE ? `Sample data: nothing was sent. With the real service this would be change number ${made.id}.` : `${proposed} ${r.controlNeeded >= r.approvers ? "all approvers have" : `${r.controlNeeded} of ${r.approvers} approvers ${r.controlNeeded === 1 ? "has" : "have"}`} approved it: see Waiting.`);
                    },
                }),
            ),
        );
    shell(body, SAMPLE);
};

// ------------------------------------------------------------------- Waiting

const left = (expires) => {
    const ms = expires - Date.now();
    return ms <= 0 ? "expired" : ms >= 86400e3 ? `${count(Math.floor(ms / 86400e3), "day")} left` : `${count(Math.max(1, Math.floor(ms / 3600e3)), "hour")} left`;
};
const forWhom = (p) => (p.onBehalfOf.length ? `${hooks.nameOf(p.account)}, for ${p.onBehalfOf.map(hooks.nameOf).join(", for ")}` : hooks.nameOf(p.account));

/**
 * WORDS SOMEBODY WROTE, shown as THEIRS: in quotes, set apart, under the name of whoever wrote them. A proposer's
 * reason, and what another service says of its own action (`as`: "app"). Never a title, and never in the place of
 * what this page itself says an action does.
 */
const theirs = (by, words, as = "person") => h("blockquote", { class: "said", data: { saidBy: by, saidAs: as } }, h("cite", { text: as === "app" ? `${by} says` : `${by} wrote` }), h("q", { text: words }));
/** The one line a proposal goes by in a list: what `describe` says of its action; of several, how many and each. */
const titleOf = (told) => (told.length === 1 ? told[0].title : `${count(told.length, "action")}: ${told.map((t) => t.title).join("; ")}`);
/** What must be known before approving, as the actions' own service says it (`cautions`): each once. */
const cautionsOf = (told) => [...new Set(told.flatMap((t) => t.cautions ?? []))].map((text) => h("div", { class: "banner warn", data: { caution: "" } }, h("span", { class: "ico", text: "!" }), h("div", {}, h("small", { text }))));
const controlLine = (p) => p.control && h("p", { class: "ctl", text: "⚠ Changes who controls this account" });

const TAG = { added: "Added", removed: "Removed", changed: "Changed" };
/** One line of a description: what it would be; where that differs from now, what it is now and how it differs. A label is somebody's word: quoted. */
const lineOf = (l) =>
    h(
        "div",
        { class: `dl${l.change ? ` ${l.change}` : ""}`, data: { line: l.name, change: l.change || "same" } },
        h("div", { class: "k" }, h("b", { text: l.name }), l.label && h("q", { class: "lbl", data: { label: "" }, text: l.label }), l.labelNow != null && h("small", { data: { labelNow: "" } }, "Label now: ", l.labelNow ? h("q", { text: l.labelNow }) : "none")),
        h("div", { class: "v" }, h("span", { data: { value: "" }, text: l.value }), l.now != null && h("small", { data: { now: "" }, text: `Now: ${l.now}` })),
        h("span", { class: `tag${l.change ? ` ${l.change}` : ""}`, text: l.change ? (TAG[l.change] ?? l.change) : "" }),
    );
/**
 * WHAT ONE ACTION WOULD DO, as `hooks.describe` worked it out from the action itself. Where it could not (an action
 * of another service, or one it cannot read), the page says so in plain words and shows the service and the method
 * by name: nothing is made up, and no packed data is shown.
 */
const CANNOT_SAY = "This page cannot say what this does.";
const NOT_COMPARED = "What it is now could not be read, so this does not say what would change.";
const described = (t, a, i, n) =>
    h(
        "div",
        { class: "says", data: { action: String(i), known: String(!t.unknown) } },
        h("div", { class: "says-head" }, mark(a.service), h("span", { text: n > 1 ? `Action ${i + 1} of ${n}` : "What this would do" })),
        h(
            "div",
            { class: "says-body" },
            h("div", { class: "big-title", text: t.title }),
            t.unknown && h("p", { class: "cannot", data: { cannotSay: "" }, text: CANNOT_SAY }),
            t.says && theirs(a.service, t.says, "app"),
            t.quoted && theirs(a.sender, t.quoted),
            !t.unknown && t.sections.length > 0 && !t.compared && h("p", { class: "cannot", data: { notCompared: "" }, text: NOT_COMPARED }),
            t.sections.map((sec) => h("div", { class: "sec", data: { section: sec.title } }, h("h3", { text: sec.title }), sec.lines.map(lineOf))),
        ),
    );

const sent = new Set(); // proposals approved and sent from this page: their page shows how it ended
const drawWaiting = async () => {
    const asked = me, role = subject();
    const who = await personNow();
    const { id } = tabNow();
    // What waits for the person and what the person proposed; on a shared account's page, of that account alone,
    // with whatever else is open there and how the last ones ended.
    const [awaiting, proposed, atRole, closed, readyNow, one] = await Promise.all([hooks.awaiting(who), hooks.proposedBy(who), config.shared ? hooks.proposalsOf(role) : [], config.shared ? hooks.history(role) : [], config.shared ? hooks.readyOf(role) : [], id === undefined ? null : hooks.proposal(id)]);
    const here = (p) => !config.shared || p.account === role;
    // READY TO SEND (the service's own list: approved by enough, not sent) comes first and is in no other list.
    const ready = readyNow.filter(here);
    const fresh = (list) => list.filter((p) => !ready.some((x) => x.id === p.id));
    const all = fresh(awaiting.filter(here)), mine = fresh(proposed.filter(here));
    const others = fresh(atRole).filter((p) => ![...all, ...mine].some((x) => x.id === p.id));
    // EVERY action of a proposal is described, not the first alone (of the open proposal alone, where one is open).
    const told = new Map(await Promise.all((one ? [one] : [...ready, ...all, ...mine, ...others]).map(async (p) => [p.id, await Promise.all(p.actions.map((a) => hooks.describe(a)))])));
    // WHO IS GIVEN "Send now" IS WHO MAY PROPOSE: the person's level in the proposal's OWN account, as its people are
    // now (the service's rule for a send a member pays for, which is what the button may come to). Asked of the one
    // proposal that is open and ready, where "Send now" would be; of no other.
    const level = one && one.complete && !one.expired ? await hooks.mayAct(one.account, who) : "none";
    if (asked !== me || role !== subject() || tabNow().tab !== "waiting") return;
    waitingCount = SAMPLE ? 0 : all.length;
    if (one) return shell(openProposal(one, told.get(one.id), who, level === "propose" || level === "approve"), SAMPLE);

    const row = (p) => {
        const own = p.proposer === who;
        const yes = p.approved.map((a) => a.member);
        const says = told.get(p.id);
        return h(
            "div",
            { class: "card", data: { proposal: String(p.id) } },
            h("div", { class: "card-top" }, mark(p.actions[0].service), h("div", { class: "words" }, h("div", { class: "title", text: `${p.onBehalfOf.length ? `${forWhom(p)}: ` : ""}${titleOf(says)}` }), h("div", { class: "sub2", text: `${hooks.nameOf(p.account)} · proposed by ${own ? "you" : p.proposer} · ${when(p.proposed)}` })), h("span", { class: "left", text: `◷ ${left(p.expires)}` })),
            cautionsOf(says),
            controlLine(p),
            p.reason && theirs(p.proposer, p.reason),
            h("div", { class: "prog" }, h("span", { class: "faces" }, yes.map((m) => face(m, "", h("span", { class: "tick", text: "✓" }))), p.canStillApprove.map((m) => face(m, "wait"))), h("div", { class: "meter" }, h("div", { class: "bar" }, Array.from({ length: p.approvalsNeeded }, (_, i) => h("i", { class: i < p.approvals ? "y" : "" }))), h("small", {}, h("b", { text: `${p.approvals} of ${p.approvalsNeeded}` }), p.complete ? " approved · ready to send" : ` approved · ${orList(p.canStillApprove.map((m) => (m === who ? "you" : m)))} can approve`))),
            // ONE CONTROL. A card takes no approval, no rejection and no send: what is approved is read first, in
            // full, on the proposal's own page, which this opens.
            h("div", { class: "acts one" }, go("Review", "", { data: { do: "open" }, onclick: () => (location.hash = at("waiting", p.id)) })),
        );
    };
    const ENDED = { executed: "Sent", rejected: "Rejected", expired: "Expired", withdrawn: "Withdrawn" };
    // (How it ended is the row's line. The proposer's reason, and what whoever closed it said, are theirs.)
    const ended = (c) =>
        h(
            "div",
            { class: "prow", data: { closed: String(c.id), outcome: c.outcome } },
            h("span", { class: `pc-ico${c.outcome === "executed" ? " ok" : ""}`, text: c.outcome === "executed" ? "✓" : "–" }),
            h("div", { class: "nm" }, h("b", { text: `${ENDED[c.outcome] ?? c.outcome} ${when(c.when)}` }), h("small", { text: `${c.methods.map((m) => `${m.service}: ${m.method}`).join(", ")} · proposed by ${c.proposer === who ? "you" : c.proposer}` }), c.reason && theirs(c.proposer, c.reason), c.closeReason && c.by && theirs(c.by, c.closeReason)),
        );
    const body = [];
    const section = (name, title, list) => list.length && body.push(h("h2", { class: body.length ? "" : "first", text: title, data: { section: name } }), list.map(row));
    section("ready", "Ready to send", ready);
    section("for-you", "Waiting for you", all);
    section("yours", "You proposed", mine);
    section("open", "Also open", others);
    if (!body.length) body.push(h("div", { class: "pcard", data: { card: "nothing-waiting" } }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico ok", text: "✓" }), h("div", { class: "pc-words" }, h("h3", { text: "Nothing is waiting" }), h("p", { class: "sub2", text: config.shared ? `What ${role} is asked to send shows here until enough of its people approve.` : "What the accounts you share ask you to approve shows here." })))));
    if (closed.length) body.push(h("h2", { text: "Done" }), h("div", { class: "list" }, [...closed].sort((a, b) => b.when - a.when).map(ended)));
    shell(body, SAMPLE);
};

const NOTHING_SENT = "Sample data: nothing was sent.";
const answer = async (p, what) => {
    try {
        if (what === "reject") await hooks.reject(p.id, "");
        else await hooks.withdraw(p.id);
    } catch (e) {
        await drawWaiting();
        return sayNot(what === "reject" ? "Not rejected" : "Not withdrawn", e);
    }
    const words = SAMPLE ? NOTHING_SENT : what === "reject" ? "Rejected." : "Withdrawn.";
    // (From the proposal's own page it is back to the list, which is drawn anew: said once that is drawn.)
    if (tabNow().id !== undefined) return (sayNext = words), void (location.hash = at("waiting"));
    await drawWaiting();
    say(words);
};

/**
 * THE SEND OF A PROPOSAL THAT HAS ITS APPROVALS. THE ACCOUNT PAYS FIRST: `hooks.sendPreApproved` is the account's own
 * send, and nothing of the person's goes with it. Only where that is answered "the account is out of fuel" is the
 * person OFFERED to pay for it (`offerToPay`), and nothing of theirs is sent unless they press that. The page keeps
 * no memory of an account that was out of fuel: every send tries the account first.
 *
 * `approved`: what is said of its approvals ("Approved. 2 of 2 have approved."). `withApproval`: this is the send
 * that follows the person's own approval, which completed it (what is said after says the approval too).
 */
const sendApproved = async (p, who, approved, withApproval) => {
    let became;
    try {
        became = await hooks.sendPreApproved(p.id);
    } catch (e) {
        // (The proposal is drawn again as it is: approved by enough, with "Send now".)
        await drawWaiting();
        return withApproval ? say(`${approved} Not sent: ${why(e)}`, true, "approved-not-sent") : sayNot("Not sent", e);
    }
    if (became.sent) sent.add(p.id);
    await drawWaiting();
    if (became.sent) return withApproval ? say(SAMPLE ? NOTHING_SENT : "Approved and sent.", false, "approved-and-sent") : say(SAMPLE ? NOTHING_SENT : "Sent.");
    // (Only on the proposal's own page, where the person pressed: not over whatever they went to meanwhile.)
    const { tab, id } = tabNow();
    if (tab === "waiting" && id === p.id) offerToPay(p, who, became.outOfFuel, approved);
};

/**
 * THE OFFER for an account that is out of fuel: the person may pay for the send themselves. A sheet over the
 * proposal's page; the account it names is the one whose send was refused. "Not now" sends nothing and leaves the
 * proposal as it is, approved and ready to send. "Pay from <person>" is the one control here that sends: the same
 * send as the person's own, which the person pays for (`hooks.payAndSend`). Nothing is kept of either answer.
 *
 * WHAT THE PERSON PAYS FOR IS SAID IN THE QUESTION ITSELF: the send, AND THE SPACE IT USES. Whoever pays for a
 * transaction pays for what its actions store, and that space is then the person's, not the account's: it does
 * not come back to them when the account removes what was stored.
 */
const offerToPay = (p, who, broke, approved) => {
    const notSent = `${approved} Not sent`;
    let sending = false;
    const close = () => {
        veil.remove();
        for (const behind of page.children) behind.inert = false;
    };
    const notNow = () => {
        if (sending) return;
        close();
        say(`${notSent}: @${hooks.nameOf(broke)} is out of fuel.`, true, "approved-not-sent");
    };
    const pay = async (event) => {
        // (While it is on its way neither control can be pressed, and Escape leaves nothing.)
        sending = true;
        for (const b of acts.children) b.disabled = true;
        event.currentTarget.textContent = "Sending…";
        try {
            await hooks.payAndSend(p.id);
        } catch (e) {
            close();
            await drawWaiting();
            // (In a role the host turns the person's send into a proposal of the role's: said as that, calmly.)
            return reasonOf(e).startsWith(PROPOSED) ? sayNot("Not sent", e) : say(`${notSent}: ${why(e)}`, true, "approved-not-sent");
        }
        sent.add(p.id);
        close();
        await drawWaiting();
        say(`Sent. Paid from @${who}.`, false, "sent-paid");
    };
    const acts = h("div", { class: "acts" }, go("Not now", "quiet", { data: { do: "not-now" }, onclick: notNow }), go(`Pay from ${who}`, "", { data: { do: "pay" }, onclick: pay }));
    // (`.veil` covers the page's frame; held to the window, since the proposal's page scrolls under it.)
    const veil = h(
        "div",
        { class: "veil", id: "offer", data: { offer: broke }, vars: { position: "fixed" }, onkeydown: (event) => event.key === "Escape" && notNow() },
        h("div", { class: "sheet", role: "dialog", "aria-modal": "true", "aria-labelledby": "offer-title", tabindex: "-1" }, h("h3", { id: "offer-title", text: `@${hooks.nameOf(broke)} is out of fuel` }), h("p", { text: `${notSent}.` }), h("p", { text: `Pay for sending it from @${who}, including the space it uses?` }), acts),
    );
    // What is behind the sheet cannot be pressed while it is open, by the keyboard either.
    for (const behind of page.children) behind.inert = true;
    page.append(veil);
    veil.firstChild.focus();
};

const openProposal = (p, told, who, maySend) => {
    const done = sent.has(p.id);
    const own = p.proposer === who;
    const mayApprove = p.canStillApprove.includes(who) && !p.expired;
    const ready = p.complete && !p.expired; // approved by enough, not sent yet
    const last = p.approvalsNeeded - p.approvals <= 1;
    const dot = (yes, n) => h("span", { class: `d${yes ? " y" : ""}`, text: yes ? "✓" : String(n) });
    const twoStep = h("div", { class: "two-step" }, dot(done, 1), h("span", {}, h("b", { text: "Your approval" })), h("span", { class: `ln${done ? " y" : ""}` }), dot(done, 2), h("span", { text: `Sent as ${hooks.nameOf(p.sentAs)}` }));
    const finish = h("div", { class: "finish" });
    // A PRESS THAT IS ON ITS WAY, until the chain shows it (the hooks' part): the pressed button says so ("Approving…",
    // "Rejecting…", "Withdrawing…", "Sending…") and none of the proposal's controls can be pressed meanwhile. However
    // long that takes, nothing else is said: no clock ends it.
    const busy = (event, text) => {
        for (const b of finish.children) b.disabled = true;
        event.currentTarget.textContent = text;
    };
    const approvedSoFar = (now) => `Approved.${now ? ` ${now.approvals} of ${now.approvalsNeeded} have approved.` : ""}`;
    // "Send now", on a proposal that is ready: the account's send again (it may have fuel by now), and the offer
    // only where it is out of fuel still.
    const send = go("Send now", "lg", {
        data: { do: "send" },
        onclick: async (event) => {
            busy(event, "Sending…");
            await sendApproved(p, who, approvedSoFar(p), false);
        },
    });
    if (done) finish.append(go("Sent", "lg off", { disabled: true }));
    // (Ready: "Send now" for a member who may propose or approve, whether or not they approved it. Whoever may only
    // look is shown that it is ready, and no control for it.)
    else if (ready) finish.append(...[own && go("Withdraw", "lg quiet", { data: { do: "withdraw" }, onclick: (event) => (busy(event, "Withdrawing…"), answer(p, "withdraw")) }), maySend && send].filter(Boolean));
    else if (own) finish.append(go("Withdraw", "lg quiet", { data: { do: "withdraw" }, onclick: (event) => (busy(event, "Withdrawing…"), answer(p, "withdraw")) }));
    else if (mayApprove)
        finish.append(
            go("Reject", "lg danger", { data: { do: "reject" }, onclick: (event) => (busy(event, "Rejecting…"), answer(p, "reject")) }),
            go(last ? "Approve and send" : "Approve", "lg", {
                data: { do: "approve" },
                onclick: async (event) => {
                    busy(event, "Approving…");
                    // ONE BUTTON, AT MOST TWO SENDS: the person's approval (their own transaction), then, when that
                    // made it complete, the send itself: the account's own, paid by the account. WHAT IS SAID AFTER
                    // keeps the two apart: an approval that was taken is said as taken, whatever became of the send.
                    let complete;
                    try {
                        complete = await hooks.approve(p.id);
                    } catch (e) {
                        await drawWaiting();
                        return sayNot("Not approved", e);
                    }
                    const approved = approvedSoFar(await hooks.proposal(p.id).catch(() => null));
                    if (!complete) {
                        await drawWaiting();
                        return say(SAMPLE ? NOTHING_SENT : approved, false, "approved");
                    }
                    await sendApproved(p, who, approved, true);
                },
            }),
        );
    if (finish.children.length === 1) finish.classList.add("one");
    // THE LADDER: one step per account that must agree on the way, then the send.
    const ladder = h("div", { class: "chain" }, p.steps.flatMap((st, i) => [h("div", { class: `st${st.have < st.needed ? " now" : ""}` }, face(st.account, "sq sm"), h("div", {}, h("b", { text: hooks.nameOf(st.account) }), h("small", { text: `${st.have + (done && i === 0 ? 1 : 0)} of ${st.needed} approved` }))), h("span", { class: "arrow", text: "→" })]), h("div", { class: "st" }, h("div", {}, h("b", { text: done ? "Sent" : "Send" }), h("small", { text: `as ${hooks.nameOf(p.sentAs)}` }))));
    return [
        h("button", { class: "back plain", type: "button", text: "‹ Waiting", onclick: () => (location.hash = at("waiting")) }),
        h("div", { class: "acct-head" }, face(p.account, "sq"), h("div", { class: "grow2" }, h("b", { text: forWhom(p) }), h("div", { class: "sub2", text: `${p.approvalsNeeded} must approve` })), h("span", { class: "left", text: `◷ ${left(p.expires)}` })),
        // WHAT IS APPROVED: every action, in full, in the page's own words.
        h("div", { class: "told", data: { told: "" } }, told.map((t, i) => described(t, p.actions[i], i, told.length))),
        (p.steps.length > 1 || p.onBehalfOf.length > 0) && [h("h2", { text: "Steps" }), ladder],
        h(
            "div",
            { class: "facts" },
            // (The reason is the proposer's own: quoted, under their name.)
            h("div", { class: "fact" }, h("span", { class: "k", text: "Proposed by" }), h("div", { class: "v" }, h("div", { class: "who-row" }, face(p.proposer), h("div", {}, h("b", { text: p.proposer }), h("small", { text: when(p.proposed) }))), p.reason && theirs(p.proposer, p.reason))),
            h("div", { class: "fact" }, h("span", { class: "k", text: "Approved" }), h("div", { class: "v" }, p.approved.map((x) => h("div", { class: "who-row" }, face(x.member), h("div", {}, h("b", { text: x.member }), x.member === who && h("span", { class: "you", text: "you" })), h("span", { class: "st y", text: `✓ ${when(x.when)}` }))), done && h("div", { class: "who-row" }, face(who), h("div", {}, h("b", { text: who }), h("span", { class: "you", text: "you" })), h("span", { class: "st y", text: "✓ just now" })))),
            !done && h("div", { class: "fact" }, h("span", { class: "k", text: "Can approve" }), h("div", { class: "v" }, p.canStillApprove.map((m) => h("div", { class: "who-row" }, face(m, "wait"), h("div", {}, h("b", { text: m }), m === who && h("span", { class: "you", text: "you" })), h("span", { class: "st", text: "Not yet" }))))),
            h("div", { class: "fact" }, h("span", { class: "k", text: "Expires" }), h("div", { class: "v" }, when(p.expires), h("small", { text: "After that nothing is sent." }))),
        ),
        details(`proposal-${p.id}`, [["Number", String(p.id)], ...p.actions.map((a) => ["Action", `${a.service} · ${a.method}, sent by ${a.sender}`])]),
        // WHO PAYS FOR THE SEND: the account whose proposal it is. (Nothing is said here of the person's own fuel:
        // only the offer names it, where the account has none.)
        h("p", { class: "pays", text: `Sending uses the fuel of ${hooks.nameOf(p.account)}.` }),
        // THE CONTROLS STAY IN THE WINDOW (`.decide`: it holds to the bottom while what is above it scrolls), with
        // what must be known before approving in view beside them, and what just happened.
        h("div", { class: "decide", id: "decide" }, h("div", { class: "cautions" }, cautionsOf(told), controlLine(p)), h("div", { id: "said-here" }), finish.children.length > 0 && finish, mayApprove && last && twoStep),
    ];
};

// --------------------------------------------------------------------- start

const draw = async () => {
    // (Another tab, another account or another person: the field the person was in is left.)
    leaveField();
    // (What is watched goes by who is signed in and by the address: the Waiting tab of a shared account, or nothing.)
    watchWaiting();
    said = undefined;
    const next = sayNext;
    sayNext = undefined;
    if (!me) {
        document.title = "Account";
        return page.replaceChildren(h("div", { class: "pcard", data: { card: "nobody" } }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico", text: "?" }), h("div", { class: "pc-words" }, h("h3", { text: "Sign in to see your account" }), h("p", { class: "sub2", text: "Your sign-in key, your recovery partner and what waits for you are shown to you alone." }))), h("div", { class: "pc-acts" }, go("Sign in", "", { onclick: () => void account.signIn() }))));
    }
    const { tab } = tabNow();
    if (config.shared && !subject()) {
        // No account in the address. Where the page is told a shared account (Home shows it for the role in use),
        // that is the one.
        const told = me;
        if (await hooks.record(told).then((r) => r && r.status === "ok", () => false)) {
            if (told === me && !subject()) location.replace(`#/${told}/${tab}`);
            return;
        }
        document.title = "Shared account";
        return page.replaceChildren(h("div", { class: "pcard", data: { card: "no-account" } }, h("div", { class: "pc-head" }, h("span", { class: "pc-ico", text: "?" }), h("div", { class: "pc-words" }, h("h3", { text: "Which account?" }), h("p", { class: "sub2", text: "Open a shared account from your account menu: its page shows its people and what waits for approval." })))));
    }
    document.title = `${config.shared ? subject() : "Account"} · ${TABS.find(([k]) => k === tab)[1]}`;
    try {
        await (tab === "security" ? drawSecurity() : tab === "people" ? drawPeople() : drawWaiting());
        if (next) say(next);
    } catch (e) {
        shell(h("div", { class: "alert" }, h("span", { text: "⚠" }), h("div", {}, h("b", { text: "This could not be shown. " }), why(e))), tab !== "security" && SAMPLE);
    }
};

const width = () => (document.body.dataset.width = window.innerWidth <= 700 ? "narrow" : "wide");
width();
window.addEventListener("resize", width);
window.addEventListener("hashchange", () => void draw());
// At its own address the page draws its own top; in the dock the dock's one bar is the only one, and this page has none anyway.
document.documentElement.toggleAttribute("data-own-tab", ownsTab());

// The people of the account shown changed, whoever changed them: what is shown is read again (not while the person
// is in the middle of changing them here).
hooks.onMembersChanged?.((changed) => {
    if (!config.shared || changed !== subject()) return;
    const e = peopleEdit;
    if (e && (Object.keys(e.levels).length || e.added.length || e.removed.length || e.confirm)) return;
    peopleEdit = undefined;
    void draw();
});

account.on("change", (who) => {
    if (who === me && page.querySelector("#tab")) return;
    me = who ?? null;
    securityRead = undefined;
    peopleEdit = undefined;
    sent.clear();
    void draw();
});
void account.ready.then((who) => {
    me = who ?? null;
    void draw();
});
