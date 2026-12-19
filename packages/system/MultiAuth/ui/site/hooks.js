// THE ONE HOOKS MODULE of a shared account's page, REAL: against the service `auth-multi` on this network.
//
// Everything the People and Waiting tabs show and do goes through `hooks` below and through nothing else. The
// names and shapes are the service's contract (and those of the sample module of the account page,
// packages/system/AuthSig/ui/site/hooks.js, whose typedefs this file answers to).
//
//   reads     the service's client plugin (/client/client-plugin.wasm), which asks the query service `auth-multi+1`
//             as whoever is signed in. The page holds no token and opens no connection.
//   commands  the service's plugin (auth-multi:plugin/api): approve, reject, withdraw, propose-set-record,
//             propose-invite-members (somebody added is invited, and is a member once they accept),
//             send-pre-approved and approve-and-send. EVERY ONE IS THE PERSON'S OWN TRANSACTION, which they pay
//             for: the send of an approved proposal too. Nothing is sent as the account and nothing without the
//             person's key; one call of the plugin is one transaction.
//
// A page never packs or reads bytes: packed arguments travel as the plugin gave them (hex text from the client
// plugin), and what they say is the plugin's to work out (`describe`).
import { clientPlugin, getSupervisor } from "/common/common-lib.js";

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
        members: r.members.map((m) => ({ account: or(m.account), keyService: or(m.key_service), key: m.key_service ? bytes(m.key) : undefined, level: m.level, label: m.label })),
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

// WHAT ACCOUNTS ARE CALLED (long names, gofractally/psibase#2608). An account is a number. The service, the reads
// above and `describe` say one as the text of its number: its name where the name fits the number, and `#` and 13
// characters where it does not, which is no name. The client plugin gives the NAMES (`names`: each account's name,
// the same whichever of its texts it came as; an account the host cannot name, as the text of its number). THE PAGE
// HOLDS NAMES (who is signed in, as the host names them; the account of its address) and tells whose a thing is by
// holding the two against one another. So here:
//   - every account of what a read answers reaches the page by its name (`byName`);
//   - what an action would do is shown with names (`named`); what somebody wrote is left as they wrote it;
//   - whether two texts are one account is decided by their answers (`which`), never by their letters.
// (One-shot, as every read of this file is: it goes with them when this page reads live, #2712.)
const NUMBERED = /#[a-z2-7]{13}(?![a-z0-9])/g;
const NUMBER = /^#[a-z2-7]{13}$/;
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
 * THE ACCOUNTS of what the reads answer, by the shape of the answer: `say` is given each account's text, and what it
 * answers takes the text's place. (A label, a reason and a method are not accounts.)
 */
const ACCOUNTS = {
    record: (r, say) => ({ ...r, account: say(r.account), members: r.members.map((m) => ({ ...m, account: m.account && say(m.account) })), invited: r.invited.map((i) => ({ ...i, account: say(i.account), by: say(i.by) })), definedBy: r.definedBy && say(r.definedBy) }),
    proposal: (p, say) => ({ ...p, account: say(p.account), onBehalfOf: p.onBehalfOf.map(say), proposer: say(p.proposer), approved: p.approved.map((a) => ({ ...a, member: say(a.member) })), rejected: p.rejected.map((a) => ({ ...a, member: say(a.member) })), canStillApprove: p.canStillApprove.map(say), steps: p.steps.map((st) => ({ ...st, account: say(st.account) })), sentAs: say(p.sentAs), actions: p.actions.map((a) => ({ ...a, sender: say(a.sender), service: say(a.service) })) }),
    closed: (c, say) => ({ ...c, account: say(c.account), by: c.by && say(c.by), proposer: say(c.proposer), approved: c.approved.map(say), rejected: c.rejected.map(say), methods: c.methods.map((m) => ({ ...m, service: say(m.service) })) }),
};
/** `answers` (each of the shape `accounts`) with every account said by its NAME: one asking for all of them, none where no account is said by a number. */
const byName = async (accounts, answers) => {
    const said = new Set();
    answers.forEach((answer) => accounts(answer, (text) => (said.add(text), text)));
    const numbered = [...said].filter((text) => NUMBER.test(text));
    if (!numbered.length) return answers;
    const called = await names(numbered);
    const name = new Map(numbered.map((text, i) => [text, called[i]]));
    return answers.map((answer) => accounts(answer, (text) => name.get(text) ?? text));
};
/** One answer, or none, the same way. */
const oneByName = async (accounts, answer) => (answer ? (await byName(accounts, [answer]))[0] : answer);
/** Which of `texts` are the account `account`: one asking, and nothing asked where there is nothing to tell apart. */
const which = async (account, texts) => {
    if (!texts.length) return [];
    const [one, ...others] = await names([account, ...texts]);
    return others.map((other) => other === one);
};
/**
 * What the plugin said an action would do (`told`), with every account it says by a number said by its name: in
 * the title, the lines and the cautions, and `sender` (the account the action is of) learned with them, in one
 * asking for all. A label and a reason are their writer's words: not touched.
 */
