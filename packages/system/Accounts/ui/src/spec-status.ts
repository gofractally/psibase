// THE BUILD STATUS OF THE ACCOUNTS PAGE: one table, item by item.
//
// The mock is the design, complete. This table says, for every item on its
// four tabs and for every hook of the contract (hooks.ts), what stands
// between the design and the live page:
//   a  works today: the accounts client plugin answers it
//   b  needs a call in a client plugin that exists (which, and what it would call)
//   c  needs chain support: the services keep no such thing today
//   h  needs host support: it works today in the terminal, whose host offers what it needs; in a browser
//      the host does not offer it to a page yet, and the live page says so in a sentence in the item's place
// with the evidence, as file:line of this repository.
//
// It is read by the MOCK only (hooks-mock.ts: the "Build status" markers and
// the "What to build" view) and written out as ../SPEC.md by
// scripts/write-spec.mjs, which `yarn mock` runs: the two cannot differ (a
// test holds SPEC.md to this file). The page (page.ts) does not read it: it
// only names its items (`data-spec`), and the live page is what the live
// hooks answer. Implementation words belong here; they are for the builder.
//
// (This file is also run by node as it is, to write SPEC.md: types only,
// nothing a type stripper cannot erase.)
import type { AccountsHooks } from "./hooks";

export type Hook = keyof AccountsHooks;
export type StatusClass = "a" | "b" | "c" | "h";
export type SpecRow = {
    /** The item's name on the page (`data-spec`). */
    id: string;
    screen: "Page" | "Profile" | "Security" | "Authority" | "Program";
    /** What the person sees or does. */
    item: string;
    class: StatusClass;
    /** a: "". b: the app(s) whose client plugin needs the call. c: what the chain lacks, in a few words. h: what the browser's host lacks. */
    where: string;
    /** What is to be built, for the builder. */
    needs: string;
    /** The hooks of the contract this item is answered by. */
    hooks: Hook[];
    /** file:line, from the repository's root. */
    evidence: string[];
};

const ACCOUNTS_API = "packages/system/Accounts/client-plugin/api/src/lib.rs";
const ACCOUNTS_HPP = "packages/system/Accounts/include/services/system/Accounts.hpp";
const AUTHSIG_API = "packages/system/AuthSig/client-plugin/api/src/lib.rs";
const AUTHSIG_HPP = "packages/system/AuthSig/include/services/system/AuthSig.hpp";
const MULTI_API = "packages/system/MultiAuth/client-plugin/api/src/lib.rs";
const PROFILES_API = "packages/user/Profiles/client-plugin/api/src/lib.rs";
const ROLES_API = "packages/system/Roles/client-plugin/api/src/lib.rs";
const LIVE = "packages/system/Accounts/ui/src/hooks-live.ts";
/** A page talks only to its own app's plugin: so each read of another app is a call the accounts plugin makes. */
const ONLY_OWN = "doc/src/specifications/app-architecture/client-plugins.md:44";
const NO_SLOTS = `${ACCOUNTS_HPP}:29-50 (the account row: accountNum, authService, authSequence, txSequence; no owner, no manager)`;

