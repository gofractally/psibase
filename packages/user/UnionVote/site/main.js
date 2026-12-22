// UNION VOTE'S PAGES: what waits for you, a union, a motion.
//
// Everything shown is the union's record as the query service answers it now. A member's vote, a motion's carrying
// out and its closing are sent through the plugin. A member that is itself an account (a company) is not looked
// into: its own service is asked, through the host, whether it is deciding on its vote, and its answer is shown in
// its words with a way to its page.
//
// WORDS. On the screen: union, member, votes, motion. What the plumbing calls things (auth service, action, the
// packed arguments) is said only inside Details.
//
// WHO THE READER IS AMONG A UNION'S MEMBERS IS THE CLIENT PLUGIN'S TO SAY (gofractally/psibase#2718). `me` is the
// NAME signed in with. The union's record names every account by the text of its NUMBER, which for an account whose
// name does not fit the number is `#…` and never the name. So nothing here compares `me` with an account of the
// record. The client plugin knows who is signed in and says it by number: `you` on a member's row, `yours` (the
// votes held), and on a motion `voted` and `you_moved` (`seen`, `partIn`). `me` is only shown, and put into a
// question as the name it is.
//
// AN ACCOUNT HAS TWO TEXTS, AND THIS PAGE IS HANDED BOTH. What the client plugin answers (`seen`, `unions`) comes
// through the network's host, which words an account by its NAME; what this page asks the query service itself
// (`ask`), and what an event says, is the text of the account's NUMBER. For most accounts the two are one text. So
// an account of the plugin's is never looked for in the record by `account` (that is for showing), but by `number`:
// the text of its number, which the plugin says beside it.
import { account, clientPlugin, leaveField, ownsTab, quietField } from "/common/common-lib.js";
import { MOTION, SERVICE, UNION, ask, redrawsOn, count, details, f, face, h, plugin, proposedNotice, reasonOf, span, standing, time, top, when } from "/lib.js";

const page = document.getElementById("page");
const here = new URLSearchParams(location.search);
let me = null;

/** The place for what just happened: `done`, `bad` (a refusal, "nothing was sent") or `proposed` (it waits for others). */
let said;
const say = (text, kind = "done") => void (said = text ? { text, kind } : undefined);
const saidLine = () => said && h("p", { id: "said", class: `uv-said${said.kind === "done" ? "" : ` ${said.kind}`}`, role: "status", data: { kind: said.kind }, text: said.text });

const link = (label, query, cls = "") => h("a", { class: cls, href: `/${query}`, text: label });
/** The way to a union's page. (An account's text may begin with `#`, which an address would take for its own.) */
const toUnion = (account) => `?union=${encodeURIComponent(account)}`;

/** A union as the reader reads it, by the client plugin: its members (`you`: the reader's own row) and its motions. */
const seen = (account) => clientPlugin().call("union", { account });
/** The motion `m` as the reader reads it: what the reader voted (`voted`) and whether the reader moved it (`you_moved`). */
const partIn = (union, m) => union.motions.find((x) => String(x.id) === String(m.id));

// ------------------------------------------------------------------ a motion

const tally = (m) => {
    const pct = (v) => `${m.total ? (Number(v) / Number(m.total)) * 100 : 0}%`;
    const out = Number(m.total) - Number(m.yes) - Number(m.no);
    return h(
        "div",
        { class: "uv-tally", data: { yes: m.yes, no: m.no, total: m.total, needed: m.needed } },
        h("div", { class: "uv-bar", role: "img", "aria-label": `${m.yes} of ${m.total} votes say yes; ${m.needed} pass it` }, h("i", { class: "y", vars: { width: pct(m.yes) } }), h("i", { class: "n", vars: { width: pct(m.no) } }), h("span", { class: "uv-mark", vars: { left: pct(m.needed) } }, h("em", { text: `${m.needed} to pass` }))),
        h("div", { class: "uv-leg" }, h("span", {}, h("i", { class: "y" }), "Yes ", h("b", { text: m.yes })), h("span", {}, h("i", { class: "n" }), "No ", h("b", { text: m.no })), h("span", {}, h("i"), "Not voted ", h("b", { text: String(out) })), h("span", { class: "q", text: `More than half of all ${m.total} votes must say yes` })),
    );
};

