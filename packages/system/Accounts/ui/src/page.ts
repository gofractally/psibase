// THE ACCOUNTS PAGE: psinet / Accounts / <username> / tabs.
//
// A view of its hooks (hooks.ts) and of nothing else: `mount` draws what
// they answer and tells them what the person did. The same code is the live
// page, the mock and what the unit tests press.
//
// THE TABS, each showing the account's real state, with what can be done
// about it done right there:
//   Profile    who the account is, and the accounts it owns or manages
//   Security   how YOU sign in to it: passkeys, key type, recovery, activity
//   Authority  who may act as it: the manager ("Day to day") and the owner
//              ("Control"), each a team; edits are staged and sent together
//   Program    the program it runs
// WHAT THE HOOKS CANNOT SAY IS NOT ON THE PAGE: a part they leave out is
// left out, and a tab they answer `null` for is not among the tabs. Nothing
// is disabled for want of support, promised, or handed to another app.
//
// ONE PRIMARY ACTION at a time: each tab has at most one, and a flow with a
// confirming step (handing over, replacing the program) takes the tab's
// place while it is open.
//
// PROGRAM, one step at a time, one primary action in each:
//   idle      whether the account runs a program (said only where known);  [Replace program]
//             (where the person cannot be asked for a file: a sentence saying where it is done, and no button)
//   choosing  the host's chooser is open
//   refused   the chosen file is no program: the check's own words;        [Choose another file]
//   confirm   the file is ready: its name; size and fingerprint in Details; [Replace program]  Cancel
//   sending   …
//   failed    why, in plain words (the network's own in Details);          [Try again]  Cancel
// and back to idle with "The program was replaced."
//
// ANOTHER APP'S REQUEST takes the place of the tabs while one waits: the
// plugin's question as it is, "Always trust <app> for this", Allow / Don't
// allow. Then the next one, then the tabs again. The apps always trusted
// are listed under Program, each with Remove.
//
// Words: a person reads "program", "file", "fingerprint", "passkey", "team".
// What a thing is made of is said only inside Details; a refusal that says
// it is given in plain words, with the check's own inside Details.
import {
    type Access,
    type AccountsHooks,
    type Asking,
    type Authority,
    type Chosen,
    type Member,
    type Profile,
    type ProgramState,
    type Related,
    type Security,
    type Session,
    type Team,
    type TrustedApp,
    why,
} from "./hooks";

export const TABS = ["profile", "security", "authority", "program"] as const;
export type Tab = (typeof TABS)[number];
const TAB_NAME: Record<Tab, string> = { profile: "Profile", security: "Security", authority: "Authority", program: "Program" };

type Step =
    | { at: "idle"; notice: string }
    | { at: "choosing" }
    | { at: "refused"; chosen: Chosen }
    | { at: "confirm"; chosen: Chosen }
    | { at: "sending"; chosen: Chosen }
    | { at: "failed"; chosen: Chosen; reason: string };

/** A size for a person: "512 bytes", "47.1 KB", "2.4 MB". */
export const sizeWords = (bytes: number): string =>
    bytes < 1024 ? `${bytes} ${bytes === 1 ? "byte" : "bytes"}` : bytes < 1024 * 1024 ? `${(bytes / 1024).toFixed(1)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`;
/** A fingerprint as it is read aloud and compared: in fours. */
export const fingerprintWords = (hex: string): string => hex.replace(/(.{4})(?=.)/g, "$1 ");
/** A name as the network writes one, whatever was typed: small letters, digits and hyphens. */
export const cleanName = (typed: string): string =>
    typed
        .toLowerCase()
        .replace(/_/g, "-")
        .replace(/[^a-z0-9-]/g, "")
        // A name begins with a letter.
        .replace(/^[^a-z]+/, "")
        .slice(0, 24);
/** A whole number, whatever was typed. NaN: nothing. */
const cleanNumber = (typed: string): string => typed.replace(/\D/g, "").slice(0, 3);
/** How long until something, for a person: "2 days 4 hours", "5 hours", "12 minutes". */
export const timeLeft = (seconds: number): string => {
    const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
    if (seconds < 60) return "less than a minute";
    const days = Math.floor(seconds / 86_400);
    const hours = Math.floor((seconds % 86_400) / 3600);
    if (days) return hours ? `${count(days, "day")} ${count(hours, "hour")}` : count(days, "day");
    return hours ? count(hours, "hour") : count(Math.floor(seconds / 60), "minute");
};

/** What a refusal says of what a program is made of stays inside Details. */
const INSIDE = /webassembly|wasm|module|component|magic|header|hash|sha-?256/i;
export const NOT_A_PROGRAM = "This file is not a program an account can run.";
export const refusalWords = (problem: string): { words: string; inside: string } => (INSIDE.test(problem) ? { words: NOT_A_PROGRAM, inside: problem } : { words: problem, inside: "" });
/** The same for what came back when the file was sent: said after "Not replaced: ". */
export const NOT_RUNNABLE = "this file is not a program this network can run.";
export const failureWords = (reason: string): { words: string; inside: string } => (INSIDE.test(reason) ? { words: NOT_RUNNABLE, inside: reason } : { words: reason, inside: "" });
/** Where the person cannot be asked for a file: the one sentence in the button's place. */
export const ELSEWHERE = { replace: "Replacing the program is done from the terminal for now.", add: "Adding a program is done from the terminal for now." } as const;

const totalOf = (team: Team) => team.members.reduce((sum, member) => sum + (member.weight || 0), 0);
const uniform = (team: Team) => team.members.every((member) => member.weight === 1);
const teamKey = (team: Team) => `${team.members.map((member) => `${member.kind} ${member.name} ${member.weight}`).join(",")}/${team.threshold}`;
const copyTeam = (team: Team): Team => ({ threshold: team.threshold, members: team.members.map((member) => ({ ...member })) });
export const TEAM_NAME = { manager: "Day to day", owner: "Control" } as const;
export type Which = keyof typeof TEAM_NAME;
/** Why a team as staged cannot be sent; "": it can. */
export const teamProblem = (title: string, team: Team): string => {
    if (!team.members.length) return `${title} needs at least one member.`;
    if (team.members.some((member) => !Number.isInteger(member.weight) || member.weight < 1)) return `${title}: each weight is a whole number, 1 or more.`;
    if (!Number.isInteger(team.threshold) || team.threshold < 1) return `${title}: at least 1 approval is needed.`;
    const total = totalOf(team);
    if (team.threshold > total) return `${title}: ${team.threshold} is needed, but all members together give only ${total}.`;
    return "";
};

const ACCESS_WORDS: Record<Access, string> = {
    self: "You can act as this account because you are signed in as it.",
    passkey: "You can act as this account because your passkey signs in to it.",
    "owner-manager": "You can act as this account because you own and manage it.",
    owner: "You can act as this account because you own it.",
    manager: "You can act as this account because you manage it.",
    "owner-team": "You can act as this account because you are a member of the team that controls it.",
    "manager-team": "You can act as this account because you are a member of the team that manages it day to day.",
    none: "You cannot act as this account.",
};
const RELATION_WORDS: Record<Related["relation"], string> = {
    "owner-manager": "Owns and manages it",
    owner: "Owns it",
    manager: "Manages it",
    "owner-team": "On the team that controls it",
    "manager-team": "On the team that manages it day to day",
};
/** The waiting times a recovery can be given, in days. */
export const WAITS = [1, 3, 7, 14, 30];

