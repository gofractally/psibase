// THE ONE HOOKS MODULE of a shared account's page, REAL: against the service `auth-multi` on this network.
//
// Everything the People and Waiting tabs show and do goes through `hooks` below and through nothing else. The
// names and shapes are the service's contract (and those of the sample module of the account page,
// packages/system/AuthSig/ui/site/hooks.js, whose typedefs this file answers to).
//
//   reads     the service's client plugin (/client/client-plugin.wasm), which asks the query service `auth-multi+1`
//             as whoever is signed in. The page holds no token and opens no connection.
//   watched   what waits in one account (`onWaitingChanged`): a live query of that client plugin, which keeps what
//             waits by the service's events and says each change. Nothing here reads by the clock.
//   commands  the service's plugin (auth-multi:plugin/api): approve, reject, withdraw, propose-set-record,
//             propose-invite-members (somebody added is invited, and is a member once they accept) are the
//             person's own transactions. THE SEND OF AN APPROVED PROPOSAL IS THE ACCOUNT'S OWN, AND THE ACCOUNT
//             PAYS: send-pre-approved, with no key, which the host pushes (supervisor:roles/host
//             push-pre-approved). Only where the account cannot pay, and the person then says so on the page,
//             is it the person's own transaction instead, which the person pays for: pay-and-send. (That
//             transaction is the one action and nothing else: the service takes a member's send only alone.)
//             A COMMAND IS DONE WHEN WHAT WAITS SHOWS WHAT IT DID (`shown`, below): by the same live query, and
//             by no clock.
//
// A page never packs or reads bytes: packed arguments travel as the plugin gave them (hex text from the client
// plugin), and what they say is the plugin's to work out (`describe`).
//
// THIS FILE IS BUILT: an entry of this package's build (vite.config.mts), served as `/hooks.js`, which the account
// page's module imports by that name. It is built because the watched query is PREPARED when a page is built
// (queries/waiting.graphql, pql-prepared.vite.ts). THE LIBRARY STAYS THE NODE'S OWN `/common/common-lib.js`, left
// outside the build: the account page's module takes that one too, and a page has one library.
import { clientPlugin, dock, getSupervisor } from "/common/common-lib.js";

import { watching } from "./live-watch";
import waitingQuery from "./queries/waiting.graphql";

/** False: every answer below is read from this network. */
export const SAMPLE = false;

const SERVICE = "auth-multi";
const reads = clientPlugin();
const read = (method, args = {}) => reads.call(method, args);
const command = (intf, method, params) => getSupervisor().functionCall({ service: SERVICE, plugin: "plugin", intf, method, params });

const time = (t) => (t ? new Date(/[zZ]|[+-]\d\d:?\d\d$/.test(t) ? t : `${t}Z`) : null);
const bytes = (hex) => (hex instanceof Uint8Array ? hex : Array.isArray(hex) ? Uint8Array.from(hex) : Uint8Array.from((String(hex ?? "").match(/../g) ?? []).map((b) => parseInt(b, 16))));
const or = (text) => (text ? text : undefined);

const record = (r) =>
    r && {
        account: r.account,
        status: r.status,
        // A KEY'S CHECKER IS A HASH, NEVER A NAME: the hash of the code that checks the key's signatures, as the record
        // holds it (hex text from the client plugin; empty for an account). The name the plugin answers beside it
        // (`checker_account`: for showing only) is not carried into the page: nothing here shows it, so nothing can
        // hand it back.
        members: r.members.map((m) => ({ account: or(m.account), checker: m.checker ? bytes(m.checker) : undefined, key: m.checker ? bytes(m.key) : undefined, level: m.level, label: m.label })),
        membersHidden: r.members_hidden,
        invited: (r.invited ?? []).map((i) => ({ account: i.account, level: i.level, by: i.by })),
        definedBy: or(r.defined_by),
        approvalsNeeded: Number(r.approvals_needed),
        approvers: Number(r.approvers),
        public: r.public,
        controlNeeded: Number(r.control_needed),
        lifetime: Number(r.lifetime),
        // (The record's first setting is what made the account shared: not a change.)
        changes: Math.max(0, Number(r.changes) - 1),
        changed: time(r.changed),
        yourLevel: r.your_level,
    };