const clock = (m) => {
    const box = h("div", { class: "uv-clock", data: { state: m.state } });
    const closes = time(m.closes);
    const draw = () => {
        const left = (closes - Date.now()) / 1000;
        if (m.executed) (box.className = "uv-clock done"), box.replaceChildren(h("b", { text: "Carried out" }), h("span", { text: `${m.yes} of ${m.total} votes yes` }), h("small", { text: when(time(m.ended)) }));
        else if (m.state === "withdrawn") box.replaceChildren(h("b", { text: "Withdrawn" }), h("span", { text: "taken back by its proposer" }), h("small", { text: when(time(m.ended)) }));
        else if (m.closed || left <= 0) box.replaceChildren(h("b", { text: "Closed" }), h("span", { text: m.passed ? "passed, but was not sent in time" : "did not pass" }), h("small", { text: when(closes) }));
        else box.replaceChildren(h("b", { text: span(left) }), h("span", { text: m.passed ? "left to send it" : "until voting closes" }), h("small", { text: when(closes) }));
    };
    draw();
    if (!m.closed) {
        const tick = setInterval(() => (box.isConnected ? draw() : clearInterval(tick)), 1000);
    }
    return box;
};

/** What the motion does, each action in its owner's words (asked through the host); plain lines if nobody answers. */
const does = async (m) => {
    let lines;
    try {
        lines = (await plugin("describe", [Number(m.id)])).map((d) => ({ headline: f(d, "headline"), service: f(d, "service") }));
    } catch {
        lines = m.actions.map((a) => ({ headline: `${a.service}: ${a.method}`, service: a.service }));
    }
    return h("div", { class: "uv-says", data: { says: "" } }, lines.map((l) => h("div", { text: l.headline }, h("small", { text: `sent as ${m.account} · described by ${l.service}` }))));
};

/** What each member who has not voted is doing about it, by its own service's answer, under the record's text of the member. Not the reader: `yours` is the reader's own row, if it has one. */
const seatsOf = async (m, yours) => {
    const seats = new Map();
    const asked = m.notVoted.map((x) => x.account).filter((a) => a !== yours?.number);
    if (m.closed || asked.length === 0) return seats;
    try {
        for (const s of await plugin("seats", [Number(m.id), asked])) seats.set(f(s, "member"), { state: f(s, "state"), headline: f(s, "headline"), service: f(s, "service"), link: f(s, "link") });
    } catch {
        // No answer: each member simply has not voted.
    }
    return seats;
};

const appAddress = (service, path) => `${location.protocol}//${service}.${location.host.split(".").slice(1).join(".")}${path}`;

/** `m`: the motion's record; `x`: a member as the client plugin says it; `seats`: by the record's text of each member. */
const memberRow = (m, x, seats) => {
    const vote = m.votes.find((v) => v.member === x.number);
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

/** Sends one thing through the plugin, says what came of it, and reads again. */
const send = async (button, sending, method, params, done) => {
    const label = button.textContent;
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
        button.textContent = label;
    }
    await draw();
};

