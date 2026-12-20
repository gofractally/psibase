// UNION VOTE'S PAGES: what waits for you, a union, a motion.
//
// EVERYTHING SHOWN IS WHAT THE APP'S CLIENT PLUGIN ANSWERS, AS LIVE QUERIES (`/live.js`). This page asks the query
// service nothing, keeps nothing, and never decides to read: it opens the queries of the page it is, draws each
// answer as it comes, and says `check` to the plugin once when it is opened and after the person sent something
// (the plugin then reads again what it holds, and answers). A member's vote, a motion's carrying out and its
// closing are sent through the plugin. A member that is itself an account (a company) is not looked into: its own
// service is asked, through the host, whether it is deciding on its vote, and its answer is shown in its words
// with a way to its page.
//
// WHAT IS LIVE AND WHAT IS NOT. A union's members and votes, and its motions (a new motion, another member's
// vote, a motion's end), are kept current for its members and for the union itself: a change shows with nothing
// pressed. Anybody else's answer is as of when the person last did something here or opened a page. The plugin
// says which it is (`followed`); where an answer is not kept current the page's head says "not live", quietly,
// and nothing else. A voting period that ends with nobody doing anything shows when the plugin next hears from
// the chain, or reads.
//
// A MOTION'S ID IS A 64-BIT NUMBER. It is kept as the text the plugin says it by, and is sent as a BigInt: a
// JavaScript number holds no whole number above 2^53 exactly, and would name another motion.
//
// NO CLOCK. A motion shows when it closes, as the answer says it, and "Closed" only when the answer says so. The
// page counts nothing down, has no timer and never reads this device's clock.
//
// WORDS. On the screen: union, member, votes, motion. What the plumbing calls things (auth service, action, the
// packed arguments) is said only inside Details.
//
// WHO THE READER IS AMONG A UNION'S MEMBERS IS THE CLIENT PLUGIN'S TO SAY (gofractally/psibase#2718). `me` is the
// NAME signed in with, and is only shown. The plugin knows who is signed in and says it by number: `you` on a
// member's row, `yours` (the votes held), and on a motion `voted` and `youMoved`.
//
// AN ACCOUNT HAS TWO TEXTS. The plugin says both of every account: `account` (as the network words it: the name
// where it has one) is for showing, and `number` (the text of the account's number) is what two mentions of one
// account are matched by.
import { account, ownsTab } from "/common/common-lib.js";
import { SERVICE, count, details, f, face, h, plugin, proposedNotice, reasonOf, span, standing, time, top, when } from "/lib.js";
import { check, watch } from "/live.js";

const page = document.getElementById("page");
const here = new URLSearchParams(location.search);
let me = null;

/** The place for what just happened: `done`, `bad` (a refusal, "nothing was sent") or `proposed` (it waits for others). It stays until the next thing is sent. */
let said;
const say = (text, kind = "done") => void (said = text ? { text, kind } : undefined);
const saidLine = () => said && h("p", { id: "said", class: `uv-said${said.kind === "done" ? "" : ` ${said.kind}`}`, role: "status", data: { kind: said.kind }, text: said.text });

const link = (label, query, cls = "") => h("a", { class: cls, href: `/${query}`, text: label });
/** The way to a union's page. (An account's text may begin with `#`, which an address would take for its own.) */
const toUnion = (account) => `?union=${encodeURIComponent(account)}`;

/** What each open query said last (`/live.js` `itemOf`); nothing under a name: it has not answered yet. */
const got = {};
/** Something was sent and the plugin has not read again yet: nothing more is sent meanwhile. */
let busy = false;

// ------------------------------------------------------------------ a motion