const named = async (told, sender) => {
    const said = [told.title, ...told.cautions, ...told.sections.flatMap((s) => s.lines.flatMap((l) => [l.name, l.value, l.now]))];
    const numbered = [...new Set([sender, ...said].flatMap((text) => String(text ?? "").match(NUMBERED) ?? []))];
    if (!numbered.length) return told;
    const answers = await names(numbered);
    const name = new Map(numbered.map((text, i) => [text, answers[i]]));
    const say = (text) => text?.replace(NUMBERED, (account) => name.get(account) ?? account);
    return { ...told, title: say(told.title), cautions: told.cautions.map(say), sections: told.sections.map((s) => ({ ...s, lines: s.lines.map((l) => ({ ...l, name: say(l.name), value: say(l.value), now: say(l.now) })) })) };
};

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
/** Reads until `seen` says the chain has what was just sent (a command resolves when it was pushed), at most ~12 s. */
const until = async (get, seen) => {
    let last;
    for (let i = 0; i < 24; i++) {
        last = await get();
        if (await seen(last)) return last;
        await pause(500);
    }
    return last;
};
let person = null; // who the page last asked about: the person signed in
/**
 * Whether a failed `approveAndSend` was THE NETWORK'S REFUSAL OF THE TRANSACTION, AND NOT OF ITS APPROVAL: the error
 * carries the node's refusal (common-lib refusal.ts: nothing of a refused transaction is applied), and the action it
 * names is not the first (the approval). A refusal that names no action (the transaction was refused before any of
 * its actions ran: its cost, its time) counts: the approval alone is another, smaller transaction.
 */
const refusedAtTheSend = (e) => Boolean(e && typeof e === "object" && e.refusal && e.refusal.actionIndex !== 0);
/** Whether one of `answers` (approvals, rejections) is the person's own. */
const own = async (answers) => (await which(person, answers.map((a) => a.member))).some(Boolean);
/** The proposals of `list` that were not there `before` and are of the account `account`: their ids. */
const newOf = async (list, before, account) => {
    const fresh = list.filter((p) => !before.has(p.id));
    const same = await which(account, fresh.map((p) => p.account));
    return fresh.filter((_, i) => same[i]).map((p) => p.id);
};

