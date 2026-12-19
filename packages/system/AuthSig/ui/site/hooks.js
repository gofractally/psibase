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
//             action's sender is the account;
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
 * @property {Account} [keyService]  The service that verifies the key's signatures.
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
 * @property {Account} sentAs        The account the send is charged to.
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
 * @typedef {object} NewRecord  The arguments of the action `setRecord` after the account.
 * @property {{ account?: Account, key?: { service: Account, rawData: Uint8Array }, level: Level, label: string }[]} members
 * @property {number} needed
 * @property {number} control
 * @property {boolean} public
 * @property {number} lifetime  Seconds.
 */
/**
 * @typedef {{ kind: "proposed" | "approved" | "sent" | "rejected" | "withdrawn" | "expired", id: number, account: Account, actor: Account, closed?: boolean }
 *   | { kind: "membersChanged", account: Account, added: Account[], removed: Account[], changed: Account[] }} RecordEvent
 */
/**
 * @typedef {object} Hooks
 * @property {(role: Account, person: Account) => Promise<Level>} mayAct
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
 * @property {(account: Account, record: NewRecord, reason: string) => Promise<number>} proposeSetRecord  The action `propose(account, [setRecord(account, …record)], reason, none)`: saving the People tab. The proposal's number.
 * @property {(account: Account, invites: { account: Account, level: Level }[], reason: string) => Promise<number>} proposeInviteMembers  The action `propose(account, [inviteMembers(account, invites)], reason, none)`: people added on the People tab. Each is a member once they accept. The proposal's number.
 * @property {(id: number) => Promise<boolean>} approve                   The person's own send. True: complete.
 * @property {(id: number) => Promise<void>} sendPreApproved              A second send, unsigned, charged to the account.
 * @property {(id: number, reason: string) => Promise<void>} reject
 * @property {(id: number) => Promise<void>} withdraw
 * @property {(fn: (event: RecordEvent) => void) => () => void} onEvent   The service's events 0 to 6. Returns the function that stops it.
 * @property {(action: ActionView) => Promise<{ app: string, title: string, lines: [string, string][], cautions?: string[] }>} describe
 *   NOT THE ACCOUNT SERVICE'S: what an action says in words is told by the service it belongs to (its plugin
 *   renders it). Here until that path exists for a page.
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

const SAID = new Map(); // what each sample action says in words, by its place: "<proposal>/<index>"
const proposals = (person) => {
    const p = (id, o, said) => {
        SAID.set(`${id}/0`, said);
        const approvals = o.approved.length;
        return { id, account: "acme-treasury", onBehalfOf: [], proposer: o.approved[0].member, expired: false, control: false, rejected: [], approvalsNeeded: 2, approvals, complete: approvals >= 2, steps: [{ account: "acme-treasury", have: approvals, needed: 2 }], sentAs: "acme-treasury", ...o, actions: [{ sender: o.sentAs ?? "acme-treasury", service: said.service, method: said.method, rawData: said.bytes ?? BYTES }] };
    };
    return [
        p(51, { reason: "Invoice 118: website hosting for December", proposed: ago(3 * HOUR), expires: ahead(7 * DAY - 3 * HOUR), approved: [{ member: "bob", when: ago(3 * HOUR) }], canStillApprove: [person, "carol"] }, { service: "tokens", method: "credit", app: "Wallet", title: "Send 500 psi to dave", lines: [["To", "dave"], ["Amount", "500 psi"], ["Note", "Invoice 118"]] }),
        p(52, { onBehalfOf: ["payroll"], sentAs: "payroll", reason: "December pay run", proposed: ago(5 * HOUR), expires: ahead(3 * DAY), approved: [{ member: "carol", when: ago(5 * HOUR) }], canStillApprove: [person, "bob"] }, { service: "tokens", method: "credit", app: "Wallet", title: "Pay 1,200 psi to erin", lines: [["To", "erin"], ["Amount", "1,200 psi"], ["Note", "December"]] }),
        p(53, { control: true, reason: "Dave signs off invoices from January", proposed: ago(20 * HOUR), expires: ahead(6 * DAY), approved: [{ member: person, when: ago(20 * HOUR) }], canStillApprove: ["bob", "carol"] }, { service: "auth-multi", method: "setRecord", app: "Account", title: "Make dave an approver of Acme Treasury", lines: [["dave", "Propose → Approve"], ["Approvals needed", "2 of 4"]] }),
        // (bob wants the account public: what that opens is said to whoever is asked to approve, `cautions`.)
        p(55, { control: false, reason: "The auditors start on Monday", proposed: ago(2 * HOUR), expires: ahead(7 * DAY - 2 * HOUR), approved: [{ member: "bob", when: ago(2 * HOUR) }], canStillApprove: [person, "carol"] }, { service: "auth-multi", method: "setRecord", bytes: new Uint8Array([55]), app: "Account", title: "Change who controls acme-treasury: 2 of 3, 5 listed, public", lines: [], cautions: ["acme-treasury would be public. Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading."] }),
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
    proposeSetRecord: (account, record, reason) => ok(54),
    proposeInviteMembers: (account, invites, reason) => ok(55),
    approve: (id) => ok(true),
    sendPreApproved: (id) => ok(void closedHere.add(id)),
    reject: (id, reason) => ok(void closedHere.add(id)),
    withdraw: (id) => ok(void closedHere.add(id)),
    onEvent: (fn) => () => {},
    describe: (action) => ok(structuredClone(SAID.get(`${action.rawData?.[0]}/0`) ?? [...SAID.values()].find((s) => s.service === action.service && s.method === action.method && (s.method !== "credit" || s.title.includes(action.sender === "payroll" ? "Pay" : "Send"))) ?? { app: action.service, title: `${action.service}: ${action.method}`, lines: [] })),
    nameOf: (account) => NAMES[account] ?? account,
};