const tally = (m) => {
    const pct = (v) => `${Number(m.total) ? (Number(v) / Number(m.total)) * 100 : 0}%`;
    const out = Number(m.total) - Number(m.yes) - Number(m.no);
    return h(
        "div",
        { class: "uv-tally", data: { yes: m.yes, no: m.no, total: m.total, needed: m.needed } },
        h("div", { class: "uv-bar", role: "img", "aria-label": `${m.yes} of ${m.total} votes say yes; ${m.needed} pass it` }, h("i", { class: "y", vars: { width: pct(m.yes) } }), h("i", { class: "n", vars: { width: pct(m.no) } }), h("span", { class: "uv-mark", vars: { left: pct(m.needed) } }, h("em", { text: `${m.needed} to pass` }))),
        h("div", { class: "uv-leg" }, h("span", {}, h("i", { class: "y" }), "Yes ", h("b", { text: String(m.yes) })), h("span", {}, h("i", { class: "n" }), "No ", h("b", { text: String(m.no) })), h("span", {}, h("i"), "Not voted ", h("b", { text: String(out) })), h("span", { class: "q", text: `More than half of all ${m.total} votes must say yes` })),
    );
};

/** When a motion closes, or how it ended: all of it from the answer. Nothing here counts down and nothing reads this device's clock. */
const clock = (m) => {
    const box = h("div", { class: `uv-clock${m.executed ? " done" : ""}`, data: { state: m.state } });
    const closes = when(time(m.closes));
    if (m.executed) box.append(h("b", { text: "Carried out" }), h("span", { text: `${m.yes} of ${m.total} votes yes` }), h("small", { text: when(time(m.ended)) }));
    else if (m.state === "withdrawn") box.append(h("b", { text: "Withdrawn" }), h("span", { text: "taken back by its proposer" }), h("small", { text: when(time(m.ended)) }));
    else if (m.closed) box.append(h("b", { text: "Closed" }), h("span", { text: m.passed ? "passed, but was not sent in time" : "did not pass" }), h("small", { text: closes }));
    else box.append(h("b", { text: "Open" }), h("span", { text: m.passed ? "it can be sent until" : "voting closes" }), h("small", { text: closes }));
    return box;
};

/** The packed arguments of an action, for Details. */
const hex = (bytes) => [...bytes].map((b) => Number(b).toString(16).padStart(2, "0")).join("");

// WHAT THE PLUGIN'S ANSWER DOES NOT HOLD, asked once for the motion shown and again only when what it was asked
// about changed: what the motion does, in each action's owner's words, and what each member who has not voted is
// doing about it, by its own service's answer. Both go through the host to other apps; neither reads the chain
// for this page.
/** `{ of, lines }`: the motion's id and what it does; `lines` null: nobody answered, plain lines are drawn. */
let described;
/** `{ of, seats }`: which members were asked about (their numbers' texts, joined), and each one's answer by that text. */
let seated;
const describe = (m) => {
    if (described?.of === m.id) return;
    described = { of: m.id, lines: undefined };
    plugin("describe", [BigInt(m.id)])
        .then((lines) => lines.map((d) => ({ headline: f(d, "headline"), service: f(d, "service") })))
        .catch(() => null)
        .then((lines) => {
            if (described.of !== m.id) return;
            described.lines = lines;
            draw();
        });
};
const seat = (m) => {
    // Not the reader: its own row is its own to act on.
    const asked = m.closed ? [] : m.notVoted.filter((x) => !x.you).map((x) => x.number);
    const of = `${m.id}:${asked.join(",")}`;
    if (seated?.of === of) return;
    const before = seated?.seats;
    seated = { of, seats: asked.length ? undefined : new Map() };
    if (!asked.length) return;
    plugin("seats", [BigInt(m.id), asked])
        .then((all) => new Map(all.map((s) => [f(s, "member"), { state: f(s, "state"), headline: f(s, "headline"), service: f(s, "service"), link: f(s, "link") }])))
        // No answer: each member simply has not voted.
        .catch(() => new Map())
        .then((seats) => {
            if (seated.of !== of) return;
            seated.seats = seats;
            draw();
        });
    // (What was known of them stays drawn until the new answer is here.)
    if (before) seated.shown = before;
};