/** `mine`: the reader's own row among the members, if it has one; `part`: the motion as the reader reads it (`partIn`). */
const yourPart = (m, mine, part) => {
    const voted = part?.voted;
    const parts = [];
    if (m.closed) {
        // (Past its voting period and not filed yet: it reads `expired` already, and has no time of ending.)
        if (!m.executed && !m.ended) parts.push(h("p", { class: "uv-fee", text: "Voting is over. Closing it files it under past motions." }), h("div", { class: "uv-acts one" }, h("button", { class: "uv-btn", type: "button", data: { act: "close" }, text: "File it as closed", onclick: (e) => send(e.currentTarget, "Closing…", "close", [Number(m.id)], "Filed as closed.") })));
        else parts.push(h("p", { class: "uv-fee", text: "Nothing is left to do here." }));
        return parts;
    }
    if (m.passed) {
        parts.push(h("p", { class: "uv-note", text: `This motion has passed: ${m.yes} of ${m.total} votes said yes. It is carried out by sending it, which anybody may do.` }));
        parts.push(h("div", { class: "uv-acts one" }, h("button", { class: "uv-btn yes", type: "button", data: { act: "execute" }, text: "Send it now", onclick: (e) => send(e.currentTarget, "Sending…", "execute", [m.account, Number(m.id)], "Sent. The motion was carried out.") })));
        parts.push(h("p", { class: "uv-fee", text: `Sending is charged to ${m.account}, not to you.` }));
        return parts;
    }
    if (!me) parts.push(h("p", { class: "uv-fee", text: "Sign in as a member to vote." }));
    else if (!mine) parts.push(h("p", { class: "uv-fee", text: `You are not a member of ${m.account}, so you have no vote here.` }));
    else if (voted) parts.push(h("p", { class: "uv-fee", text: `You voted ${voted} with ${count(mine.votes, "vote")}. Nothing more is needed from you.` }));
    else {
        if ((Number(m.yes) + mine.votes) * 2 > Number(m.total)) parts.push(h("p", { class: "uv-note" }, h("b", { text: `Your ${count(mine.votes, "vote")} would pass this motion.` })));
        parts.push(
            h(
                "div",
                { class: "uv-acts" },
                h("button", { class: "uv-btn", type: "button", data: { act: "vote-no" }, text: "Vote no", onclick: (e) => send(e.currentTarget, "Voting…", "vote", [Number(m.id), false], "You voted no.") }),
                h("button", { class: "uv-btn yes", type: "button", data: { act: "vote-yes" }, text: "Vote yes", onclick: (e) => send(e.currentTarget, "Voting…", "vote", [Number(m.id), true], "You voted yes.") }),
            ),
        );
        parts.push(h("p", { class: "uv-fee", text: `Voting uses your own network allowance. Your vote counts for ${count(mine.votes, "vote")} and cannot be changed.` }));
    }
    if (part?.you_moved) parts.push(h("div", { class: "uv-acts one" }, h("button", { class: "uv-btn", type: "button", data: { act: "withdraw" }, text: "Withdraw this motion", onclick: (e) => send(e.currentTarget, "Withdrawing…", "close", [Number(m.id)], "Withdrawn.") })));
    return parts;
};

const motionPage = async (id) => {
    const { motion: m } = await ask(`query { motion(id: "${id}") { ${MOTION} } }`);
    if (!m) return [top(null, me), h("div", { class: "uv-body" }, link("‹ Your unions", "", "uv-back"), h("p", { class: "uv-note bad", text: `There is no motion ${id}. Motions that ended long ago are not kept.` }))];
    shows = [m.account];
    // (What the motion does is asked for first: at the page's own address the supervisor's frame is then there for the
    // client plugin to share. In the dock, where the dock carries, the client plugin is carried by the dock all the same:
    // common-lib client-plugin.ts.)
    const describing = does(m);
    const union = await seen(m.account);
    const everyone = union.members;
    const mine = everyone.find((x) => x.you);
    const [described, seats] = await Promise.all([describing, seatsOf(m, mine)]);
    document.title = `${m.title} · ${m.account}`;
    return [
        top(union, me, mine),
        h(
            "div",
            { class: "uv-body", data: { motion: m.id, state: m.state, passed: String(m.passed) } },
            link(`‹ ${m.account}`, toUnion(m.account), "uv-back"),
            h("div", { class: "uv-kick", text: `Motion ${m.id} · moved by ${m.proposer} · ${when(time(m.opened))}` }),
            h("div", { class: "uv-grid" }, h("h2", { class: "uv-motion", text: m.title }), clock(m)),
            saidLine(),
            h("h2", { class: "uv-h", text: "What happens if it passes" }),
            described,
            h("h2", { class: "uv-h", text: "Tally, by votes held" }),
            tally(m),
            h("h2", { class: "uv-h", text: "Your part" }),
            yourPart(m, mine, partIn(union, m)),
            h("h2", { class: "uv-h", text: "Members" }),
            h("div", { class: "uv-rows" }, everyone.map((x) => memberRow(m, x, seats))),
            details(`motion-${m.id}`, [
                ["Governed with", `Union Vote (auth service ${SERVICE})`],
                ["Rule", `yes votes × 2 > all votes (${m.needed} of ${m.total}), before ${m.closes}`],
                ["State", m.state],
                ...m.actions.map((a, i) => [`Action ${i + 1}`, `${a.sender} → ${a.service}::${a.method} ${a.rawData}`]),
            ]),
        ),
    ];
};