export const SPEC: SpecRow[] = [
    // ------------------------------------------------------------------ Page
    {
        id: "page.session",
        screen: "Page",
        item: "Who is signed in, the network's name, Sign in, the time",
        class: "a",
        where: "",
        needs: "",
        hooks: ["session", "onSession", "network", "links", "now"],
        evidence: [`${LIVE} (common-lib's clientPlugin: state, onState, networkName)`],
    },
    {
        id: "page.viewing",
        screen: "Page",
        item: "Showing another account you may act as, and Back to your own",
        class: "c",
        where: "owner and manager of an account",
        needs: "Follows 'Accounts this account owns or manages' (profile.related): the page itself is done.",
        hooks: [],
        evidence: [NO_SLOTS],
    },
    // --------------------------------------------------------------- Profile
    {
        id: "profile.name",
        screen: "Profile",
        item: "The account's name and initial",
        class: "a",
        where: "",
        needs: "",
        hooks: ["profile"],
        evidence: [`${LIVE} (profile: the name asked for)`],
    },
    {
        id: "profile.access.self",
        screen: "Profile",
        item: "\"You can act as this account because you are signed in as it\"",
        class: "a",
        where: "",
        needs: "",
        hooks: ["profile"],
        evidence: [`${LIVE} (profile: access is 'self' where the name is the session's)`],
    },
    {
        id: "profile.access.other",
        screen: "Profile",
        item: "\"You can act as this account because you own it / manage it / are a member of its team\"",
        class: "c",
        where: "owner and manager of an account",
        needs: "Two slots on the account (owner authority, manager authority) and a query of them. Until then only team membership can be said: accounts plugin -> roles `roles_of` (class b).",
        hooks: ["profile"],
        evidence: [NO_SLOTS, `${ROLES_API}:42 (roles_of: the accounts a person may act as)`],
    },
    {
        id: "profile.about",
        screen: "Profile",
        item: "Display name, short bio, picture",
        class: "b",
        where: "accounts (asking profiles)",
        needs: "accounts plugin: a read that asks the profiles plugin `profile(account)`.",
        hooks: ["profile"],
        evidence: [`${PROFILES_API}:112 (profile)`, `${PROFILES_API}:55-64 (Profile: display_name, bio, avatar)`, ONLY_OWN],
    },
    {
        id: "profile.about.edit",
        screen: "Profile",
        item: "Edit the name and the words in place; Save",
        class: "b",
        where: "accounts (asking profiles)",
        needs: "accounts plugin: a write that hands its transaction to the profiles plugin `save` (and `set_picture` for the picture).",
        hooks: ["saveAbout"],
        evidence: [`${PROFILES_API}:137 (save)`, `${PROFILES_API}:143 (set_picture)`],
    },
    {
        id: "profile.created",
        screen: "Profile",
        item: "Created on (date), and by whom",
        class: "c",
        where: "created date and creator of an account",
        needs: "accounts service: keep the time an account was created and its creator, and answer them in a query.",
        hooks: ["profile"],
        evidence: [NO_SLOTS],
    },
    {
        id: "profile.invited",
        screen: "Profile",
        item: "Invited by",
        class: "c",
        where: "inviter of an account, readable by others",
        needs: "invite service: a query of the inviter by account. Today `consumed(inviteId, inviter, account)` is told to the inviter's own session only.",
        hooks: ["profile"],
        evidence: ["packages/user/Invite/include/services/user/Invite.hpp:221-225 (consumed: to the inviter's session and nobody else)", "packages/user/Invite/client-plugin/api/src/lib.rs:154 (made_me: only about the signed-in account, for an id it knows)"],
    },
    {
        id: "profile.kind",
        screen: "Profile",
        item: "A person's account, or one that runs a program (opens the Program tab)",
        class: "b",
        where: "accounts",
        needs: "accounts plugin: a read of setcode's query `code(account)` (accounts is setcode's front). The same call as program.status.",
        hooks: ["profile"],
        evidence: ["packages/system/SetCode/src/RSetCode.cpp:71 (code(account))", `${LIVE} (program: not known today)`],
    },
    {
        id: "profile.related",
        screen: "Profile",
        item: "Accounts this account owns or manages, each opening its page",
        class: "c",
        where: "owner and manager of an account, looked up from the owner's side",
        needs: "The two slots, and a query by owner and by manager. Today: auth-delg has a `by_owner` index that no query uses; roles `roles_of` lists only accounts whose auth service told the registry.",
        hooks: ["profile"],
        evidence: [NO_SLOTS, "packages/system/AuthDelegate/service-rs/src/lib.rs:29-32 (by_owner)", `${ROLES_API}:42 (roles_of)`],
    },
    // -------------------------------------------------------------- Security
    {
        id: "security.indirect",
        screen: "Security",
        item: "\"Nobody signs in to this account directly\", pointing to Authority",
        class: "b",
        where: "accounts",
        needs: "accounts plugin: a read of its own service's `getAccount(account)` for the auth service an account uses.",
        hooks: ["security"],
        evidence: ["packages/system/Accounts/src/RAccounts.cpp:50 (getAccount)", `${ACCOUNTS_API}:123-159 (the plugin's calls: none reads the accounts service)`],
    },
    {
        id: "security.passkeys",
        screen: "Security",
        item: "Passkeys / devices, each with the day it was added, this device marked",
        class: "c",
        where: "a list of an account's passkeys with the day each was added",
        needs: "auth-sig keeps two keys per account (owner, active) and no day for either. A list of keys per account, with when each was added and a label.",
        hooks: ["security"],
        evidence: [`${AUTHSIG_HPP}:176-182 (owner, active)`, `${AUTHSIG_API}:21-28 (KeyInfo: verifier, sequence, ending)`],
    },
    {
        id: "security.passkey.add",
        screen: "Security",
        item: "Add a passkey",
        class: "c",
        where: "more than one sign-in key per account",
        needs: "Follows security.passkeys. Today a key is replaced, not added: `setKeys`, `requestOwnerChange`.",
        hooks: ["addPasskey"],
        evidence: [`${AUTHSIG_HPP}:352 (setKeys)`, `${AUTHSIG_HPP}:363 (requestOwnerChange)`],
    },
    {
        id: "security.keytype",
        screen: "Security",
        item: "Key type cards, the current one marked",
        class: "b",
        where: "accounts (asking auth-sig)",
        needs: "accounts plugin: a read that asks the auth-sig plugin `status(account)` and maps `sign_in.verifier` to a key type; the list of types the network provides.",
        hooks: ["security"],
        evidence: [`${AUTHSIG_API}:69 (status)`, `${AUTHSIG_API}:23 (KeyInfo.verifier)`, "rust/psibase/src/verifier.rs:38-47 (the verifiers allowed for each key type)"],
    },
    {
        id: "security.keytype.standard",
        screen: "Security",
        item: "Key type: Standard (P-256)",
        class: "b",
        where: "accounts (asking auth-sig)",
        needs: "As security.keytype.",
        hooks: ["security"],
        evidence: ["rust/psibase/src/verifier.rs:46 (R1_VERIFIERS)"],
    },
    {
        id: "security.keytype.p384",
        screen: "Security",
        item: "Key type: P-384",
        class: "b",
        where: "accounts (asking auth-sig)",
        needs: "As security.keytype. The verifier exists (verify-384, #2554).",
        hooks: ["security"],
        evidence: ["rust/psibase/src/verifier.rs:39-42 (VERIFY_384)"],
    },
    {
        id: "security.keytype.quantum",
        screen: "Security",
        item: "Key type: Quantum-safe",
        class: "c",
        where: "a quantum-safe key as an account's key",
        needs: "auth-sig refuses a verifier that is not allowed for the key's type; verify-mld and verify-fn5 exist as services but are no account key type. Allow one, and derive such a key from the passkey.",
        hooks: ["security"],
        evidence: ["packages/system/AuthSig/src/AuthSig.cpp:69-73 (verifier is not allowed for this type of key)", "packages/system/VerifyMlDsa/service/src/lib.rs:1-3"],
    },
    {
        id: "security.keytype.apply",
        screen: "Security",
        item: "Apply the key type picked",
        class: "b",
        where: "auth-sig, and accounts (asking it)",
        needs: "auth-sig plugin: a write (its new plugin changes nothing yet) that sets the account's keys to the same passkey's key of the type picked, at passkey freshness 0; accounts plugin: the call that asks it.",
        hooks: ["applyKeyType"],
        evidence: [`${AUTHSIG_API}:9-12 ("It changes nothing yet")`, `${AUTHSIG_HPP}:352-363 (setKeys, requestOwnerChange)`],
    },
    {
        id: "security.recovery",
        screen: "Security",
        item: "Recovery partner and waiting time (none / set)",
        class: "b",
        where: "accounts (asking auth-sig)",
        needs: "accounts plugin: a read that asks the auth-sig plugin `status(account)`: `partner`, `pause_seconds`, `freeze_seconds`.",
        hooks: ["security"],
        evidence: [`${AUTHSIG_API}:46-63 (Status)`, `${AUTHSIG_API}:69 (status)`],
    },
    {
        id: "security.recovery.set",
        screen: "Security",
        item: "Set, change or remove the recovery partner and the waiting time",
        class: "b",
        where: "auth-sig, and accounts (asking it)",
        needs: "auth-sig plugin: writes for the service's `requestPartnerChange` and `requestDelays` (the new plugin has none); accounts plugin: the call that asks it.",
        hooks: ["setRecovery"],
        evidence: [`${AUTHSIG_HPP}:367 (requestPartnerChange)`, `${AUTHSIG_HPP}:371 (requestDelays)`, `${AUTHSIG_API}:9-12`],
    },
    {
        id: "security.recovery.running",
        screen: "Security",
        item: "A recovery is under way: who started it, the time left",
        class: "b",
        where: "accounts (asking auth-sig)",
        needs: "accounts plugin: from the auth-sig plugin's `status`: `state`, `until`, `pending`, `recovery_requests`.",
        hooks: ["security"],
        evidence: [`${AUTHSIG_API}:46-63 (Status: state, until, pending, recovery_requests)`],
    },
    {
        id: "security.recovery.cancel",
        screen: "Security",
        item: "Cancel recovery",
        class: "c",
        where: "an action by which the account itself cancels a recovery",
        needs: "auth-sig: no action was found by which the account cancels a pending request of its own; only the partner's `reject` ends one. Add it (owner key), then the plugin calls.",
        hooks: ["cancelRecovery"],
        evidence: [`${AUTHSIG_HPP}:367-414 (the actions: requestPartnerChange … unfreezeWith; none cancels by the account)`],
    },
    {
        id: "security.activity",
        screen: "Security",
        item: "Recent sign-in and security activity",
        class: "c",
        where: "a record of sign-ins and security changes",
        needs: "auth-sig emits no events and nothing records a sign-in. Events for key, partner and recovery changes; sign-ins from the client's own log.",
        hooks: ["security"],
        evidence: [`${AUTHSIG_HPP} (no Events struct)`, `${ACCOUNTS_HPP}:191-197 (accounts' only events: froze, unfroze)`],
    },
    // ------------------------------------------------------------- Authority
    {
        id: "authority.manager",
        screen: "Authority",
        item: "\"Day to day\": the manager, as its own team",
        class: "c",
        where: "owner and manager of an account",
        needs: "accounts service: a manager slot beside the owner slot, each an authority; routine actions ask the manager, then the owner.",
        hooks: ["authority"],
        evidence: [NO_SLOTS],
    },
    {
        id: "authority.owner",
        screen: "Authority",
        item: "\"Control\": the owner, as its own team",
        class: "c",
        where: "owner and manager of an account",
        needs: "As authority.manager. The nearest today is ONE team per account: auth-multi's record (members, approvals_needed, control_needed).",
        hooks: ["authority"],
        evidence: [NO_SLOTS, `${MULTI_API}:40-56 (Record)`],
    },
    {
        id: "authority.members",
        screen: "Authority",
        item: "A team's members (people or keys) and the approvals it needs",
        class: "b",
        where: "accounts (asking auth-multi)",
        needs: "accounts plugin: a read that asks the auth-multi plugin `record(account)`.",
        hooks: ["authority"],
        evidence: [`${MULTI_API}:238 (record)`, `${MULTI_API}:27-36 (Member: an account or a key)`],
    },
    {
        id: "authority.members.edit",
        screen: "Authority",
        item: "Add person or key (the name is checked), Remove, Approvals needed",
        class: "b",
        where: "accounts (asking auth-multi)",
        needs: "accounts plugin: `getAccount` of its own service for the name; the staged team goes to the auth-multi plugin `propose_set_record`.",
        hooks: ["accountExists", "saveAuthority"],
        evidence: [`${MULTI_API}:257 (propose_set_record)`, "packages/system/Accounts/src/RAccounts.cpp:50 (getAccount)"],
    },
    {
        id: "authority.members.key",
        screen: "Authority",
        item: "Add a key of this device",
        class: "b",
        where: "accounts (asking the host's vault)",
        needs: "accounts plugin: a call for a public key derived from this device's passkey, to be a member.",
        hooks: ["newKey"],
        evidence: [`${MULTI_API}:27-36 (Member may be a key)`],
    },
    {
        id: "authority.weights",
        screen: "Authority",
        item: "Advanced: a weight per member and the weight needed",
        class: "c",
        where: "weights of a team's members",
        needs: "auth-multi: a member has a level (view, propose, approve) and every approver counts once. A weight per member and a threshold over weights.",
        hooks: ["authority", "saveAuthority"],
        evidence: [`${MULTI_API}:33 (level: view, propose or approve)`],
    },
    {
        id: "authority.save",
        screen: "Authority",
        item: "Save changes: both teams as staged, in one sending; sent / waiting for others / failed",
        class: "b",
        where: "accounts (asking auth-multi)",
        needs: "accounts plugin: one write, as authority.members.edit; its outcome (done, or waits) from the proposal's state.",
        hooks: ["saveAuthority"],
        evidence: [`${MULTI_API}:257 (propose_set_record -> the proposal's id)`],
    },
    {
        id: "authority.handover.manager",
        screen: "Authority",
        item: "Change who manages (name, then a confirming step)",
        class: "c",
        where: "owner and manager of an account",
        needs: "The manager slot, and an action of the owner that sets it.",
        hooks: ["handOver", "accountExists"],
        evidence: [NO_SLOTS],
    },
    {
        id: "authority.handover.owner",
        screen: "Authority",
        item: "Hand over control (name, then a confirming step)",
        class: "c",
        where: "owner and manager of an account",
        needs: "The owner slot, and an action of the owner that sets it. The nearest today: `setAuthServ` (old plugin only) and auth-delg's `setOwner`.",
        hooks: ["handOver", "accountExists"],
        evidence: [NO_SLOTS, `${ACCOUNTS_HPP}:151 (setAuthServ)`, "packages/system/AuthDelegate/service-rs/src/lib.rs:121 (setOwner)"],
    },
    {
        id: "authority.pending",
        screen: "Authority",
        item: "Changes waiting for approval, with who has approved",
        class: "b",
        where: "accounts (asking auth-multi)",
        needs: "accounts plugin: a read that asks the auth-multi plugin `proposals_of(account)`.",
        hooks: ["authority"],
        evidence: [`${MULTI_API}:240 (proposals_of)`, `${MULTI_API}:103-106 (Proposal: approved, rejected, can_still_approve, approvals_needed)`],
    },
    {
        id: "authority.pending.approve",
        screen: "Authority",
        item: "Approve a change that waits",
        class: "b",
        where: "accounts (asking auth-multi)",
        needs: "accounts plugin: a write that hands its transaction to the auth-multi plugin `approve(id)`.",
        hooks: ["approve"],
        evidence: [`${MULTI_API}:253 (approve)`],
    },
    // --------------------------------------------------------------- Program
    {
        id: "program.status",
        screen: "Program",
        item: "Whether the account runs a program, and since when; \"Add a program\" where it runs none",
        class: "b",
        where: "accounts",
        needs: "accounts plugin: a read of setcode's query `code(account)`. Until then the live page says nothing of it and the button reads \"Replace program\".",
        hooks: ["program"],
        evidence: ["packages/system/SetCode/src/RSetCode.cpp:71 (code(account))", `${LIVE} (program: known false)`],
    },
    {
        id: "program.replace",
        screen: "Program",
        item: "Choose a file, see it checked, confirm, replace the program",
        class: "h",
        where: "a file chooser for an app's page",
        needs: "Works today in the terminal: the terminal view asks for the file in the terminal's own chooser, at a command line and on the terminal page in a browser. On a page in a browser it needs host support: the chooser shown by Home's frame on the plugin's behalf, so the person picks the file there and the plugin reads it (the page never holds the file). Until then the live page shows what it knows of the program and, in the button's place, the sentence \"Replacing the program is done from the terminal for now.\" The page asks once whether a file can be asked for (`chooserOffered`); the host has no call that says what it offers, so the live hooks answer no, and that answer becomes the host's own when it has one.",
        hooks: ["chooserOffered", "chooseProgram", "replaceProgram"],
        evidence: [
            `${ACCOUNTS_API}:140 (choose_program)`,
            `${ACCOUNTS_API}:146 (replace_program)`,
            "packages/user/Supervisor/ui/src/host/host.ts:1338-1342 (pick_files, save_file: for the terminal page)",
            "packages/system/Accounts/cli-view/src/lib.rs:100 (the terminal view: choose_program)",
            `${LIVE} (chooserOffered: no)`,
        ],
    },
    {
        id: "program.requests",
        screen: "Program",
        item: "Another app asks to replace the program: Allow / Don't allow / Always trust",
        class: "a",
        where: "",
        needs: "",
        hooks: ["requests", "pendingRequest", "answerRequest", "onPresent", "onChange"],
        evidence: [`${ACCOUNTS_API}:149 (requests)`, `${ACCOUNTS_API}:152 (pending_request)`, `${ACCOUNTS_API}:155 (answer_request)`, `${ACCOUNTS_API}:168-170 (events)`],
    },
    {
        id: "program.trusted",
        screen: "Program",
        item: "Trusted apps, each with Remove",
        class: "a",
        where: "",
        needs: "",
        hooks: ["trusted", "distrust"],
        evidence: [`${ACCOUNTS_API}:157 (trusted)`, `${ACCOUNTS_API}:159 (distrust)`],
    },
];