const does = (m) => {
    const lines = described?.lines ?? m.actions.map((a) => ({ headline: `${a.service}: ${a.method}`, service: a.service }));
    return h("div", { class: "uv-says", data: { says: "" } }, lines.map((l) => h("div", { text: l.headline }, h("small", { text: `sent as ${m.union} · described by ${l.service}` }))));
};

const appAddress = (service, path) => `${location.protocol}//${service}.${location.host.split(".").slice(1).join(".")}${path}`;

/** `m`: the motion; `x`: a member of its union; `seats`: by the text of each member's number. */
const memberRow = (m, x, seats) => {
    const vote = m.votes.find((v) => v.number === x.number);
    const you = x.you;
    const seat = seats.get(x.number);
    const sayIt = vote
        ? h("span", { class: `uv-v ${vote.yes ? "yes" : "no"}`, text: vote.yes ? "Yes" : "No" })
        : seat && seat.state !== "none"
          ? h("span", {}, h("span", { class: "uv-asked", text: `${seat.state} — ${seat.headline ?? ""}` }), seat.service && seat.link ? [" · ", h("a", { class: "open", href: appAddress(seat.service, seat.link), text: `Open ${x.account}'s page ›` })] : null)
          : h("span", { class: "uv-none", text: m.closed ? (you ? "You did not vote" : `${x.account} did not vote`) : you ? "You have not voted" : `${x.account} has not voted` });
    return h(
        "div",
        { class: `uv-row${you ? " mine" : ""}`, data: { member: x.account, vote: vote ? (vote.yes ? "yes" : "no") : "", seat: seat?.state ?? "" } },
        h("div", { class: "uv-who" }, face(x.account), h("span", { text: x.account }), you && h("i", { text: "you" })),
        h("div", { class: "uv-w" }, String(x.votes), h("small", { text: " votes" })),
        h("div", { class: "uv-say" }, sayIt),
    );
};

/**
 * Sends one thing through the plugin, says what came of it, and has the client plugin read again: its answers
 * then draw what the chain says now. Until it has read, nothing more is sent from here.
 */
const send = async (button, sending, method, params, done) => {
    busy = true;
    for (const b of page.querySelectorAll("button.uv-btn")) b.disabled = true;
    button.textContent = sending;
    try {
        await plugin(method, params);
        say(done);
    } catch (e) {
        // In a role the send may have become a proposal: that is neither done nor refused, and is said calmly in
        // the host's words. Nothing here changed (the vote is not cast, the motion not sent), so nothing says so.
        const waits = proposedNotice(reasonOf(e));
        if (waits) say(waits, "proposed");
        else say(`Nothing was sent. ${reasonOf(e)}`, "bad");
    }
    draw();
    await check();
    busy = false;
    draw();
};

const act = (cls, name, text, sending, method, params, done) => h("button", { class: cls, type: "button", disabled: busy, data: { act: name }, text, onclick: (e) => send(e.currentTarget, sending, method, params, done) });