/** @type {import("/hooks.js").Hooks} */
export const hooks = {
    mayAct: (role, who) => read("may_act", { role, person: who }),
    record: async (account) => oneByName(ACCOUNTS.record, record(await read("record", { account }))),
    awaiting: async (who) => ((person = who), byName(ACCOUNTS.proposal, (await read("awaiting", { person: who })).map(proposal))),
    proposalsOf: async (account) => byName(ACCOUNTS.proposal, (await read("proposals_of", { account })).map(proposal)),
    proposedBy: async (who) => ((person = who), byName(ACCOUNTS.proposal, (await read("proposed_by", { person: who })).map(proposal))),
    proposal: async (id) => oneByName(ACCOUNTS.proposal, proposal(await read("proposal", { id }))),
    history: async (account) => byName(ACCOUNTS.closed, (await read("history", { account })).map(closed)),
    /**
     * The person the service answers on the page of `account`: the service answers "how many wait for <person>" only
     * to that person, so the member it answers about is who is asking. (`told`, the name the page was given, is
     * tried first; where nobody fits, it stands. A member is said by name, as everywhere on the page.)
     */
    answeredAs: async (account, told) => {
        const members = ((await hooks.record(account))?.members ?? []).map((m) => m.account).filter(Boolean);
        for (const person of [told, ...members.filter((m) => m !== told)]) if (await read("waiting_count", { person, role: account }).then(() => true, () => false)) return person;
        return told;
    },
    /** The account's proposals that have the approvals they need and only wait to be sent (a member who may propose or approve sends one, as themselves, and pays). */
    readyOf: async (account) => byName(ACCOUNTS.proposal, (await read("ready_of", { account })).map(proposal)),
    waitingCount: async (who, role) => Number(await read("waiting_count", { person: who, role })),
    sendOutcome: async (account, who) => {
        const o = await read("send_outcome", { account, person: who });
        return { outcome: o.outcome, approvalsNeededAfter: Number(o.approvals_needed_after), canApprove: o.can_approve };
    },
    proposeSetRecord: async (account, next, reason) => {
        const before = new Set((await hooks.proposedBy(person)).map((p) => p.id));
        const members = next.members.map((m) => ({ account: m.account, keyService: m.key?.service, "key-service": m.key?.service, key: m.key?.rawData, level: m.level, label: m.label }));
        await command("api", "proposeSetRecord", [account, members, next.needed, next.control, next.public, next.lifetime, reason]);
        let made = [];
        await until(() => hooks.proposedBy(person), async (list) => (made = await newOf(list, before, account)).length > 0);
        if (!made.length) throw new Error("The change was sent, but its proposal is not listed yet.");
        return Math.max(...made);
    },
    proposeInviteMembers: async (account, invites, reason) => {
        const before = new Set((await hooks.proposedBy(person)).map((p) => p.id));
        await command("api", "proposeInviteMembers", [account, invites.map((i) => ({ account: i.account, level: i.level })), reason]);
        let made = [];
        await until(() => hooks.proposedBy(person), async (list) => (made = await newOf(list, before, account)).length > 0);
        if (!made.length) throw new Error("The change was sent, but its proposal is not listed yet.");
        return Math.max(...made);
    },
    approve: async (id) => {
        await command("api", "approve", [BigInt(id)]);
        const p = await until(() => hooks.proposal(id), async (p) => !p || (await own(p.approved)));
        return Boolean(p?.complete);
    },
    // THE APPROVAL THAT COMPLETES A PROPOSAL, WITH ITS SEND: one call of the plugin, so ONE transaction of the
    // person's (approve, then sendPreApproved), applied whole or not at all.
    //
    // WHERE THE NETWORK REFUSES IT AT THE SEND (`refusal`: the node's own statement of which action failed), nothing
    // of it was applied, the approval neither: THE APPROVAL IS THEN SENT ALONE, so that a send that fails never costs
    // the approval. What the service says of the proposal after that decides what the page is told: `complete`, and
    // the send was refused for a reason of its own (`why`, as it came); not complete, and it simply needs others
    // still (what the page showed was behind), which is no failure of anything.
    //
    // NOTHING MORE IS SENT after anything else: the person said no, no answer came (it may have been applied), the
    // approval itself was what the network refused (it would be refused alone as well). That is thrown as it came.
    approveAndSend: async (id) => {
        let refused;
        try {
            await command("api", "approveAndSend", [BigInt(id)]);
        } catch (e) {
            if (!refusedAtTheSend(e)) throw e;
            refused = e;
        }
        if (!refused) {
            await until(() => hooks.proposal(id), (p) => !p);
            return { sent: true, complete: true };
        }
        const complete = await hooks.approve(id);
        return complete ? { sent: false, complete, why: refused } : { sent: false, complete };
    },
    // "Send now": the person's own transaction, the send alone (their approval, if they gave one, is there already).
    // The service takes it from a member who may propose or approve (`mayAct`), and from nobody else.
    sendPreApproved: async (id) => {
        await command("api", "sendPreApproved", [BigInt(id)]);
        await until(() => hooks.proposal(id), (p) => !p);
    },
    reject: async (id, reason) => {
        await command("api", "reject", [BigInt(id), reason]);
        await until(() => hooks.proposal(id), async (p) => !p || (await own(p.rejected)));
    },
    withdraw: async (id) => {
        await command("api", "withdraw", [BigInt(id)]);
        await until(() => hooks.proposal(id), (p) => !p);
    },
    onEvent: () => () => {},
    // The client plugin says `roles_members_changed` {account} for every change of an account's people that this
    // person is sent (the service's event 6). Returns the function that stops it.
    onMembersChanged: (fn) => reads.on("roles_members_changed", (args) => fn(args?.account)),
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
            return await named(told, action.sender);
        } catch {
            // (A method is a number, and the text of one whose name does not fit the number is `#` and the digits
            // of a hash: no name. The plain line then says the service alone, as the plugin's own does.)
            return { title: String(action.method).startsWith("#") ? action.service : `${action.service}: ${action.method}`, unknown: true, sections: [], cautions: [], compared: true };
        }
    },
    // An account's name where the plugin gave one for the text the page has of it; else that text.
    nameOf: (account) => known.get(account) ?? account,
};
