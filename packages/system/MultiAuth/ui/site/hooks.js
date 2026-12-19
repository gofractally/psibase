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

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
/** Reads until `seen` says the chain has what was just sent (a command resolves when it was pushed), at most ~12 s. */
const until = async (get, seen) => {
    let last;
    for (let i = 0; i < 24; i++) {
        last = await get();
        if (seen(last)) return last;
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
    /** The account's proposals that have the approvals they need and only wait to be sent (a member who may propose or approve sends one, as themselves, and pays). */
    readyOf: async (account) => (await read("ready_of", { account })).map(proposal),
    waitingCount: async (who, role) => Number(await read("waiting_count", { person: who, role })),
    sendOutcome: async (account, who) => {
        const o = await read("send_outcome", { account, person: who });
        return { outcome: o.outcome, approvalsNeededAfter: Number(o.approvals_needed_after), canApprove: o.can_approve };
    },
    proposeSetRecord: async (account, next, reason) => {
        const before = new Set((await hooks.proposedBy(person)).map((p) => p.id));
        const members = next.members.map((m) => ({ account: m.account, keyService: m.key?.service, "key-service": m.key?.service, key: m.key?.rawData, level: m.level, label: m.label }));
        await command("api", "proposeSetRecord", [account, members, next.needed, next.control, next.public, next.lifetime, reason]);
        const mine = await until(() => hooks.proposedBy(person), (list) => list.some((p) => !before.has(p.id) && p.account === account));
        const made = mine.filter((p) => !before.has(p.id) && p.account === account).map((p) => p.id);
        if (!made.length) throw new Error("The change was sent, but its proposal is not listed yet.");
        return Math.max(...made);
    },
    proposeInviteMembers: async (account, invites, reason) => {
        const before = new Set((await hooks.proposedBy(person)).map((p) => p.id));
        await command("api", "proposeInviteMembers", [account, invites.map((i) => ({ account: i.account, level: i.level })), reason]);
        const mine = await until(() => hooks.proposedBy(person), (list) => list.some((p) => !before.has(p.id) && p.account === account));
        const made = mine.filter((p) => !before.has(p.id) && p.account === account).map((p) => p.id);
        if (!made.length) throw new Error("The change was sent, but its proposal is not listed yet.");
        return Math.max(...made);
    },
    approve: async (id) => {
        await command("api", "approve", [BigInt(id)]);
        const p = await until(() => hooks.proposal(id), (p) => !p || p.approved.some((a) => a.member === person));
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
        await until(() => hooks.proposal(id), (p) => !p || p.rejected.some((a) => a.member === person));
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
            return {
                title: d.title,
                unknown: !d.known,
                says: or(d.says),
                quoted: or(d.quoted),
                sections: d.sections.map((s) => ({ title: s.title, lines: s.lines.map((l) => ({ name: l.name, value: l.value, now: l.now ?? undefined, change: l.change, label: l.label, labelNow: l.labelNow ?? undefined })) })),
                cautions: [...d.cautions],
                compared: d.compared,
            };
        } catch {
            // (A method is a number, and the text of one whose name does not fit the number is `#` and the digits
            // of a hash: no name. The plain line then says the service alone, as the plugin's own does.)
            return { title: String(action.method).startsWith("#") ? action.service : `${action.service}: ${action.method}`, unknown: true, sections: [], cautions: [], compared: true };
        }
    },
    nameOf: (account) => account,
};