/** `mine`: the reader's own row among the members, if it has one. What the reader did in the motion is the motion's own (`voted`, `youMoved`). */
const yourPart = (m, mine) => {
    const parts = [];
    if (m.closed) {
        // (Past its voting period and not filed yet: it reads `expired` already, and has no time of ending.)
        if (!m.executed && !m.ended) parts.push(h("p", { class: "uv-fee", text: "Voting is over. Closing it files it under past motions." }), h("div", { class: "uv-acts one" }, act("uv-btn", "close", "File it as closed", "Closing…", "close", [BigInt(m.id)], "Filed as closed.")));
        else parts.push(h("p", { class: "uv-fee", text: "Nothing is left to do here." }));
        return parts;
    }
    if (m.passed) {
        parts.push(h("p", { class: "uv-note", text: `This motion has passed: ${m.yes} of ${m.total} votes said yes. It is carried out by sending it, which anybody may do.` }));
        parts.push(h("div", { class: "uv-acts one" }, act("uv-btn yes", "execute", "Send it now", "Sending…", "execute", [m.union, BigInt(m.id)], "Sent. The motion was carried out.")));
        parts.push(h("p", { class: "uv-fee", text: `Sending is charged to ${m.union}, not to you.` }));
        return parts;
    }
    if (!me) parts.push(h("p", { class: "uv-fee", text: "Sign in as a member to vote." }));
    else if (!mine) parts.push(h("p", { class: "uv-fee", text: `You are not a member of ${m.union}, so you have no vote here.` }));
    else if (m.voted) parts.push(h("p", { class: "uv-fee", text: `You voted ${m.voted} with ${count(mine.votes, "vote")}. Nothing more is needed from you.` }));
    else {
        if ((Number(m.yes) + mine.votes) * 2 > Number(m.total)) parts.push(h("p", { class: "uv-note" }, h("b", { text: `Your ${count(mine.votes, "vote")} would pass this motion.` })));
        parts.push(h("div", { class: "uv-acts" }, act("uv-btn", "vote-no", "Vote no", "Voting…", "vote", [BigInt(m.id), false], "You voted no."), act("uv-btn yes", "vote-yes", "Vote yes", "Voting…", "vote", [BigInt(m.id), true], "You voted yes.")));
        parts.push(h("p", { class: "uv-fee", text: `Voting uses your own network allowance. Your vote counts for ${count(mine.votes, "vote")} and cannot be changed.` }));
    }
    if (m.youMoved) parts.push(h("div", { class: "uv-acts one" }, act("uv-btn", "withdraw", "Withdraw this motion", "Withdrawing…", "close", [BigInt(m.id)], "Withdrawn.")));
    return parts;
};

/** A page that could not be read: why, and a way to have the plugin read again. */
const unread = (why) => [top(null, me), h("div", { class: "uv-body" }, h("p", { class: "uv-note bad", role: "alert", text: `This page could not be read. ${why}` }), h("div", { class: "uv-acts one" }, h("button", { class: "uv-btn", type: "button", text: "Try again", onclick: again })))];
const waitingPage = () => [top(null, me), h("div", { class: "uv-body" }, h("p", { class: "uv-wait", text: "Reading…" }))];

let membersOf;
const motionPage = (id) => {
    const item = got.motion;
    if (!item) return waitingPage();
    if (item.error) return unread(item.error);
    const m = item.data.motion;
    if (!m) return [top(null, me), h("div", { class: "uv-body" }, link("‹ Your unions", "", "uv-back"), h("p", { class: "uv-note bad", text: `There is no motion ${id}. Motions that ended long ago are not kept.` }))];
    // The motion's union, for its members: asked for once the motion says which it is.
    if (membersOf !== m.unionNumber) {
        membersOf = m.unionNumber;
        open("members", { account: m.unionNumber });
    }
    describe(m);
    seat(m);
    const union = got.members?.data?.union;
    if (got.members?.error) return unread(got.members.error);
    if (got.members && !union) return unread(`Its union ${m.union} is not found.`);
    // (Drawn whole: once the members are here and the other apps were asked what they say of it.)
    const seats = seated.seats ?? seated.shown;
    if (!union || described.lines === undefined || !seats) return waitingPage();
    const everyone = union.members;
    const mine = everyone.find((x) => x.you);
    document.title = `${m.title} · ${m.union}`;
    return [
        // (Kept current only for the union's members and the union: the plugin says so on each answer.)
        top(union, me, mine, item.followed && got.members.followed),
        h(
            "div",
            { class: "uv-body", data: { motion: m.id, state: m.state, passed: String(m.passed) } },
            link(`‹ ${m.union}`, toUnion(m.union), "uv-back"),
            h("div", { class: "uv-kick", text: `Motion ${m.id} · moved by ${m.proposer} · ${when(time(m.opened))}` }),
            h("div", { class: "uv-grid" }, h("h2", { class: "uv-motion", text: m.title }), clock(m)),
            saidLine(),
            h("h2", { class: "uv-h", text: "What happens if it passes" }),
            does(m),
            h("h2", { class: "uv-h", text: "Tally, by votes held" }),
            tally(m),
            h("h2", { class: "uv-h", text: "Your part" }),
            yourPart(m, mine),
            h("h2", { class: "uv-h", text: "Members" }),
            h("div", { class: "uv-rows" }, everyone.map((x) => memberRow(m, x, seats))),
            details(`motion-${m.id}`, [
                ["Governed with", `Union Vote (auth service ${SERVICE})`],
                ["Rule", `yes votes × 2 > all votes (${m.needed} of ${m.total}), before ${m.closes}`],
                ["State", m.state],
                ...m.actions.map((a, i) => [`Action ${i + 1}`, `${a.sender} → ${a.service}::${a.method} ${hex(a.rawData)}`]),
            ]),
        ),
    ];
};