const proposal = (p) =>
    p && {
        id: Number(p.id),
        account: p.account,
        onBehalfOf: p.on_behalf_of,
        pointsAt: Number(p.points_at) || undefined,
        proposer: p.proposer,
        reason: p.reason,
        proposed: time(p.proposed),
        expires: time(p.expires),
        expired: p.expired,
        control: p.control,
        approved: p.approved.map((a) => ({ member: a.member, when: time(a.when) })),
        rejected: p.rejected.map((a) => ({ member: a.member, when: time(a.when), reason: a.reason })),
        canStillApprove: p.can_still_approve,
        approvalsNeeded: Number(p.approvals_needed),
        approvals: Number(p.approvals),
        complete: p.complete,
        steps: p.steps.map((s) => ({ account: s.account, have: Number(s.have), needed: Number(s.needed), proposal: Number(s.proposal) || undefined })),
        sentAs: p.sent_as,
        actions: p.actions.map((a) => ({ sender: a.sender, service: a.service, method: a.method, rawData: bytes(a.data) })),
    };

const closed = (c) => ({
    id: Number(c.id),
    account: c.account,
    outcome: c.outcome,
    by: or(c.by),
    when: time(c.when),
    proposer: c.proposer,
    reason: c.reason,
    closeReason: c.close_reason,
    proposed: time(c.proposed),
    control: c.control,
    approved: c.approved.map((a) => a.member),
    rejected: c.rejected.map((a) => a.member),
    methods: c.methods,
});

// WHAT ACCOUNTS ARE CALLED (long names, gofractally/psibase#2608). An account is a number, and the text of a number
// whose name does not fit it is `#` and 13 characters, which is no name.
//   - WHAT THE READS ABOVE ANSWER SAYS ACCOUNTS BY NAME ALREADY. The host writes every account of a compiled answer
//     by its name before the client plugin has it (packages/user/Supervisor/ui/src/host/pql.ts, `compiled`: the
//     names are asked of Accounts first, and the answer is given after), and the plugin hands the texts on as they
//     are. So what a read answers is held against what the page holds (who is signed in, the account of its
//     address) as it stands, and nothing here names it again.
//   - `describe` works an action's packed arguments out itself (the service's plugin, a component with no call that
//     names an account) and says an account as the text of its number: it is shown with names (`named`), which the
//     client plugin gives (`names`: each account's name; one the host cannot name, as the text of its number).
//     What somebody wrote is left as they wrote it.
// (One-shot, as every read of this file is: it goes with them when this page reads live, #2712.)
const NUMBERED = /#[a-z2-7]{13}(?![a-z0-9])/g;
/** The names the page was given so far, by the text of the account's number: what `nameOf` answers from. */
const known = new Map();
/** What each of `texts` is called, in ONE asking; the texts as they came where the plugin gives no such answer. */
const names = async (texts) => {
    let said;
    try {
        said = await read("names", { accounts: texts });
    } catch {
        return texts;
    }
    if (!Array.isArray(said) || said.length !== texts.length || said.some((name) => typeof name !== "string")) return texts;
    said.forEach((name, i) => name !== texts[i] && !name.startsWith("#") && known.set(texts[i], name));
    return said;
};
/**
 * What the plugin said an action would do (`told`), with every account it says by a number said by its name: in
 * the title, the lines and the cautions, in one asking for all. A label and a reason are their writer's words:
 * not touched.
 */
const named = async (told) => {
    const said = [told.title, ...told.cautions, ...told.sections.flatMap((s) => s.lines.flatMap((l) => [l.name, l.value, l.now]))];
    const numbered = [...new Set(said.flatMap((text) => String(text ?? "").match(NUMBERED) ?? []))];
    if (!numbered.length) return told;
    const answers = await names(numbered);
    const name = new Map(numbered.map((text, i) => [text, answers[i]]));
    const say = (text) => text?.replace(NUMBERED, (account) => name.get(account) ?? account);
    return { ...told, title: say(told.title), cautions: told.cautions.map(say), sections: told.sections.map((s) => ({ ...s, lines: s.lines.map((l) => ({ ...l, name: say(l.name), value: say(l.value), now: say(l.now) })) })) };
};

let person = null; // who the page last asked about: the person signed in
/**
 * THE MARK OF "THE ACCOUNT CANNOT PAY FOR ITS SEND": an error of this service's own plugin of the kind `out-of-fuel`
 * (packages/system/MultiAuth/plugin/src/errors.rs, `OutOfFuel`). The plugin alone decides what is one (logic.rs,
 * `refused_for_fuel`: its one function for it); this goes by the plugin's mark and reads nothing of what the
 * network said. An error of the same words from anybody else is not it.
 */
const OUT_OF_FUEL = "out-of-fuel: ";
const outOfFuel = (e) => Boolean(e && typeof e === "object" && e.pluginId?.service === SERVICE && e.pluginId?.plugin === "plugin" && typeof e.message === "string" && e.message.startsWith(OUT_OF_FUEL));

