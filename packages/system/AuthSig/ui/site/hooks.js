// THE ONE HOOKS MODULE of the account page's People and Waiting tabs.
//
// Everything those two tabs show and do goes through `hooks` below and through nothing else. The names and the
// shapes are those of the shared-account service's contract (service `auth-multi`, its query service
// `auth-multi+1`; registry `roles`): the same words for the queries, the actions and the events, so that making a
// hook real is replacing its body here and nothing on the page.
//
// TODAY EVERY ANSWER HERE IS SAMPLE DATA, and `SAMPLE` says so: the page prints "Sample data" under a tab while it
// is true. A hook goes real only when the service's builders name a commit that makes it real. Then, in this file:
//   reads     ask `auth-multi+1` in pql (POST /pql; never the text query: packed bytes stay packed);
//   actions   are pushed through the person's plugin path; `sendPreApproved` as an UNSIGNED transaction whose only
//             action's sender is the account, which pays for it (`payAndSend`: the same send as the person's own
//             transaction, for an account that cannot pay);
//   SAMPLE    becomes false (or false per hook: `SAMPLE_HOOKS`).
//
// (Sign-in & security is not here. It is real today, against auth-sig: see security-data.js.)
//
// THE SHAPES. Schema types only: account names, words, counts, times, packed bytes. No JSON text and no hex.

/** @typedef {string} Account  An account name. */
/** @typedef {"none" | "view" | "propose" | "approve"} Level  A word, as the service says it. */
/** @typedef {Date} Time  A TimePointSec of the chain. */
/**
 * @typedef {object} MemberView  A key (it cannot browse: always "approve") or an account.
 * @property {Account} [account]
 * @property {Uint8Array} [checker]  A key's checker: the hash of the code that checks the key's signatures, 32
 *                                   bytes, as the record holds it. Bytes, never an account's name.
 * @property {Uint8Array} [key]      Packed, as the chain keeps it.
 * @property {Level} level
 * @property {string} label          Public.
 */
/**
 * @typedef {object} RecordView  `record(account)`.
 * @property {Account} account
 * @property {"ok"} status           (Paused and frozen are auth-sig's.)
 * @property {MemberView[]} members
 * @property {boolean} membersHidden  The asker may not see the list (a public record, seen by the public).
 * @property {{ account: Account, level: Level, by: Account }[]} [invited]  Who is invited and has not accepted: no members.
 * @property {Account} [definedBy]   A service that defines the members: then they are not editable here.
 * @property {number} approvalsNeeded
 * @property {number} approvers
 * @property {boolean} public
 * @property {number} controlNeeded  Approvals a change to the record needs; "all approvers" is `=== approvers`.
 * @property {number} lifetime       Seconds a proposal stays open.
 * @property {number} changes        How often the record was changed.
 * @property {Time | null} changed   When it last was.
 * @property {Level} yourLevel
 */
/**
 * @typedef {object} StepView  One per N-of-M account on the way to the send.
 * @property {Account} account
 * @property {number} have
 * @property {number} needed
 * @property {number} [proposal]
 */
/**
 * @typedef {object} ActionView
 * @property {Account} sender
 * @property {Account} service
 * @property {string} method
 * @property {Uint8Array} rawData  Packed arguments. What they say in words is the owning service's to tell (`describe`).
 */
/**
 * @typedef {object} ProposalView  `proposal(id)`, and each of `awaiting`, `proposalsOf`, `proposedBy`.
 * @property {number} id
 * @property {Account} account
 * @property {Account[]} onBehalfOf  The roles below it ("Acme Treasury, for Payroll").
 * @property {number} [pointsAt]     The proposal it approves, when it is a step of another.
 * @property {Account} proposer
 * @property {string} reason
 * @property {Time} proposed
 * @property {Time} expires
 * @property {boolean} expired
 * @property {boolean} control       It changes who controls the account.
 * @property {{ member: Account, when: Time }[]} approved
 * @property {{ member: Account, when: Time, reason: string }[]} rejected
 * @property {Account[]} canStillApprove
 * @property {number} approvalsNeeded
 * @property {number} approvals
 * @property {boolean} complete      The needed approvals are there: it can be sent.
 * @property {StepView[]} steps      Drives the ladder.
 * @property {Account} sentAs        The account its actions are sent as.
 * @property {ActionView[]} actions
 */