// ------------------------------------------------------------------- a union

const motionItem = (m) => {
    const [word, cls] = standing(m);
    const sub = m.closed ? `${m.yes} of ${m.total} votes yes · ${when(time(m.ended || m.closes))}` : `${m.yes} of ${m.total} votes yes, ${m.needed} pass it · closes ${when(time(m.closes))}`;
    return h("a", { class: "uv-item", href: `/?motion=${m.id}`, data: { motion: m.id, state: m.state } }, h("b", { text: m.title }), h("span", { class: `uv-chip ${cls}`, text: word }), h("small", { text: `Motion ${m.id} · moved by ${m.proposer} · ${sub}` }));
};

const unionPage = (name) => {
    const item = got.union;
    if (!item) return waitingPage();
    if (item.error) return unread(item.error);
    const { union, motions } = item.data;
    if (!union) return [top(null, me), h("div", { class: "uv-body" }, link("‹ Your unions", "", "uv-back"), h("p", { class: "uv-note bad", text: `${name} is not a union here.` }))];
    const members = union.members;
    const mine = members.find((x) => x.you);
    const voting = (motions ?? []).filter((m) => !m.closed);
    const past = (motions ?? []).filter((m) => m.closed);
    document.title = `${union.account} · Union Vote`;
    return [
        top(union, me, mine, item.followed),
        h(
            "div",
            { class: "uv-body", data: { union: union.account, total: union.totalVotes } },
            link("‹ Your unions", "", "uv-back"),
            saidLine(),
            h("div", { class: "uv-kick", text: `${count(members.length, "member")} · ${union.totalVotes} votes · a motion passes at ${union.needed} · voting stays open ${span(union.period)}` }),
            !union.governed && h("p", { class: "uv-note bad", text: `${union.account} has set its members here but does not act by motion yet.` }),
            h("h2", { class: "uv-h", text: "Open motions" }),
            voting.length ? h("div", { class: "uv-list" }, voting.map(motionItem)) : h("p", { class: "uv-dim", text: "No motion is open." }),
            h("p", { class: "uv-fee", text: `A member opens a motion by acting as ${union.account} in any app: what they try to send becomes a motion here.` }),
            h("h2", { class: "uv-h", text: "Members" }),
            h(
                "div",
                { class: "uv-rows" },
                members.map((x) => h("div", { class: `uv-row${x.you ? " mine" : ""}`, data: { member: x.account, votes: x.votes } }, h("div", { class: "uv-who" }, face(x.account), h("span", { text: x.account }), x.you && h("i", { text: "you" })), h("div", { class: "uv-w" }, String(x.votes), h("small", { text: " votes" })), h("div", { class: "uv-say uv-dim", text: `${Math.round((x.votes / Number(union.totalVotes)) * 1000) / 10}% of all votes` }))),
            ),
            h("h2", { class: "uv-h", text: "Past motions" }),
            past.length ? h("div", { class: "uv-list" }, past.map(motionItem)) : h("p", { class: "uv-dim", text: "None yet." }),
            details(`union-${union.account}`, [
                ["Governed with", `Union Vote (auth service ${SERVICE})`],
                ["Rule", "a motion passes when yes votes × 2 > all votes, before its voting period ends"],
                ["Voting period", `${union.period} seconds`],
                ["Members changed", `${union.changes} times, last ${union.changed}`],
            ]),
        ),
    ];
};