// WHAT WAITS, WATCHED. The client plugin's live query (live-watch.ts; the query is queries/waiting.graphql): the
// open proposals of every shared account of the signed-in person, each with who approved and who rejected it. The
// plugin keeps them by the service's events (a proposal made, approved, rejected, sent, withdrawn, expired; a
// record changed) and answers again whenever what this query selects changed. Nothing is read as time passes.
const watchWaiting = watching(reads, waitingQuery);
/**
 * What an answer holds of what waits in `account`, as ONE TEXT to hold the next answer against. null: the answer has
 * no such account (it is not one of the person's own). undefined: the answer does not say the person's accounts.
 */
const waitingIn = (account) => (data) => {
    if (!data.shared) return undefined;
    const group = data.shared.find((one) => one.account === account);
    // (A proposal's number is 64 bits: the reader may hand it over as a BigInt, which has no JSON of its own.)
    return group ? JSON.stringify(group.waiting, (_name, value) => (typeof value === "bigint" ? String(value) : value)) : null;
};

// A COMMAND IS DONE WHEN WHAT WAITS SHOWS WHAT IT DID, AND BY NO CLOCK. A command's send answers when its
// transaction is in a published block (the service's plugin and the host push with `wait_for=block`), or with why it
// is not: a failure is the command's failure, at once, and nothing is watched. Sent, the command opens a live query
// OF ITS OWN (the same query) and is done at the first answer in which it finds what it did: the proposal's row
// with the person's approval or rejection, the row gone, a new row of the person's. An answer without it (the list
// as it was, somebody else's change) leaves it waiting, and nothing is read or counted meanwhile: the page shows the
// press as in progress until then. Done, the query is ended.
//
// WHERE THE PLUGIN FOLLOWS THE NODE'S EVENTS its picture may be one event behind the send when the query is opened:
// the event then comes, and the query is answered again. WHERE IT DOES NOT, opening the query makes the plugin read,
// after the block was published: that first answer has the change.
//
// THE ONE CASE THIS DOES NOT CLOSE: not followed, and that read answered by ANOTHER node behind the same address
// that is a block behind. Nothing holds the read to the transaction's block: the host's floor takes the block of a
// transaction it submitted for a client plugin, and these commands are sent by the service's older plugin, whose
// block the host is not told. Then nothing more comes by itself, and no clock asks: the command asks anew when the
// person comes back to the page (it is shown again, its window is focused, it is shown from the browser's cache),
// and its press shows as in progress until then. What would close it: these commands sent by the host's own submit.

/** Every open proposal of an answer, each with its account: of every shared account of the person's. */
const rowsOf = (data) => data.shared?.flatMap((group) => group.waiting.map((row) => ({ ...row, account: group.account })));
/** The row of proposal `id`, if it is open. (A proposal's number is 64 bits: the reader may hand it over as a BigInt.) */
const rowOf = (rows, id) => rows.find((row) => Number(row.id) === Number(id));
/** The person comes back to the page: `fn` is told, until the function this returns is called. */
const onBack = (fn) => {
    const off = dock.onVisibility((now) => now && fn());
    window.addEventListener("focus", fn);
    window.addEventListener("pageshow", fn);
    return () => {
        off();
        window.removeEventListener("focus", fn);
        window.removeEventListener("pageshow", fn);
    };
};
/**
 * What `seen` makes of the first answer in which it finds what a command did (anything but undefined): of a live
 * query opened now, and ended then.
 */
const shown = (seen) =>
    new Promise((done) => {
        let close; // ends the live query that is open
        let followed = true; // that query's last word: do changes arrive by themselves?
        let over = false;
        const ask = () => {
            close?.();
            close = undefined;
            followed = true;
            const stop = watchWaiting(rowsOf, (item) => {
                if (over) return;
                const found = item.data && seen(item.data);
                // (An answer that cannot be read shows nothing, and is no word that more will come.)
                if (found === undefined) return void (followed = item.followed && item.data !== undefined);
                over = true;
                close?.();
                heard();
                done(found);
            });
            // (An answer given while the query was being opened ended it already.)
            if (over) stop();
            else close = stop;
        };
        const heard = onBack(() => !followed && document.visibilityState === "visible" && ask());
        ask();
    });
/**
 * Proposal `id` is open no more: it is not among what waits for the person. (Also where their answer no longer holds
 * its account at all, as after a send that took the person out of it. An account the answer never held cannot be told
 * apart from that; the service takes none of these commands from anybody but the account's people.)
 */