const dateWords = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });

export type Mounted = {
    /** Everything the page started has come to rest. */
    idle(): Promise<void>;
    /** Shows an account ("": the signed-in one) and a tab, as the address names them. */
    show(account: string, tab: Tab): void;
    stop(): void;
};

export const mount = (root: HTMLElement, hooks: AccountsHooks, first: Tab = "profile", firstAccount = ""): Mounted => {
    const doc = root.ownerDocument;
    // ---------------------------------------------------------- the state
    let session: Session = hooks.session();
    let network = "";
    let tab: Tab = first;
    /** The account shown, where it is not the signed-in one; "": that one. */
    let viewing = firstAccount;
    const shown = () => (viewing && viewing !== session.user ? viewing : session.user);

    // What was read. `undefined`: not read yet; `null`: the hooks cannot say (no such tab).
    let profile: Profile | undefined;
    let security: Security | null | undefined;
    let authority: Authority | null | undefined;
    let program: ProgramState = { known: false };
    /** Whether the person can be asked for a file here; `undefined`: not answered yet (neither the button nor the sentence). */
    let chooser: boolean | undefined;
    let step: Step = { at: "idle", notice: "" };
    let requests: Asking[] = [];
    let trusted: TrustedApp[] = [];
    /** The request the client asked to be shown first; "": the oldest. */
    let front = "";
    let alwaysTrust = false;
    let answering = false;
    let requestNote = "";
    let trustNote = "";
    const removing = new Set<string>();

    type Note = { text: string; bad: boolean };
    const none: Note = { text: "", bad: false };
    /** What is being sent now ("": nothing): one thing at a time on a tab. */
    let busy = "";

    // Profile.
    let about: { displayName: string; bio: string } | null = null;
    let profileNote = none;
    // Security.
    let picked = "";
    let recoveryForm: { partner: string; waitDays: number } | null = null;
    let securityNote = none;
    // Authority.
    let draft: { manager: Team; owner: Team } | null = null;
    const advanced = { manager: false, owner: false };
    const adding = { manager: "", owner: "" };
    const teamNote = { manager: "", owner: "" };
    let authorityNote = none;
    let flow: { which: Which; name: string; stage: "name" | "confirm" | "sending"; note: string } | null = null;

    /** Nothing staged, typed or half done is another account's. */
    const forget = () => {
        profile = security = authority = undefined;
        program = { known: false };
        step = { at: "idle", notice: "" };
        busy = "";
        about = null;
        picked = "";
        recoveryForm = null;
        draft = null;
        flow = null;
        advanced.manager = advanced.owner = false;
        adding.manager = adding.owner = teamNote.manager = teamNote.owner = "";
        profileNote = securityNote = authorityNote = none;
    };

    // Work in flight, so that a test (and `stop`) knows when the page rests.
    const working = new Set<Promise<unknown>>();
    const run = (work: Promise<unknown>) => {
        const tracked = work.catch((e) => console.error("accounts:", why(e))).finally(() => working.delete(tracked));
        working.add(tracked);
    };
    const idle = async () => {
        while (working.size) await Promise.all([...working]);
    };

    // ----------------------------------------------------------- reading
    // An answer about an account that is no longer the one shown is dropped.
    const read = <T>(ask: (account: string) => Promise<T>, keep: (answer: T) => void, without: T) => async () => {
        const account = shown();
        const answer = account ? await ask(account) : without;
        if (account !== shown()) return;
        keep(answer);
        draw();
    };
    const readProfile = read<Profile | undefined>(
        (account) => hooks.profile(account),
        (answer) => void (profile = answer),
        undefined,
    );
    const readSecurity = read<Security | null>(
        (account) => hooks.security(account),
        (answer) => void (security = answer),
        null,
    );
    const readAuthority = read<Authority | null>(
        (account) => hooks.authority(account),
        (answer) => {
            // Nothing staged: the teams shown are the ones just read.
            if (authority && !dirty(authority)) draft = null;
            authority = answer;
        },
        null,
    );
    const readProgram = read<ProgramState>(
        (account) => hooks.program(account),
        (answer) => void (program = answer),
        { known: false },
    );
    const readRequests = async () => {
        requests = session.user ? await hooks.requests() : [];
        draw();
    };
    const readTrusted = async () => {
        trusted = session.user ? await hooks.trusted() : [];
        draw();
    };
    const readAll = () => [readProfile, readSecurity, readAuthority, readProgram, readRequests, readTrusted].forEach((one) => run(one()));

    /** The tabs there are: one whose hooks cannot say anything is not among them. */
    const tabs = (): Tab[] => TABS.filter((name) => (name === "security" ? !!security : name === "authority" ? !!authority : true));
    const address = () => doc.defaultView?.history.replaceState(null, "", `#${viewing && viewing !== session.user ? `${viewing}/` : ""}${tab}`);
    const openTab = (name: Tab) => {
        tab = name;
        // The address names the tab, so that it can be linked and comes back on a reload.
        address();
        draw();
        root.querySelector<HTMLElement>(`[data-testid="tab-${name}"]`)?.focus();
    };
    const show = (account: string, name: Tab) => {
        const next = account === session.user ? "" : account;
        const other = next !== viewing;
        viewing = next;
        tab = name;
        if (other) forget();
        address();
        draw();
        if (other && session.ready) readAll();
    };

    /** One sending at a time: `work`, then what it says, then the reading again. */
    const send = (name: string, work: () => Promise<Note | void>, say: (note: Note) => void, after: () => Promise<void>) => {
        if (busy) return;
        busy = name;
        say(none);
        draw();
        run(
            work()
                .then(
                    (note) => say(note ?? none),
                    (e) => say({ text: why(e), bad: true }),
                )
                .then(() => {
                    busy = "";
                    return after();
                }),
        );
    };

    // ----------------------------------------------------- what is pressed
    const choose = () => {
        if (!chooser || step.at === "choosing" || step.at === "sending") return;
        step = { at: "choosing" };
        draw();
        run(
            hooks.chooseProgram().then(
                (chosen) => {
                    // Nothing chosen: where the person was.
                    step = !chosen ? { at: "idle", notice: "" } : chosen.problem ? { at: "refused", chosen } : { at: "confirm", chosen };
                    draw();
                },
                (e) => {
                    step = { at: "idle", notice: `No file was chosen: ${why(e)}` };
                    draw();
                },
            ),
        );
    };
    const replace = (chosen: Chosen) => {
        // Only a file that passed the check is ever sent.
        if (step.at === "sending" || chosen.problem || !shown()) return;
        const first = program.known && !program.runs;
        step = { at: "sending", chosen };
        draw();
        run(
            hooks
                .replaceProgram(shown(), chosen)
                .then(
                    () => void (step = { at: "idle", notice: first ? "The program was added." : "The program was replaced." }),
                    (e) => void (step = { at: "failed", chosen, reason: why(e) }),
                )
                .then(readProgram),
        );
    };
    const cancel = () => {
        step = { at: "idle", notice: "" };
        draw();
    };
    const answer = (request: Asking, allow: boolean) => {
        if (answering) return;
        answering = true;
        requestNote = "";
        draw();
        run(
            hooks
                // "Always" is a way of allowing: a refusal is never kept as a trust.
                .answerRequest(request.id, allow, allow && alwaysTrust)
                .then(
                    () => {
                        alwaysTrust = false;
                        if (front === request.id) front = "";
                    },
                    (e) => void (requestNote = why(e)),
                )
                .then(() => {
                    answering = false;
                    return Promise.all([readRequests(), readTrusted()]);
                }),
        );
    };
    const remove = (row: TrustedApp) => {
        const key = `${row.account}/${row.app}`;
        if (removing.has(key)) return;
        removing.add(key);
        trustNote = "";
        draw();
        run(
            hooks
                .distrust(row.account, row.app)
                .catch((e) => void (trustNote = why(e)))
                .then(() => {
                    removing.delete(key);
                    return readTrusted();
                }),
        );
    };

    // ----------------------------------------------------------- drawing
    const el = <K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string, testid?: string) => {
        const made = doc.createElement(tag);
        if (text !== undefined) made.textContent = text;
        if (className) made.className = className;
        if (testid) made.dataset.testid = testid;
        return made;
    };
    const button = (text: string, testid: string, press: () => void, primary = false, disabled = false) => {
        const made = el("button", text, primary ? "primary" : undefined, testid);
        made.type = "button";
        made.disabled = disabled;
        made.addEventListener("click", press);
        return made;
    };
    const link = (text: string, href: string, testid: string, className = "button primary") => {
        const made = el("a", text, className, testid);
        made.href = href;
        return made;
    };
    const facts = (rows: [string, string][]) => {
        const details = el("details", undefined, undefined, "details");
        details.append(el("summary", "Details"));
        const list = el("dl");
        for (const [name, value] of rows) list.append(el("dt", name), el("dd", value));
        details.append(list);
        return details;
    };
    const accountName = (name: string) => el("span", `@${name}`, "account-name");
    /** Names an item of the design (src/spec-status.ts has a row for each): the mock marks its build status by it. */
    const spec = <E extends HTMLElement>(made: E, id: string): E => {
        made.dataset.spec = id;
        return made;
    };
    const actions = (...made: HTMLElement[]) => {
        const row = el("div", undefined, "actions");
        row.append(...made);
        return row;
    };
    const noteOf = (note: Note, testid: string) => {
        const made = el("p", note.text, note.bad ? "note bad" : "notice", testid);
        made.setAttribute("role", "status");
        return made;
    };
    /** A sentence with account names in it: "@name" becomes a name. */
    const sentence = (words: string, className?: string, testid?: string, tag: "p" | "h2" = "p") => {
        const made = el(tag, undefined, className, testid);
        made.append(...words.split(/(@[a-z0-9-]+)/).map((part) => (/^@[a-z0-9-]+$/.test(part) ? accountName(part.slice(1)) : part)));
        return made;
    };
    /**
     * A field the person types in. What is typed is put right as it is typed (`clean`) and kept (`keep`)
     * without drawing the page again, so the typing is never interrupted; Enter is `enter`.
     */
    const field = (label: string, testid: string, value: string, keep: (value: string) => void, options: { clean?: (typed: string) => string; enter?: () => void; numeric?: boolean; long?: boolean; hideLabel?: boolean } = {}) => {
        const wrap = el("label", undefined, "field");
        const input = el(options.long ? "textarea" : "input", undefined, undefined, testid) as HTMLInputElement | HTMLTextAreaElement;
        input.value = value;
        if (options.hideLabel) input.setAttribute("aria-label", label);
        else wrap.append(el("span", label));
        if (input instanceof doc.defaultView!.HTMLInputElement) {
            input.type = "text";
            input.autocomplete = "off";
            input.spellcheck = false;
            if (options.clean) input.setAttribute("autocapitalize", "none");
            if (options.numeric) input.inputMode = "numeric";
        }
        input.addEventListener("input", () => {
            const clean = options.clean ? options.clean(input.value) : input.value;
            if (clean !== input.value) input.value = clean;
            keep(clean);
        });
        if (options.enter)
            input.addEventListener("keydown", (event) => {
                if ((event as KeyboardEvent).key !== "Enter") return;
                event.preventDefault();
                options.enter!();
            });
        wrap.append(input);
        return wrap;
    };
    /** What a typed value changes elsewhere on the page, without drawing it again. */
    let typed: (() => void)[] = [];

    const drawRequest = (request: Asking, waiting: number) => {
        const sheet = spec(el("section", undefined, "request", "request"), "program.requests");
        sheet.setAttribute("aria-labelledby", "request-question");
        const asked = el("h2", request.question, undefined, "request-question");
        asked.id = "request-question";
        sheet.append(asked);
        if (waiting > 1) sheet.append(el("p", `${waiting - 1} more ${waiting === 2 ? "request waits" : "requests wait"} after this one.`, "note", "request-more"));

        const check = el("label", undefined, "check");
        const box = el("input", undefined, undefined, "request-always");
        box.type = "checkbox";
        box.checked = alwaysTrust;
        box.disabled = answering;
        box.addEventListener("change", () => void (alwaysTrust = box.checked));
        check.append(box, el("span", request.always));
        sheet.append(check);

        sheet.append(actions(button("Allow", "request-allow", () => answer(request, true), true, answering), button("Don't allow", "request-decline", () => answer(request, false), false, answering)));
        if (requestNote) sheet.append(el("p", requestNote, "note bad", "request-note"));
        sheet.append(
            facts([
                ["Asked", dateWords(request.asked_at)],
                ["Size of the new program", `${sizeWords(request.size)} (${request.size} bytes)`],
                ["Fingerprint (SHA-256)", fingerprintWords(request.code_hash)],
            ]),
        );
        return sheet;
    };

    // ------------------------------------------------------------ Profile
    const saveAbout = () => {
        const next = about;
        if (!next) return;
        send(
            "about",
            () => hooks.saveAbout(shown(), { displayName: next.displayName.trim(), bio: next.bio.trim() }).then(() => void (about = null)),
            (note) => void (profileNote = note.bad ? { text: `Not saved: ${note.text}`, bad: true } : note),
            readProfile,
        );
    };
    const drawProfile = () => {
        const account = shown();
        const out: HTMLElement[] = [];
        const card = el("section", undefined, undefined, "profile");
        const known = profile?.account === account ? profile : undefined;
        const who = known?.about;

        const head = el("div", undefined, "who");
        if (who?.picture) {
            const picture = el("img", undefined, "avatar", "profile-picture");
            picture.src = who.picture;
            picture.alt = "";
            head.append(picture);
        } else head.append(el("div", (who?.displayName || account).slice(0, 1).toUpperCase(), "avatar", "profile-initial"));
        const names = el("div");
        if (who?.displayName) names.append(spec(el("h2", who.displayName, "big", "profile-display-name"), "profile.about"));
        const name = el("p", undefined, who?.displayName ? undefined : "big", "profile-name");
        name.append(accountName(account));
        names.append(name);
        head.append(names);
        card.append(spec(head, "profile.name"));

        if (about) {
            const editing = about;
            const saving = busy === "about";
            card.append(
                field("Name", "about-name", editing.displayName, (value) => void (editing.displayName = value)),
                field("About", "about-bio", editing.bio, (value) => void (editing.bio = value), { long: true }),
            );
            if (profileNote.text) card.append(noteOf(profileNote, "profile-note"));
            card.append(
                actions(
                    button(saving ? "Saving…" : "Save", "about-save", saveAbout, true, saving),
                    button(
                        "Cancel",
                        "about-cancel",
                        () => {
                            about = null;
                            profileNote = none;
                            draw();
                        },
                        false,
                        saving,
                    ),
                ),
            );
        } else if (who) {
            if (who.bio) card.append(spec(el("p", who.bio, undefined, "profile-bio"), "profile.about"));
            if (profileNote.text) card.append(noteOf(profileNote, "profile-note"));
            if (who.canEdit)
                card.append(
                    actions(
                        spec(
                            button(who.displayName || who.bio ? "Edit" : "Add a name and a few words", "about-edit", () => {
                                about = { displayName: who.displayName, bio: who.bio };
                                profileNote = none;
                                draw();
                            }),
                            "profile.about.edit",
                        ),
                    ),
                );
        }

        if (known) {
            const list = el("div", undefined, "facts");
            if (known.created !== undefined) list.append(spec(sentence(`Created ${dateWords(known.created)}${known.createdBy ? ` by @${known.createdBy}` : ""}.`, undefined, "profile-created"), "profile.created"));
            if (known.invitedBy) list.append(spec(sentence(`Invited by @${known.invitedBy}.`, undefined, "profile-invited"), "profile.invited"));
            if (known.kind === "person") list.append(spec(el("p", "A person's account.", undefined, "profile-kind"), "profile.kind"));
            if (known.kind === "program") {
                const kind = el("p", "This account runs a program: it is an app. ", undefined, "profile-kind");
                const to = button("See its program", "profile-to-program", () => openTab("program"));
                to.className = "inline";
                kind.append(to);
                list.append(spec(kind, "profile.kind"));
            }
            if (known.access) list.append(spec(el("p", ACCESS_WORDS[known.access], undefined, "profile-access"), known.access === "self" ? "profile.access.self" : "profile.access.other"));
            if (list.childElementCount) card.append(list);
        }
        out.push(card);

        if (known?.accounts) {
            const list = spec(el("section", undefined, undefined, "related"), "profile.related");
            const title = el("h2");
            title.append("Accounts ", accountName(account), " owns or manages");
            list.append(title);
            if (!known.accounts.length) list.append(el("p", "None.", "empty", "related-empty"));
            for (const row of known.accounts) {
                const line = button("", "related-row", () => show(row.account, "profile"));
                line.className = "row go";
                line.dataset.account = row.account;
                const text = el("div");
                const name = el("div");
                name.append(accountName(row.account));
                text.append(name, el("small", RELATION_WORDS[row.relation]));
                line.append(text, el("span", "›", "chevron"));
                line.setAttribute("aria-label", `Open ${row.account}`);
                list.append(line);
            }
            out.push(list);
        }
        return out;
    };

    // ----------------------------------------------------------- Security
    const securityAfter = () => Promise.all([readSecurity()]).then(() => undefined);
    const saySecurity = (note: Note) => void (securityNote = note);
    const drawSecurity = (state: Security) => {
        const account = shown();
        const out: HTMLElement[] = [];
        if (!state.direct) {
            const card = spec(el("section", undefined, undefined, "security"), "security.indirect");
            card.append(el("h2", "Security"), sentence(`Nobody signs in to @${account} directly. People act as it through its teams, each signing in to their own account.`, undefined, "security-indirect"));
            if (authority) card.append(actions(button("See who may act as it", "security-to-authority", () => openTab("authority"))));
            return [card];
        }
        const { recovery } = state;
        const current = state.keyTypes?.find((type) => type.current)?.id ?? "";
        const choice = picked || current;
        const running = recovery?.inProgress;
        // The one primary action: stopping a recovery, else a key type that was picked, else another passkey.
        const primary = running ? "cancel-recovery" : state.keyTypes && choice !== current ? "key-type" : "passkey";
        if (securityNote.text) out.push(noteOf(securityNote, "security-note"));

        if (recovery && running) {
            const card = spec(el("section", undefined, "request", "recovery-running"), "security.recovery.running");
            card.append(
                el("h2", "A recovery of this account is under way"),
                sentence(
                    `@${running.by} started it on ${dateWords(running.started)}. Unless you cancel it, @${running.by} takes control of @${account} in ${timeLeft(running.ends - hooks.now())}.`,
                    undefined,
                    "recovery-running-words",
                ),
                el("p", "If this is you getting back in after losing your passkeys, let it finish. If it is not, cancel it.", "note"),
                actions(spec(button(busy === "cancel-recovery" ? "Cancelling…" : "Cancel recovery", "recovery-cancel", () => send("cancel-recovery", () => hooks.cancelRecovery(account).then(() => ({ text: "The recovery was cancelled.", bad: false })), saySecurity, securityAfter), true, !!busy), "security.recovery.cancel")),
            );
            out.push(card);
        }

        if (state.passkeys) {
            const card = spec(el("section", undefined, undefined, "passkeys"), "security.passkeys");
            card.append(el("h2", "Passkeys"), sentence(`The devices that sign in to @${account}.`, "note"));
            for (const passkey of state.passkeys) {
                const line = el("div", undefined, "row", "passkey-row");
                const text = el("div");
                const name = el("div", passkey.name);
                if (passkey.thisDevice) name.append(" ", el("span", "This device", "badge", "passkey-this"));
                text.append(name, el("small", `Added ${dateWords(passkey.added)}`));
                line.append(text);
                card.append(line);
            }
            if (state.canAddPasskey)
                card.append(
                    actions(
                        spec(button(busy === "passkey" ? "Adding…" : "Add a passkey", "passkey-add", () => send("passkey", () => hooks.addPasskey(account).then(() => ({ text: "The passkey was added.", bad: false })), saySecurity, securityAfter), primary === "passkey", !!busy), "security.passkey.add"),
                    ),
                );
            out.push(card);
        }

        if (state.keyTypes) {
            const card = spec(el("section", undefined, undefined, "key-types"), "security.keytype");
            card.append(el("h2", "Key type"), el("p", "The same passkey, a different kind of key. More key types can be added from the App Store.", "note"));
            const group = el("div", undefined, "cards");
            group.setAttribute("role", "radiogroup");
            group.setAttribute("aria-label", "Key type");
            for (const type of state.keyTypes) {
                const one = spec(el("label", undefined, "card", "key-type"), `security.keytype.${type.id}`);
                one.dataset.id = type.id;
                const radio = el("input", undefined, undefined, "key-type-pick");
                radio.type = "radio";
                radio.name = "key-type";
                radio.checked = type.id === choice;
                radio.disabled = !!busy;
                radio.addEventListener("change", () => {
                    picked = type.id === current ? "" : type.id;
                    securityNote = none;
                    draw();
                });
                const text = el("div");
                const name = el("div", type.name, "card-name");
                if (type.current) name.append(" ", el("span", "Current", "badge", "key-type-current"));
                text.append(name, el("small", type.words));
                one.append(radio, text);
                group.append(one);
            }
            card.append(group);
            if (choice !== current) {
                card.append(
                    el("p", "Your passkey is asked for when you apply it.", "note", "key-type-ask"),
                    actions(
                        spec(button(
                            busy === "key-type" ? "Applying…" : "Apply",
                            "key-type-apply",
                            () =>
                                send(
                                    "key-type",
                                    () =>
                                        hooks.applyKeyType(account, choice).then(() => {
                                            picked = "";
                                            return { text: "The key type was changed.", bad: false };
                                        }),
                                    (note) => saySecurity(note.bad ? { text: `Not changed: ${note.text}`, bad: true } : note),
                                    securityAfter,
                                ),
                            primary === "key-type",
                            !!busy,
                        ), "security.keytype.apply"),
                    ),
                );
            }
            out.push(card);
        }

        if (recovery) {
            const card = spec(el("section", undefined, undefined, "recovery"), "security.recovery");
            card.append(el("h2", "Recovery"));
            const form = recoveryForm;
            if (form) {
                const wait = el("label", undefined, "field");
                const select = el("select", undefined, undefined, "recovery-wait");
                for (const days of WAITS) {
                    const option = el("option", `${days} ${days === 1 ? "day" : "days"}`);
                    option.value = String(days);
                    select.append(option);
                }
                select.value = String(form.waitDays);
                select.addEventListener("change", () => void (form.waitDays = Number(select.value)));
                wait.append(el("span", "Waiting time"), select);
                const save = () => {
                    if (!form.partner) return;
                    send(
                        "recovery",
                        () =>
                            hooks.setRecovery(account, form.partner, form.waitDays).then(() => {
                                recoveryForm = null;
                                return { text: "The recovery partner was set.", bad: false };
                            }),
                        (note) => saySecurity(note.bad ? { text: `Not set: ${note.text}`, bad: true } : note),
                        securityAfter,
                    );
                };
                card.append(
                    el("p", "A recovery partner can get this account back for you if you lose every passkey. They must wait the waiting time first, and you can cancel during it.", "note"),
                    field("Recovery partner", "recovery-partner-input", form.partner, (value) => void (form.partner = value), { clean: cleanName, enter: save }),
                    wait,
                    actions(
                        spec(button(busy === "recovery" ? "Saving…" : "Save recovery", "recovery-save", save, false, !!busy), "security.recovery.set"),
                        button(
                            "Cancel",
                            "recovery-form-cancel",
                            () => {
                                recoveryForm = null;
                                draw();
                            },
                            false,
                            !!busy,
                        ),
                    ),
                );
            } else if (!recovery.partner) {
                card.append(
                    el("p", "No recovery partner. If you lose every passkey, nobody can get this account back.", undefined, "recovery-none"),
                    actions(
                        spec(
                            button("Set a recovery partner", "recovery-set", () => {
                                recoveryForm = { partner: "", waitDays: recovery.waitDays };
                                draw();
                            }),
                            "security.recovery.set",
                        ),
                    ),
                );
            } else {
                card.append(
                    sentence(`@${recovery.partner} can get this account back for you after a waiting time of ${recovery.waitDays} ${recovery.waitDays === 1 ? "day" : "days"}. You can cancel a recovery during that time.`, undefined, "recovery-set-words"),
                );
                if (!running)
                    card.append(
                        spec(actions(
                            button(
                                "Change",
                                "recovery-change",
                                () => {
                                    recoveryForm = { partner: recovery.partner, waitDays: recovery.waitDays };
                                    draw();
                                },
                                false,
                                !!busy,
                            ),
                            button(busy === "recovery-remove" ? "Removing…" : "Remove", "recovery-remove", () => send("recovery-remove", () => hooks.setRecovery(account, "", recovery.waitDays).then(() => ({ text: "The recovery partner was removed.", bad: false })), saySecurity, securityAfter), false, !!busy),
                        ), "security.recovery.set"),
                    );
            }
            out.push(card);
        }

        if (state.activity) {
            const card = spec(el("section", undefined, undefined, "activity"), "security.activity");
            card.append(el("h2", "Recent activity"));
            if (!state.activity.length) card.append(el("p", "Nothing yet.", "empty", "activity-empty"));
            for (const entry of state.activity.slice(0, 5)) {
                const line = el("div", undefined, "row", "activity-row");
                const text = el("div");
                text.append(el("div", entry.what), el("small", dateWords(entry.at)));
                line.append(text);
                card.append(line);
            }
            out.push(card);
        }
        return out;
    };

    // ---------------------------------------------------------- Authority
    /** The teams as staged: the person's edits, or (none yet) what was read. */
    const staged = (state: Authority) => (draft ??= { manager: copyTeam(state.manager), owner: copyTeam(state.owner) });
    const dirty = (state: Authority) => !!draft && (teamKey(draft.manager) !== teamKey(state.manager) || teamKey(draft.owner) !== teamKey(state.owner));
    const problems = () => (draft ? (["manager", "owner"] as const).map((which) => teamProblem(TEAM_NAME[which], draft![which])).filter(Boolean) : []);
    const edit = (change: () => void) => {
        change();
        authorityNote = none;
        draw();
    };
    const addPerson = (which: Which, team: Team) => {
        const name = adding[which];
        if (!name) return;
        if (team.members.some((member) => member.kind === "person" && member.name === name)) {
            teamNote[which] = `@${name} is already a member.`;
            return draw();
        }
        teamNote[which] = "";
        run(
            hooks.accountExists(name).then(
                (exists) => {
                    if (exists) {
                        team.members.push({ kind: "person", name, weight: 1 });
                        adding[which] = "";
                        authorityNote = none;
                    } else teamNote[which] = `No account is named @${name}.`;
                    draw();
                },
                (e) => {
                    teamNote[which] = why(e);
                    draw();
                },
            ),
        );
    };
    const save = (state: Authority) => {
        const teams = draft;
        if (!teams || !dirty(state) || problems().length) return;
        send(
            "authority",
            () =>
                hooks.saveAuthority(shown(), { manager: copyTeam(teams.manager), owner: copyTeam(teams.owner) }).then((outcome) => {
                    draft = null;
                    return { text: outcome.applied ? "The changes were saved." : `Sent. The changes wait for the others who control @${shown()} to approve.`, bad: false };
                }),
            (note) => void (authorityNote = note.bad ? { text: `Not saved: ${note.text}`, bad: true } : note),
            readAuthority,
        );
    };
    const memberName = (member: Member) => {
        const name = el("div");
        if (member.kind === "person") name.append(accountName(member.name));
        else name.append(member.name, " ", el("span", "Key", "badge"));
        return name;
    };

    const drawTeam = (state: Authority, which: Which, words: string) => {
        const team = state.canEdit ? staged(state)[which] : state[which];
        const title = TEAM_NAME[which];
        const card = spec(el("section", undefined, undefined, `team-${which}`), `authority.${which}`);
        card.append(el("h2", title), el("p", words, "note"));
        const weights = state.canEdit ? advanced[which] || !uniform(team) : !uniform(team);

        for (const member of team.members) {
            const line = spec(el("div", undefined, "row", "member-row"), "authority.members");
            line.dataset.member = member.name;
            const text = el("div");
            text.append(memberName(member));
            if (weights && !state.canEdit) text.append(el("small", `Weight ${member.weight}`));
            line.append(text);
            if (state.canEdit) {
                const side = el("div", undefined, "side");
                if (weights)
                    side.append(
                        field(
                            `Weight of ${member.name}`,
                            "member-weight",
                            Number.isNaN(member.weight) ? "" : String(member.weight),
                            (value) => {
                                member.weight = value ? Number(value) : NaN;
                                typed.forEach((refresh) => refresh());
                            },
                            { clean: cleanNumber, numeric: true, hideLabel: true },
                        ),
                    );
                const removal = button(
                    "Remove",
                    "member-remove",
                    () =>
                        edit(() => {
                            team.members = team.members.filter((other) => other !== member);
                            // Never more approvals than the members left can give.
                            team.threshold = Math.max(1, Math.min(team.threshold, totalOf(team)));
                        }),
                    false,
                    team.members.length < 2 || !!busy,
                );
                removal.setAttribute("aria-label", `Remove ${member.name} from ${title}`);
                side.append(removal);
                line.append(side);
            }
            card.append(line);
        }

        const count = team.members.length;
        if (!state.canEdit) {
            card.append(el("p", weights ? `Weight needed to approve: ${team.threshold} of ${totalOf(team)}.` : `Approvals needed: ${team.threshold} of ${count}.`, undefined, "team-needed"));
            return card;
        }

        const add = spec(el("div", undefined, "add"), "authority.members.edit");
        add.append(
            field("Add person or key", "member-name", adding[which], (value) => void (adding[which] = value), { clean: cleanName, enter: () => addPerson(which, team) }),
            button("Add person", "member-add", () => addPerson(which, team), false, !!busy),
            spec(button(
                "Add a key of this device",
                "member-add-key",
                () =>
                    run(
                        hooks.newKey(shown()).then(
                            (member) => edit(() => team.members.push(member)),
                            (e) => {
                                teamNote[which] = why(e);
                                draw();
                            },
                        ),
                    ),
                false,
                !!busy,
            ), "authority.members.key"),
        );
        card.append(add);
        if (teamNote[which]) card.append(sentence(teamNote[which], "note bad", "team-note"));

        if (weights) {
            const total = el("span", undefined, "note", "team-total");
            const refresh = () => void (total.textContent = `of ${totalOf(team)} in all`);
            refresh();
            typed.push(refresh);
            const row = el("div", undefined, "needed");
            row.append(
                field(
                    "Weight needed to approve",
                    "team-threshold",
                    Number.isNaN(team.threshold) ? "" : String(team.threshold),
                    (value) => {
                        team.threshold = value ? Number(value) : NaN;
                        typed.forEach((one) => one());
                    },
                    { clean: cleanNumber, numeric: true },
                ),
                total,
            );
            card.append(row);
        } else {
            const row = spec(el("div", undefined, "needed", "team-stepper"), "authority.members.edit");
            const fewer = button("−", "needed-less", () => edit(() => void (team.threshold -= 1)), false, team.threshold <= 1 || !!busy);
            fewer.setAttribute("aria-label", `Fewer approvals for ${title}`);
            const more = button("+", "needed-more", () => edit(() => void (team.threshold += 1)), false, team.threshold >= count || !!busy);
            more.setAttribute("aria-label", `More approvals for ${title}`);
            const number = el("span", String(team.threshold), "number", "needed-number");
            number.setAttribute("aria-live", "polite");
            row.append(el("span", "Approvals needed"), fewer, number, more, el("span", `of ${count}`, "note", "needed-of"));
            card.append(row);
        }

        const toggle = button(weights ? "Count every member once" : "Advanced: give members different weights", "team-advanced", () =>
            edit(() => {
                if (weights) {
                    // Back to the simple team: every member counts once.
                    team.members.forEach((member) => void (member.weight = 1));
                    team.threshold = Math.max(1, Math.min(team.threshold || 1, team.members.length));
                }
                advanced[which] = !weights;
            }),
        );
        toggle.className = "inline";
        toggle.setAttribute("aria-expanded", String(weights));
        card.append(spec(toggle, "authority.weights"));
        if (weights) card.append(el("p", "Each member's approval counts for its weight. The change goes through when the weights of those who approved reach the weight needed.", "note", "team-weights-words"));

        const hand = button(which === "manager" ? "Change who manages" : "Hand over control", `hand-${which}`, () => {
            flow = { which, name: "", stage: "name", note: "" };
            draw();
        }, false, dirty(state) || !!busy);
        card.append(actions(spec(hand, `authority.handover.${which}`)));
        return card;
    };

    const drawFlow = (state: Authority, at: NonNullable<typeof flow>) => {
        const account = shown();
        const manager = at.which === "manager";
        const card = spec(el("section", undefined, "request", "flow"), `authority.handover.${at.which}`);
        const names = (team: Team) => team.members.map((member) => (member.kind === "person" ? `@${member.name}` : member.name)).join(", ");
        const leave = () => {
            flow = null;
            draw();
        };
        if (at.stage === "name") {
            const next = () => {
                if (!at.name) return;
                run(
                    hooks.accountExists(at.name).then(
                        (exists) => {
                            if (exists) Object.assign(at, { stage: "confirm", note: "" });
                            else at.note = `No account is named @${at.name}.`;
                            draw();
                        },
                        (e) => {
                            at.note = why(e);
                            draw();
                        },
                    ),
                );
            };
            card.append(
                sentence(manager ? `Change who manages @${account}` : `Hand over control of @${account}`, undefined, "flow-title", "h2"),
                el("p", manager ? "The manager allows the routine things this account does. One account takes the place of the Day to day team." : "The one in control decides who manages this account, who controls it and how it is recovered. One account takes the place of the Control team.", "note"),
                field(manager ? "New manager" : "New owner", "flow-name", at.name, (value) => void (at.name = value), { clean: cleanName, enter: next }),
            );
            if (at.note) card.append(sentence(at.note, "note bad", "flow-note"));
            card.append(actions(button("Continue", "flow-continue", next, true), button("Cancel", "flow-cancel", leave)));
            return card;
        }
        const sending = at.stage === "sending";
        card.append(
            sentence(manager ? `Make @${at.name} the manager of @${account}?` : `Hand over @${account} to @${at.name}?`, undefined, "flow-title", "h2"),
            sentence(
                manager
                    ? `@${at.name} will be able to do the day-to-day things as @${account}. ${names(state.manager)} will no longer be able to. Who controls @${account} does not change.`
                    : `@${at.name} will control @${account}: who manages it, who controls it and how it is recovered. ${names(state.owner)} will no longer control it and cannot take it back.`,
                undefined,
                "flow-consequence",
            ),
            el("p", "Your passkey is asked for when you confirm.", "note"),
        );
        if (at.note) card.append(noteOf({ text: at.note, bad: true }, "flow-note"));
        const confirm = () => {
            if (at.stage === "sending") return;
            at.stage = "sending";
            at.note = "";
            draw();
            run(
                hooks
                    .handOver(account, at.which, at.name)
                    .then(
                        (outcome) => {
                            flow = null;
                            draft = null;
                            const done = manager ? `@${at.name} now manages @${account}.` : `@${at.name} now controls @${account}.`;
                            authorityNote = { text: outcome.applied ? done : `Sent. It waits for the others who control @${account} to approve.`, bad: false };
                        },
                        (e) => void Object.assign(at, { stage: "confirm", note: `Not changed: ${why(e)}` }),
                    )
                    .then(() => Promise.all([readAuthority(), readProfile()])),
            );
        };
        card.append(
            actions(
                button(sending ? "Sending…" : at.note ? "Try again" : manager ? "Change manager" : "Hand over control", "flow-confirm", confirm, true, sending),
                button("Cancel", "flow-cancel", leave, false, sending),
            ),
        );
        return card;
    };

    const drawAuthority = (state: Authority) => {
        if (flow && state.canEdit) return [drawFlow(state, flow)];
        const account = shown();
        const out: HTMLElement[] = [];
        if (authorityNote.text) out.push(sentenceNote(authorityNote, "authority-note"));

        if (state.pending.length) {
            const card = spec(el("section", undefined, undefined, "pending"), "authority.pending");
            card.append(el("h2", "Waiting for approval"));
            for (const change of state.pending) {
                const line = el("div", undefined, "row", "pending-row");
                line.dataset.id = change.id;
                const text = el("div");
                const who = change.approved.length ? `Approved by ${change.approved.map((name) => `@${name}`).join(", ")}: ${change.approved.length} of ${change.needed} needed.` : `Nobody has approved yet: ${change.needed} needed.`;
                const small = sentence(`Asked by @${change.by} on ${dateWords(change.asked_at)}. ${who}`, "small");
                text.append(sentence(change.words, "what"), small);
                line.append(text);
                if (change.canApprove) {
                    const approve = button(busy === `approve ${change.id}` ? "Approving…" : "Approve", "pending-approve", () => send(`approve ${change.id}`, () => hooks.approve(account, change.id).then(() => ({ text: "You approved it.", bad: false })), (note) => void (authorityNote = note), () => Promise.all([readAuthority(), readProfile()]).then(() => undefined)), false, !!busy);
                    approve.setAttribute("aria-label", `Approve: ${change.words}`);
                    line.append(spec(approve, "authority.pending.approve"));
                }
                card.append(line);
            }
            out.push(card);
        }

        out.push(
            drawTeam(state, "manager", "The manager. Allows the routine things this account does."),
            drawTeam(state, "owner", "The owner. Asked when the manager says no, and the only one who can change either team or the recovery."),
        );

        if (state.canEdit) {
            const bar = spec(el("section", undefined, "save", "authority-save"), "authority.save");
            const words = el("p", undefined, undefined, "authority-problem");
            const saving = busy === "authority";
            const go = button(saving ? "Saving…" : "Save changes", "authority-save-button", () => save(state), true);
            const discard = button(
                "Discard",
                "authority-discard",
                () => {
                    draft = null;
                    advanced.manager = advanced.owner = false;
                    teamNote.manager = teamNote.owner = "";
                    authorityNote = none;
                    draw();
                },
                false,
            );
            const refresh = () => {
                const wrong = problems();
                const changed = dirty(state);
                words.textContent = wrong[0] ?? (changed ? "You have changes that are not saved. Your passkey is asked for when you save." : "Nothing to save.");
                words.className = wrong.length ? "bad" : "note";
                go.disabled = saving || !changed || wrong.length > 0;
                discard.hidden = !changed || saving;
            };
            refresh();
            typed.push(refresh);
            bar.append(words, actions(go, discard));
            out.push(bar);
        }
        return out;
    };
    const sentenceNote = (note: Note, testid: string) => {
        const made = sentence(note.text, note.bad ? "note bad" : "notice", testid);
        made.setAttribute("role", "status");
        return made;
    };

    // ------------------------------------------------------------ Program
    const drawProgram = () => {
        const out: HTMLElement[] = [];
        const card = el("section", undefined, undefined, "program");
        card.append(el("h2", "Program"));
        const user = shown();
        // An account that is known to run none is given its first; any other has its program replaced.
        const first = program.known && !program.runs;

        if (step.at === "idle" || step.at === "choosing") {
            if (program.known) {
                const status = spec(el("p", undefined, undefined, "program-status"), "program.status");
                status.append(
                    accountName(user),
                    program.runs ? " runs a program" : " runs no program.",
                    ...(program.runs ? [program.since ? `, since ${dateWords(program.since)}.` : "."] : []),
                );
                card.append(status);
            }
            card.append(el("p", `A program makes an account an app: it answers when the account is called. ${first ? "Adding one" : "Replacing it"} takes effect at once.`, "note"));
            if (step.at === "idle" && step.notice) {
                const notice = el("p", step.notice, "notice", "program-notice");
                notice.setAttribute("role", "status");
                card.append(notice);
            }
            if (chooser) card.append(actions(spec(button(step.at === "choosing" ? "Choosing…" : first ? "Add a program" : "Replace program", "program-replace", choose, true, step.at === "choosing"), "program.replace")));
            else if (chooser === false) card.append(el("p", first ? ELSEWHERE.add : ELSEWHERE.replace, "note", "program-elsewhere"));
        } else if (step.at === "refused") {
            const { chosen } = step;
            const refusal = refusalWords(chosen.problem);
            card.append(el("p", chosen.name, "file", "program-file"), el("p", refusal.words, "bad", "program-problem"));
            card.append(actions(button("Choose another file", "program-choose-again", choose, true), button("Cancel", "program-cancel", cancel)), facts([...factsOf(chosen), ...(refusal.inside ? ([["What the check said", refusal.inside]] as [string, string][]) : [])]));
        } else {
            const { chosen } = step;
            const sending = step.at === "sending";
            const ask = el("p", undefined, undefined, "program-confirm");
            ask.append(...(first ? [`Add ${chosen.name} as the program of `, accountName(user), "?"] : ["Replace the program of ", accountName(user), ` with ${chosen.name}?`]));
            card.append(ask);
            // What the network said of what a program is made of is not a person's to read: it is in Details.
            const failure = step.at === "failed" ? failureWords(step.reason) : null;
            card.append(
                failure
                    ? el("p", `${first ? "Not added" : "Not replaced"}: ${failure.words}`, "bad", "program-failed")
                    : el("p", `The file was checked on this device and is a program.${first ? "" : " The one that runs now stops being used."}`, "note", "program-checked"),
            );
            card.append(
                actions(
                    button(sending ? (first ? "Adding…" : "Replacing…") : step.at === "failed" ? "Try again" : first ? "Add program" : "Replace program", "program-confirm-replace", () => replace(chosen), true, sending),
                    button("Cancel", "program-cancel", cancel, false, sending),
                ),
                facts([...factsOf(chosen), ...(failure?.inside ? ([["What the network said", failure.inside]] as [string, string][]) : [])]),
            );
        }
        out.push(card);

        const list = spec(el("section", undefined, undefined, "trusted"), "program.trusted");
        list.append(el("h2", "Trusted apps"), el("p", "These apps replace the program without asking you each time.", "note"));
        if (!trusted.length) list.append(el("p", "No app is trusted.", "empty", "trusted-empty"));
        for (const row of trusted) {
            const line = el("div", undefined, "row", "trusted-row");
            line.dataset.app = row.app;
            const text = el("div");
            const name = el("div");
            name.append(accountName(row.app));
            const since = el("small");
            since.append(...(row.account !== user ? ["for ", accountName(row.account), ", "] : []), `since ${dateWords(row.since)}`);
            text.append(name, since);
            const removal = button("Remove", "trusted-remove", () => remove(row), false, removing.has(`${row.account}/${row.app}`));
            removal.setAttribute("aria-label", `Remove ${row.app} from the trusted apps`);
            line.append(text, removal);
            list.append(line);
        }
        if (trustNote) list.append(el("p", trustNote, "note bad", "trusted-note"));
        out.push(list);
        return out;
    };
    const factsOf = (chosen: Chosen): [string, string][] => [
        ["File", chosen.name],
        ["Size", `${sizeWords(chosen.size)} (${chosen.size} bytes)`],
        ...(chosen.code_hash ? ([["Fingerprint (SHA-256)", fingerprintWords(chosen.code_hash)]] as [string, string][]) : []),
    ];

    const drawTab = (): HTMLElement[] => {
        if (tab === "program") return drawProgram();
        if (tab === "security") return security ? drawSecurity(security) : [];
        if (tab === "authority") return authority ? drawAuthority(authority) : [];
        return drawProfile();
    };

    const draw = () => {
        // What the person is typing in stays theirs: the same field has the focus after the drawing.
        const active = doc.activeElement as HTMLElement | null;
        const focused = active && root.contains(active) && active.dataset.testid ? { testid: active.dataset.testid, at: [...root.querySelectorAll(`[data-testid="${active.dataset.testid}"]`)].indexOf(active) } : null;
        typed = [];

        const path = spec(el("nav", undefined, "path", "path"), "page.session");
        path.setAttribute("aria-label", "Where you are");
        // (In the dock the bar says the app and the account: the frame holds the app's content only.)
        path.dataset.dockHide = "";
        const crumbs = [network, "Accounts", ...(shown() ? [shown()] : [])].filter(Boolean);
        crumbs.forEach((crumb, at) => path.append(...(at ? [el("span", "/", "sep")] : []), el("span", crumb, at === crumbs.length - 1 ? "here" : undefined)));
        const parts: HTMLElement[] = [path];
        if (session.notice) {
            const banner = el("div", session.notice, "banner", "banner");
            banner.setAttribute("role", "status");
            parts.push(banner);
        }

        if (!session.ready) parts.push(el("p", "Connecting", "empty", "connecting"));
        else if (!session.user) {
            const card = el("section", undefined, undefined, "signed-out");
            card.append(el("h2", "Accounts"), el("p", "Sign in to see your account."));
            card.append(actions(link("Sign in", hooks.links.signIn(), "sign-in")));
            parts.push(card);
        } else if (requests.length) {
            // A request waits: it is the one thing on the page until it is answered.
            parts.push(drawRequest(requests.find((r) => r.id === front) ?? requests[0], requests.length));
        } else {
            // A tab the hooks have nothing for is not there: the address may have named it.
            if ((tab === "security" && security === null) || (tab === "authority" && authority === null)) tab = "profile";
            if (shown() !== session.user) {
                const back = spec(el("div", undefined, "back", "viewing"), "page.viewing");
                back.append(sentence(`You are signed in as @${session.user}.`, "note"), button(`Back to ${session.user}`, "back", () => show("", "profile")));
                parts.push(back);
            }
            const strip = el("div", undefined, "tabs");
            strip.setAttribute("role", "tablist");
            for (const name of tabs()) {
                const one = button(TAB_NAME[name], `tab-${name}`, () => openTab(name));
                one.setAttribute("role", "tab");
                one.setAttribute("aria-selected", String(name === tab));
                strip.append(one);
            }
            const panel = el("div", undefined, "panel", "panel");
            panel.setAttribute("role", "tabpanel");
            panel.setAttribute("aria-label", TAB_NAME[tab]);
            panel.append(...drawTab());
            parts.push(strip, panel);
        }
        root.replaceChildren(...parts);
        if (focused) root.querySelectorAll<HTMLElement>(`[data-testid="${focused.testid}"]`)[focused.at]?.focus();
    };

    // ------------------------------------------------------------ wiring
    // Subscribe first, then read.
    const reads: Record<string, () => Promise<void>> = { requests: readRequests, trusted: readTrusted, program: readProgram, profile: readProfile, security: readSecurity, authority: readAuthority };
    const stops = [
        hooks.onChange((what) => run(reads[what]())),
        hooks.onPresent((request) => {
            front = request;
            run(readRequests());
        }),
        hooks.onSession((next) => {
            const other = next.user !== session.user || next.ready !== session.ready;
            session = next;
            if (other) {
                // Another account: nothing read, chosen or half answered is this one's.
                viewing = "";
                forget();
                requests = [];
                trusted = [];
                front = "";
                alwaysTrust = false;
                requestNote = trustNote = "";
            }
            draw();
            if (other && next.ready) readAll();
        }),
    ];
    run(
        hooks.network().then((name) => {
            network = name;
            draw();
        }),
    );
    // Asked once: whether the person can be asked for a file here. No answer is no.
    run(
        hooks.chooserOffered().then(
            (offered) => offered,
            () => false,
        ).then((offered) => {
            chooser = offered;
            draw();
        }),
    );
    draw();
    if (session.ready) readAll();

    return { idle, show, stop: () => stops.forEach((stop) => stop()) };
};