// ---------------------------------------------------------------------- home

// (Made once: what somebody is typing into it is theirs, whatever is drawn around it.)
const find = h("input", { class: "uv-box", name: "union", placeholder: "A union's account name", autocomplete: "off", autocapitalize: "none", maxlength: "18", "aria-label": "A union's account name" });
const finder = h("form", { class: "uv-find", onsubmit: (e) => (e.preventDefault(), find.value.trim() && location.assign(`/?union=${encodeURIComponent(find.value.trim().toLowerCase())}`)) }, find, h("button", { class: "uv-btn", type: "submit", text: "Open" }));

const homePage = () => {
    if (!me) return [top(null, me), h("div", { class: "uv-body" }, h("p", { class: "uv-note", text: "Sign in to see the unions you are a member of and what waits for your vote." }), h("h2", { class: "uv-h", text: "Open a union" }), finder)];
    const item = got.home;
    if (!item) return waitingPage();
    if (item.error) return unread(item.error);
    const unions = item.data.unions ?? [];
    const awaiting = item.data.awaiting ?? [];
    return [
        // (What waits is motions of the reader's own unions: the plugin says whether the answer is kept current.)
        top(null, me, undefined, item.followed),
        h(
            "div",
            { class: "uv-body", data: { waiting: awaiting.length } },
            h("h2", { class: "uv-h", text: "Waiting for your vote" }),
            awaiting.length ? h("div", { class: "uv-list" }, awaiting.map(motionItem)) : h("p", { class: "uv-dim", text: "Nothing waits for you." }),
            h("h2", { class: "uv-h", text: "Your unions" }),
            unions.length
                ? h("div", { class: "uv-list" }, unions.map((u) => h("a", { class: "uv-item", href: `/${toUnion(u.account)}`, data: { union: u.account } }, h("b", { text: u.account }), h("span", { class: "uv-chip", text: count(u.yours, "vote") }), h("small", { text: `${count(u.members.length, "member")} · ${u.totalVotes} votes · a motion passes at ${u.needed}` }))))
                : h("p", { class: "uv-dim", text: "You are not a member of a union." }),
            h("h2", { class: "uv-h", text: "Open a union" }),
            finder,
        ),
    ];
};

// --------------------------------------------------------------------- start

const motionId = here.has("motion") ? here.get("motion").replace(/\D/g, "") : null;
const unionName = here.has("union") ? here.get("union").toLowerCase().replace(/[^a-z0-9#-]/g, "") : null;

/** Draws the page from what the queries said last. Nothing is read here. */
function draw() {
    // (What somebody is typing stays theirs: the field is the same element, and keeps its place in the text.)
    const typing = document.activeElement === find ? [find.selectionStart, find.selectionEnd] : null;
    page.replaceChildren(...(motionId !== null ? motionPage(motionId) : unionName !== null ? unionPage(unionName) : homePage()));
    if (typing && find.isConnected) find.focus(), find.setSelectionRange(...typing);
}

/** Opens the query `name` (one of ../queries) for as long as the page is: each answer is kept and drawn. */
const opened = new Map();
function open(name, variables) {
    opened.get(name)?.stop();
    delete got[name];
    opened.set(name, {
        variables,
        stop: watch(name, variables, (item) => {
            got[name] = item;
            draw();
        }),
    });
}

/** "Try again": a query that ended is opened anew (nothing arrives on it by itself any more), and the plugin reads again what it holds. */
function again() {
    for (const [name, { variables }] of [...opened]) if (got[name]?.ended) open(name, variables);
    draw();
    void check();
}

if (!ownsTab()) document.documentElement.dataset.dock = "";
me = (await account.ready) ?? null;
if (motionId !== null) open("motion", { id: motionId });
else if (unionName !== null) open("union", { account: unionName });
else if (me) open("home", {});
draw();
// THE PAGE WAS OPENED (the person went somewhere): the plugin reads again what it already holds of this page.
// Nothing else here asks it to: not an event, not the window being shown, not time.
void check();