/**
 * @typedef {object} ClosedView  `history(account)`.
 * @property {number} id
 * @property {Account} account
 * @property {"executed" | "rejected" | "expired" | "withdrawn"} outcome
 * @property {Account} [by]
 * @property {Time} when
 * @property {Account} proposer
 * @property {string} reason
 * @property {string} closeReason
 * @property {Time} proposed
 * @property {boolean} control
 * @property {Account[]} approved
 * @property {Account[]} rejected
 * @property {{ service: Account, method: string }[]} methods
 */
/**
 * @typedef {object} NewRecord  The arguments of the action `setRecord` after the account. A key that stays goes back
 *   with the bytes of `checker` it was read with (`MemberView`). A NEW key goes in with no `checker`: the service's
 *   plugin gives it the hash of the code the chain holds now. A page works no hash out.
 * @property {{ account?: Account, key?: { checker?: Uint8Array, rawData: Uint8Array }, level: Level, label: string }[]} members
 * @property {number} needed
 * @property {number} control
 * @property {boolean} public
 * @property {number} lifetime  Seconds.
 */
/**
 * @typedef {object} Proposed  The proposal a propose made, as what waits first shows it.
 * @property {number} id          Its number.
 * @property {boolean} sendable   The person's own send is all it still takes: it has the approvals it takes as it is
 *                                (theirs was enough), and they may send it. The page then opens it, where "Send now" is.
 */
/**
 * @typedef {{ kind: "proposed" | "approved" | "sent" | "rejected" | "withdrawn" | "expired", id: number, account: Account, actor: Account, closed?: boolean }
 *   | { kind: "membersChanged", account: Account, added: Account[], removed: Account[], changed: Account[] }} RecordEvent
 */
/**
 * @typedef {object} ToldLine  One line of a description.
 * @property {string} name        A person, a key, or what a figure is ("To send").
 * @property {string} value       What it WOULD BE.
 * @property {string} [now]       What it is now, where that differs.
 * @property {"" | "added" | "removed" | "changed"} change  How it stands against now.
 * @property {string} label       A member's label: somebody's word, shown as theirs.
 * @property {string} [labelNow]  The label now, where that differs ("": none now).
 */
/**
 * @typedef {object} Told  WHAT ONE ACTION WOULD DO, worked out from the action itself, in fixed words. The page
 *   draws it and decodes nothing. It is what an approver approves on, so nothing in it is anybody else's wording:
 *   what somebody wrote travels apart (`says`, `quoted`, a line's `label`) and is shown as theirs.
 * @property {string} title       The page's own one line of it; for an action that cannot be described, its
 *                                service and method by name ("tokens: credit").
 * @property {boolean} unknown    True: what it does cannot be said here (another service's action, or one that
 *                                cannot be read). Nothing is made up for it and its data is not shown.
 * @property {string} [says]      What the action's OWN service says of it, when it is another service's: theirs.
 * @property {string} [quoted]    Words written inside the action by whoever sends it (a reason): theirs.
 * @property {{ title: string, lines: ToldLine[] }[]} sections
 * @property {string[]} cautions  What must be known before approving.
 * @property {boolean} compared   False: what the account is now could not be read, so nothing is said to differ.
 */