const gone = (id) => (rows) => (rowOf(rows, id) ? undefined : true);
/**
 * The proposal the person just made in `account`: the one of theirs there with the highest number that is not among
 * `before`. Its number, and whether the person's own send is all it still takes (`sendable`: it has the approvals
 * it takes, and they may send): the word of this same answer about this same row. Nothing is read for it.
 */
const proposedIn = (account, before) => (rows) => {
    const made = rows.filter((row) => row.account === account && row.proposer === person && !before.has(Number(row.id)));
    if (!made.length) return undefined;
    const row = made.reduce((last, one) => (Number(one.id) > Number(last.id) ? one : last));
    return { id: Number(row.id), sendable: Boolean(row.sendable) };
};

/** @type {import("/hooks.js").Hooks} */
export const hooks = {
    mayAct: (role, who) => read("may_act", { role, person: who }),
    record: async (account) => record(await read("record", { account })),
    awaiting: async (who) => ((person = who), (await read("awaiting", { person: who })).map(proposal)),
    proposalsOf: async (account) => (await read("proposals_of", { account })).map(proposal),
    proposedBy: async (who) => ((person = who), (await read("proposed_by", { person: who })).map(proposal)),
    proposal: async (id) => proposal(await read("proposal", { id })),
    history: async (account) => (await read("history", { account })).map(closed),
    /**
     * The person the service answers on the page of `account`: the service answers "how many wait for <person>" only
     * to that person, so the member it answers about is who is asking. (`told`, the name the page was given, is
     * tried first; where nobody fits, it stands.)
     */
    answeredAs: async (account, told) => {
        const members = ((await read("record", { account }))?.members ?? []).map((m) => m.account).filter(Boolean);
        for (const person of [told, ...members.filter((m) => m !== told)]) if (await read("waiting_count", { person, role: account }).then(() => true, () => false)) return person;
        return told;
    },
    /** The account's proposals that have the approvals they need and only wait to be sent. */
    readyOf: async (account) => (await read("ready_of", { account })).map(proposal),
    waitingCount: async (who, role) => Number(await read("waiting_count", { person: who, role })),
    sendOutcome: async (account, who) => {
        const o = await read("send_outcome", { account, person: who });
        return { outcome: o.outcome, approvalsNeededAfter: Number(o.approvals_needed_after), canApprove: o.can_approve };
    },
    proposeSetRecord: async (account, next, reason) => {
        const before = new Set((await hooks.proposedBy(person)).map((p) => p.id));
        // (A key that stays goes back with the checker it was read with: auth-multi:plugin/api `member`. A NEW key
        // goes in with none: the plugin takes a key with no checker for a new one and gives it the hash of the code
        // the chain holds now. No hash is worked out or put in its place here.)
        const members = next.members.map((m) => ({ account: m.account, checker: m.key?.checker, key: m.key?.rawData, level: m.level, label: m.label }));
        await command("api", "proposeSetRecord", [account, members, next.needed, next.control, next.public, next.lifetime, reason]);
        return shown(proposedIn(account, before));
    },
    // (For both proposals: what the person had open BEFORE is read before the send. The proposal made is the one of
    // theirs in the account that was not there.)
    proposeInviteMembers: async (account, invites, reason) => {
        const before = new Set((await hooks.proposedBy(person)).map((p) => p.id));
        await command("api", "proposeInviteMembers", [account, invites.map((i) => ({ account: i.account, level: i.level })), reason]);
        return shown(proposedIn(account, before));
    },
    // DONE when the proposal has the person's approval (the service takes one of each seat, so it is this one): it
    // answers whether the proposal has its approvals with it. Closed meanwhile: no.
    approve: async (id) => {
        await command("api", "approve", [BigInt(id)]);
        return shown((rows) => {
            const row = rowOf(rows, id);
            return !row ? false : row.approved.includes(person) ? Boolean(row.ready) : undefined;
        });
    },
    // THE SEND OF A PROPOSAL THAT HAS ITS APPROVALS: THE ACCOUNT'S OWN, WHICH THE ACCOUNT PAYS FOR. It carries no
    // key and nothing of the person's: the host pushes it (the plugin's send-pre-approved). The account is the
    // proposal's own, as the service says it.
    //
    // WHERE THE ACCOUNT CANNOT PAY (the plugin's mark, `outOfFuel`) nothing was sent and nothing failed that the
    // person can mend here: it is ANSWERED, with the account that is out of fuel, and the page offers that the
    // person pays. Every other refusal is thrown as it came.
    sendPreApproved: async (id) => {
        const p = await hooks.proposal(id);
        if (!p) throw new Error("That proposal is not open any more.");
        try {
            await command("api", "sendPreApproved", [p.account, BigInt(id)]);
        } catch (e) {
            if (!outOfFuel(e)) throw e;
            return { sent: false, outOfFuel: p.account };
        }
        // (Sent: it is open no more.)
        await shown(gone(id));
        return { sent: true };
    },
    // THE SAME SEND AS THE PERSON'S OWN TRANSACTION, WHICH THE PERSON PAYS FOR: asked for only after the person
    // pressed the page's offer for an account that is out of fuel. The service takes it from a member who may
    // propose or approve, and from nobody else. (The person pays for the space the send uses too: whoever pays
    // for a transaction pays for what its actions store. The page's offer says so.)
    payAndSend: async (id) => {
        await command("api", "payAndSend", [BigInt(id)]);
        await shown(gone(id));
    },
    reject: async (id, reason) => {
        await command("api", "reject", [BigInt(id), reason]);
        // (Rejected: this person stands among those who rejected it, or the rejection closed it.)
        await shown((rows) => {
            const row = rowOf(rows, id);
            return !row || row.rejected.includes(person) ? true : undefined;
        });
    },
    withdraw: async (id) => {
        await command("api", "withdraw", [BigInt(id)]);
        await shown(gone(id));
    },
    onEvent: () => () => {},
    // The client plugin says `roles_members_changed` {account} for every change of an account's people that this
    // person is sent (the service's event 6). Returns the function that stops it.
    onMembersChanged: (fn) => reads.on("roles_members_changed", (args) => fn(args?.account)),
    // WHAT WAITS IN `account` CHANGED, whoever changed it: `fn` is told at the first answer of the plugin's live
    // query (each time the plugin is asked anew: what was told before is void then) and at every later answer in
    // which what waits in that account differs from what was told last. A change in another account of the
    // person's is not told. `followed`: changes arrive by themselves, which takes both that the plugin follows the
    // service's events (its own word, on every answer) and that the account is among what it holds for the person;
    // an account that is not, and an answer that could not be read, are told as not followed. Returns the function
    // that closes the watch: the plugin's live query is ended with it.
    onWaitingChanged: (account, fn) => {
        let told; // what was told last of the query that is open: { part, followed }
        return watchWaiting(
            waitingIn(account),
            (item) => {
                const part = item.data ?? null;
                const followed = item.followed && part !== null;
                if (told && told.part === part && told.followed === followed) return;
                told = { part, followed };
                fn({ followed });
            },
            () => (told = undefined),
        );
    },
    // WHAT ONE ACTION WOULD DO, in full (`Told`): worked out by this service's plugin (`describe`: the one decoder,
    // packages/system/MultiAuth/plugin/src/logic.rs) from the action's own data and the account's record as it is
    // now. This file only carries its answer to the page; nothing is decoded here. Of another service's action
    // the plugin says the service and the method and nothing else, and passes that service's own line of it on as
    // that service's (the host asks its plugin, `render` of the roles contract). No answer at all is "cannot say".
    describe: async (action) => {
        try {
            // (The host asks only a plugin that is loaded: it loads nothing in the middle of a call.)
            await getSupervisor().preLoadPlugins([{ service: action.service, plugin: "plugin" }]);
            const d = await command("api", "describe", [{ sender: action.sender, service: action.service, method: action.method, rawData: action.rawData }]);
            const told = {
                title: d.title,
                unknown: !d.known,
                says: or(d.says),
                quoted: or(d.quoted),
                sections: d.sections.map((s) => ({ title: s.title, lines: s.lines.map((l) => ({ name: l.name, value: l.value, now: l.now ?? undefined, change: l.change, label: l.label, labelNow: l.labelNow ?? undefined })) })),
                cautions: [...d.cautions],
                compared: d.compared,
            };
            // (The plugin says an account as the text of its number: the page shows its name.)
            return await named(told);
        } catch {
            // (A method is a number, and the text of one whose name does not fit the number is `#` and the digits
            // of a hash: no name. The plain line then says the service alone, as the plugin's own does.)
            return { title: String(action.method).startsWith("#") ? action.service : `${action.service}: ${action.method}`, unknown: true, sections: [], cautions: [], compared: true };
        }
    },
    // An account's name where a description learned it (`named`); else the text the page has of it.
    nameOf: (account) => known.get(account) ?? account,
};