export const CLASS_WORDS: Record<StatusClass, string> = { a: "works today", b: "needs a plugin call", c: "needs chain support", h: "needs host support" };
const MARK: Record<StatusClass, (row: SpecRow) => string> = {
    a: () => "works today",
    b: (row) => `needs a call in ${row.where}`,
    c: (row) => `needs chain support: ${row.where}`,
    h: (row) => `works in the terminal today; in the browser needs host support: ${row.where}`,
};
/** The marker of an item, as the mock shows it. */
export const markWords = (row: SpecRow): string => MARK[row.class](row);
export const specOf = (id: string): SpecRow | undefined => SPEC.find((row) => row.id === id);

/** The build list: the rows by what is needed, the chain's first. Each group: what to build, and the items it unblocks. */
export const buildList = (): { kind: string; what: string; rows: SpecRow[] }[] => {
    const groups: { kind: string; what: string; rows: SpecRow[] }[] = [];
    const kinds: [StatusClass, string][] = [
        ["c", "Chain service change"],
        ["b", "Plugin call"],
        ["h", "Host support (works in the terminal today)"],
        ["a", "Page only (works today)"],
    ];
    for (const [status, kind] of kinds)
        for (const row of SPEC.filter((one) => one.class === status)) {
            const what = status === "a" ? "Nothing: the accounts plugin answers these" : status === "b" ? `In ${row.where}` : row.where.replace(/^./, (first) => first.toUpperCase());
            const group = groups.find((one) => one.kind === kind && one.what === what);
            if (group) group.rows.push(row);
            else groups.push({ kind, what, rows: [row] });
        }
    return groups;
};