/**
 * @typedef {object} Hooks
 * @property {(role: Account, person: Account) => Promise<Level>} mayAct   The person's level in the account now: who may propose is given "Send now" for what it has approved.
 * @property {(account: Account) => Promise<RecordView>} record
 * @property {(person: Account) => Promise<ProposalView[]>} awaiting      Open proposals the person can approve, across accounts.
 * @property {(account: Account) => Promise<ProposalView[]>} proposalsOf
 * @property {(person: Account) => Promise<ProposalView[]>} proposedBy
 * @property {(id: number) => Promise<ProposalView | null>} proposal
 * @property {(account: Account) => Promise<ClosedView[]>} history
 * @property {(account: Account, told: Account) => Promise<Account>} answeredAs   the person the service answers on the page of `account`
 * @property {(account: Account) => Promise<ProposalView[]>} readyOf   approved by enough, not sent yet
 * @property {(person: Account, role: Account) => Promise<number>} waitingCount
 * @property {(account: Account, person: Account) => Promise<{ outcome: "refused" | "propose" | "propose-and-approve" | "approve-and-send", approvalsNeededAfter: number, canApprove: Account[] }>} sendOutcome
 * @property {(account: Account, record: NewRecord, reason: string) => Promise<Proposed>} proposeSetRecord  The action `propose(account, [setRecord(account, …record)], reason, none)`: saving the People tab. The proposal it made.
 * @property {(account: Account, invites: { account: Account, level: Level }[], reason: string) => Promise<Proposed>} proposeInviteMembers  The action `propose(account, [inviteMembers(account, invites)], reason, none)`: people added on the People tab. Each is a member once they accept. The proposal it made.
 * @property {(id: number) => Promise<boolean>} approve                   The person's own send. True: complete.
 * @property {(id: number) => Promise<{ sent: true } | { sent: false, outOfFuel: Account }>} sendPreApproved
 *   THE ACCOUNT'S OWN SEND of a proposal that has its approvals: a second send, unsigned, charged to the account.
 *   `sent`: it was sent. Not sent, with `outOfFuel`: the account (named) cannot pay for it, and nothing was sent;
 *   the page then offers that the person pays. Any other refusal is thrown.
 * @property {(id: number) => Promise<void>} payAndSend                   The same send as the PERSON'S own transaction, which the person pays for, the space it uses included (the page's offer says so): only after they pressed the offer for an account that is out of fuel. A member who may propose or approve may (`mayAct`).
 * @property {(id: number, reason: string) => Promise<void>} reject
 * @property {(id: number) => Promise<void>} withdraw
 * @property {(fn: (event: RecordEvent) => void) => () => void} onEvent   The service's events 0 to 6. Returns the function that stops it.
 * @property {(account: Account, fn: (state: { followed: boolean }) => void) => () => void} onWaitingChanged
 *   WHAT WAITS IN `account`, WATCHED: `fn` is told at the watch's first word and whenever what waits there changed
 *   after that, whoever changed it. `followed` false: changes do not arrive by themselves (the node's events are not
 *   reaching this browser, or the account is not one of the person's own), and what was read is as of then. Returns
 *   the function that closes the watch: nothing is left asking after it.
 * @property {(action: ActionView) => Promise<Told>} describe            What one action would do, in full: see `Told`.
 * @property {(account: Account) => string} nameOf                        NOT THE ACCOUNT SERVICE'S: an account's display name is its profile's.
 */

/** True while the answers below are sample data. The one place that says so: the page's "Sample data" line reads it. */
export const SAMPLE = true;

// ---------------------------------------------------------------------------------------------------------------
// THE SAMPLE. One story: alice shares Acme Treasury (2 of 3) with bob and carol; dave may propose, erin may view;
// Payroll is owned outright by Acme Treasury. Whoever is signed in is shown alice's part under their own name.

const NAMES = { "acme-treasury": "Acme Treasury", payroll: "Payroll", family: "Family", "book-club": "Book Club" };
const HOUR = 3600e3, DAY = 24 * HOUR;
const ago = (ms) => new Date(Date.now() - ms);
const ahead = (ms) => new Date(Date.now() + ms);
const BYTES = new Uint8Array();