// ------------------------------------------------------------------- a union

const motionItem = (m) => {
    const [word, cls] = standing(m);
    const sub = m.closed ? `${m.yes} of ${m.total} votes yes · ${when(time(m.ended ?? m.closes))}` : `${m.yes} of ${m.total} votes yes, ${m.needed} pass it · ${span(m.secondsLeft)} left`;
    return h("a", { class: "uv-item", href: `/?motion=${m.id}`, data: { motion: m.id, state: m.state } }, h("b", { text: m.title }), h("span", { class: `uv-chip ${cls}`, text: word }), h("small", { text: `Motion ${m.id} · moved by ${m.proposer} · ${sub}` }));
};

const unionPage = async (name) => {
    const [{ union, motionsOf }, { members }] = await Promise.all([ask(`query { union(account: "${name}") { ${UNION} } motionsOf(account: "${name}") { ${MOTION} } }`), seen(name)]);
    if (!union) return [top(null, me), h("div", { class: "uv-body" }, link("‹ Your unions", "", "uv-back"), h("p", { class: "uv-note bad", text: `${name} is not a union here.` }))];
    // (As the record writes the union: it may have been asked for by its name, and an event names it by its number.)
    shows = [union.account];
    const mine = members.find((x) => x.you);
    const open = motionsOf.filter((m) => !m.closed);
    const past = motionsOf.filter((m) => m.closed);
    document.title = `${union.account} · Union Vote`;
    return [
        top(union, me, mine),
        h(
            "div",
            { class: "uv-body", data: { union: union.account, total: union.totalVotes } },
            link("‹ Your unions", "", "uv-back"),
            h("div", { class: "uv-kick", text: `${count(union.members.length, "member")} · ${union.totalVotes} votes · a motion passes at ${union.needed} · voting stays open ${span(union.period)}` }),
            !union.governed && h("p", { class: "uv-note bad", text: `${union.account} has set its members here but does not act by motion yet.` }),
            h("h2", { class: "uv-h", text: "Open motions" }),
            open.length ? h("div", { class: "uv-list" }, open.map(motionItem)) : h("p", { class: "uv-dim", text: "No motion is open." }),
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

/**
 * "OPEN A UNION" is typed into a field that takes an account's name and is NOBODY'S SIGN-IN. What such a field says
 * to a browser and a password manager is the library's (`quietField`): an example for a placeholder, never a
 * description ("account name" is read as a sign-in's first field, and the manager lays its saved accounts over the
 * page), no `name`, and none of a manager's words in its id or in what a screen reader is told.
 */
const FIND_WORDS = { example: "tradeunion", id: "find-union", label: "Which union" };
const FIND = `#${FIND_WORDS.id}`;

const homePage = async () => {
    const find = quietField(h("input", { class: "uv-box", maxlength: "18" }), FIND_WORDS);
    const open = (e) => {
        e.preventDefault();
        const union = find.value.trim().toLowerCase();
        if (!union) return;
        // (The union's page takes this one's place: the field the person was in is left.)
        leaveField();
        location.assign(`/?union=${encodeURIComponent(union)}`);
    };
    const finder = h("form", { class: "uv-find", onsubmit: open }, find, h("button", { class: "uv-btn", type: "submit", text: "Open" }));
    if (!me) return [top(null, me), h("div", { class: "uv-body" }, h("p", { class: "uv-note", text: "Sign in to see the unions you are a member of and what waits for your vote." }), h("h2", { class: "uv-h", text: "Open a union" }), finder)];
    // (The reader's unions are the client plugin's to say, each with the votes the reader holds in it.)
    const [{ awaiting }, unions] = await Promise.all([ask(`query { awaiting(member: "${me}") { ${MOTION} } }`), clientPlugin().call("unions", {})]);
    // (By the text of each union's number: an event names it so.)
    shows = unions.map((u) => u.number);
    return [
        top(null, me),
        h(
            "div",
            { class: "uv-body", data: { waiting: awaiting.length } },
            h("h2", { class: "uv-h", text: "Waiting for your vote" }),
            awaiting.length ? h("div", { class: "uv-list" }, awaiting.map(motionItem)) : h("p", { class: "uv-dim", text: "Nothing waits for you." }),
            h("h2", { class: "uv-h", text: "Your unions" }),
            unions.length
                ? h("div", { class: "uv-list" }, unions.map((u) => h("a", { class: "uv-item", href: `/${toUnion(u.account)}`, data: { union: u.account } }, h("b", { text: u.account }), h("span", { class: "uv-chip", text: count(u.yours, "vote") }), h("small", { text: `${count(u.members.length, "member")} · ${u.total} votes · a motion passes at ${u.needed}` }))))
                : h("p", { class: "uv-dim", text: "You are not a member of a union." }),
            h("h2", { class: "uv-h", text: "Open a union" }),
            finder,
        ),
    ];
};

// --------------------------------------------------------------------- start

/** The unions the page drawn last shows something of (`redrawsOn`). */
let shows = [];
/** What the page drawn last says just happened: a reading again that nobody asked for keeps it on the screen. */
let shown;

async function draw() {
    try {
        const body = here.has("motion") ? await motionPage(here.get("motion").replace(/\D/g, "")) : here.has("union") ? await unionPage(here.get("union").toLowerCase().replace(/[^a-z0-9#-]/g, "")) : await homePage();
        // (What was drawn goes, and a field the person was in with it: the field is left first. The library's `leaveField`.)
        leaveField();
        page.replaceChildren(...body);
    } catch (e) {
        leaveField();
        page.replaceChildren(top(null, me), h("div", { class: "uv-body" }, h("p", { class: "uv-note bad", role: "alert", text: `This page could not be read. ${reasonOf(e)}` }), h("div", { class: "uv-acts one" }, h("button", { class: "uv-btn", type: "button", text: "Try again", onclick: () => void draw() }))));
    }
    shown = said;
    said = undefined;
}

if (!ownsTab()) document.documentElement.dataset.dock = "";
me = (await account.ready) ?? null;
await draw();
// A UNION'S MEMBERS OR VOTES CHANGED, says the app's client plugin (the service's own event, heard; nothing is
// read on a timer): the page reads again if it shows that union, and nothing is pressed. What somebody is typing
// is not taken from them: the start page with a name typed into "Open a union" waits.
// (The event's block is the library's to mind: it has raised this page's read floor before this runs; see `ask`.)
clientPlugin().on("roles_members_changed", (args) => {
    const typing = !!page.querySelector(FIND)?.value;
    if (!redrawsOn(shows, args?.account, typing)) return;
    said = shown;
    void draw();
});
// Read again when the page is shown again (a vote may have been sent from another account's page).
document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && void draw());