/** SPEC.md, whole. */
export const specMarkdown = (): string => {
    const cell = (text: string) => text.replace(/\|/g, "\\|");
    const count = (status: StatusClass) => SPEC.filter((row) => row.class === status).length;
    const lines = [
        "# Accounts page: what is designed, and what each item needs",
        "",
        "GENERATED from `src/spec-status.ts` by `scripts/write-spec.mjs` (`yarn mock` runs it). Do not edit: change the table and build the mock.",
        "",
        "The mock (`yarn mock`, then `mock-dist/index.html`) is the design, complete: nothing is left out of it for not being built.",
        "Its strip has **Build status** (a marker on every item) and **What to build** (this list). The live page shows class **a** only:",
        "an item of class b or c is absent there until it is built, never dead or faked. An item of class h works where the host",
        "offers what it needs (the terminal); in a browser the live page has a plain sentence in its place, saying where it is done.",
        "",
        `- **a** works today: ${count("a")} items`,
        `- **b** needs a call in a client plugin that exists: ${count("b")} items`,
        `- **c** needs chain support: ${count("c")} items`,
        `- **h** needs host support (works in the terminal today): ${count("h")} items`,
        "",
        "## What to build",
        "",
    ];
    let kind = "";
    for (const group of buildList()) {
        if (group.kind !== kind) lines.push(`### ${(kind = group.kind)}`, "");
        lines.push(`**${group.what}**`, "");
        for (const row of group.rows) lines.push(`- ${row.screen}: ${row.item} (\`${row.id}\`)${row.needs ? `\n  - ${row.needs}` : ""}`);
        lines.push("");
    }
    lines.push("## Every item, by screen", "", "| Screen | Item | Class | Needs | Hooks | Evidence |", "|---|---|---|---|---|---|");
    for (const row of SPEC)
        lines.push(`| ${row.screen} | ${cell(row.item)} (\`${row.id}\`) | ${row.class}: ${cell(markWords(row))} | ${cell(row.needs)} | ${row.hooks.map((hook) => `\`${hook}\``).join(", ")} | ${row.evidence.map(cell).join("; ")} |`);
    lines.push("");
    return lines.join("\n");
};