const acme = (person) => ({
    account: "acme-treasury", status: "ok",
    members: [{ account: person, level: "approve", label: "" }, { account: "bob", level: "approve", label: "" }, { account: "carol", level: "approve", label: "" }, { account: "dave", level: "propose", label: "" }, { account: "erin", level: "view", label: "" }],
    membersHidden: false, approvalsNeeded: 2, approvers: 3, public: false, controlNeeded: 2, lifetime: 7 * 86400, changes: 4, changed: ago(12 * DAY), yourLevel: "approve",
});
const solo = (person) => ({
    account: person, status: "ok",
    members: [{ account: person, level: "approve", label: "" }],
    membersHidden: false, approvalsNeeded: 1, approvers: 1, public: false, controlNeeded: 1, lifetime: 7 * 86400, changes: 0, changed: null, yourLevel: "approve",
});

const SAID = new Map(); // what each sample action is told as (`Told`), by its place: "<proposal>/<index>"
const PUBLIC_MEANS = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";
/** A sample line: (name, what it would be, what it is now where that differs, how it differs). */
const line = (name, value, now, change = now === undefined ? "" : "changed") => ({ name, value, ...(now === undefined ? {} : { now }), change, label: "" });
/** A sample `setRecord` of Acme Treasury, told in full: its people, then its rules. */
const record = (title, people, rules, cautions = []) => ({ service: "auth-multi", method: "setRecord", title, unknown: false, sections: [{ title: "People", lines: [...people, line("Keys", "None")] }, { title: "Rules", lines: rules }], cautions, compared: true });
/** A sample action of another service: named, not described; what that service says of it is its own line. */
const foreign = (service, method, says) => ({ service, method, title: `${service}: ${method}`, unknown: true, says, sections: [], cautions: [], compared: true });
const proposals = (person) => {
    const p = (id, o, said) => {
        SAID.set(`${id}/0`, said);
        const approvals = o.approved.length;
        return { id, account: "acme-treasury", onBehalfOf: [], proposer: o.approved[0].member, expired: false, control: false, rejected: [], approvalsNeeded: 2, approvals, complete: approvals >= 2, steps: [{ account: "acme-treasury", have: approvals, needed: 2 }], sentAs: "acme-treasury", ...o, actions: [{ sender: o.sentAs ?? "acme-treasury", service: said.service, method: said.method, rawData: said.bytes ?? BYTES }] };
    };
    const three = [line(person, "Approve"), line("bob", "Approve"), line("carol", "Approve")];
    return [
        p(51, { reason: "Invoice 118: website hosting for December", proposed: ago(3 * HOUR), expires: ahead(7 * DAY - 3 * HOUR), approved: [{ member: "bob", when: ago(3 * HOUR) }], canStillApprove: [person, "carol"] }, foreign("tokens", "credit", "Send 500 psi to dave")),
        p(52, { onBehalfOf: ["payroll"], sentAs: "payroll", reason: "December pay run", proposed: ago(5 * HOUR), expires: ahead(3 * DAY), approved: [{ member: "carol", when: ago(5 * HOUR) }], canStillApprove: [person, "bob"] }, foreign("tokens", "credit", "Pay 1,200 psi to erin")),
        p(
            53,
            { control: true, reason: "Dave signs off invoices from January", proposed: ago(20 * HOUR), expires: ahead(6 * DAY), approved: [{ member: person, when: ago(20 * HOUR) }], canStillApprove: ["bob", "carol"] },
            record("Change who controls acme-treasury: 2 of 4, 5 listed", [...three, line("dave", "Approve", "Propose"), line("erin", "View")], [line("To send", "2 of 4", "2 of 3"), line("To change who controls it", "2 of 4", "2 of 3"), line("Public", "No"), line("Proposals stay open for", "7 days")]),
        ),
        // (bob wants the account public: what that opens is said to whoever is asked to approve, `cautions`.)
        p(
            55,
            { control: false, reason: "The auditors start on Monday", proposed: ago(2 * HOUR), expires: ahead(7 * DAY - 2 * HOUR), approved: [{ member: "bob", when: ago(2 * HOUR) }], canStillApprove: [person, "carol"] },
            {
                ...record("Change who controls acme-treasury: 2 of 3, 5 listed, public", [...three, line("dave", "Propose"), line("erin", "View")], [line("To send", "2 of 3"), line("To change who controls it", "2 of 3"), line("Public", "Yes", "No"), line("Proposals stay open for", "7 days")], [`acme-treasury would be public. ${PUBLIC_MEANS}`]),
                bytes: new Uint8Array([55]),
            },
        ),
    ];
};
const closedHere = new Set(); // sample proposals answered on this page
let cast = "alice"; // who plays alice: the person the page last asked about
const open = (person) => proposals((cast = person)).filter((p) => !closedHere.has(p.id));
const ok = (value) => Promise.resolve(value);

/** @type {Hooks} */
export const hooks = {
    mayAct: (role, person) => ok(role === person || role === "acme-treasury" || role === "payroll" ? "approve" : "none"),
    record: (account) => ok(account === "acme-treasury" ? acme(cast) : solo(account)),
    awaiting: (person) => ok(open(person).filter((p) => p.canStillApprove.includes(person))),
    proposalsOf: (account) => ok(open(cast).filter((p) => p.account === account)),
    proposedBy: (person) => ok(open(person).filter((p) => p.proposer === person)),
    proposal: (id) => ok(proposals(cast).find((p) => p.id === id) ?? null),
    history: (account) =>
        ok([
            { id: 48, account, outcome: "executed", by: "carol", when: ago(14 * DAY), proposer: "carol", reason: "November pay run", closeReason: "", proposed: ago(15 * DAY), control: false, approved: ["carol", "alice"], rejected: [], methods: [{ service: "tokens", method: "credit" }] },
            { id: 46, account, outcome: "rejected", by: "bob", when: ago(20 * DAY), proposer: "dave", reason: "Advance", closeReason: "Not agreed", proposed: ago(21 * DAY), control: false, approved: [], rejected: ["bob", "carol"], methods: [{ service: "tokens", method: "credit" }] },
        ]),
    answeredAs: (_account, told) => ok(told),
    readyOf: (account) => ok(open(cast).filter((p) => p.account === account && p.complete && !p.expired)),
    waitingCount: (person, role) => ok(role === "acme-treasury" ? open(person).filter((p) => p.canStillApprove.includes(person)).length : 0),
    sendOutcome: (account, person) => ok({ outcome: "propose-and-approve", approvalsNeededAfter: 1, canApprove: ["bob", "carol"] }),
    proposeSetRecord: (account, record, reason) => ok({ id: 54, sendable: false }),
    proposeInviteMembers: (account, invites, reason) => ok({ id: 55, sendable: false }),
    approve: (id) => ok(true),
    sendPreApproved: (id) => ok((closedHere.add(id), { sent: true })),
    payAndSend: (id) => ok(void closedHere.add(id)),
    reject: (id, reason) => ok(void closedHere.add(id)),
    withdraw: (id) => ok(void closedHere.add(id)),
    onEvent: (fn) => () => {},
    // (The sample does not change: nothing is told.)
    onWaitingChanged: (account, fn) => () => {},
    describe: (action) => ok(structuredClone(SAID.get(`${action.rawData?.[0]}/0`) ?? [...SAID.values()].find((s) => s.service === action.service && s.method === action.method && (s.method !== "credit" || s.says.includes(action.sender === "payroll" ? "Pay" : "Send"))) ?? foreign(action.service, action.method))),
    nameOf: (account) => NAMES[account] ?? account,
};
