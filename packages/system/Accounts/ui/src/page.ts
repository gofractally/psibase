// THE ACCOUNTS PAGE: psinet / Accounts / <username> / tabs.
//
// A view of its hooks (hooks.ts) and of nothing else: `mount` draws what
// they answer and tells them what the person did. The same code is the live
// page, the mock and what the unit tests press.
//
// THE TABS: Profile (a placeholder), Security and Authority (each says
// which app manages it today, as a link) and Program (real).
//
// PROGRAM, one step at a time, one primary action in each:
//   idle      whether the account runs a program (said only where known);  [Replace program]
//   choosing  the host's chooser is open
//   refused   the chosen file is no program: the check's own words;        [Choose another file]
//   confirm   the file is ready: its name; size and fingerprint in Details; [Replace program]  Cancel
//   sending   …
//   failed    why, in the words that came back;                            [Try again]  Cancel
// and back to idle with "The program was replaced."
//
// ANOTHER APP'S REQUEST takes the place of the tabs while one waits: the
// plugin's question as it is, "Always trust <app> for this", Allow / Don't
// allow. Then the next one, then the tabs again. The apps always trusted
// are listed under Program, each with Remove.
//
// Words: a person reads "program", "file", "fingerprint". What the program
// is made of is said only inside Details, and in a refusal's own words.
import { type AccountsHooks, type Asking, type Chosen, type ProgramState, type Session, type TrustedApp, why } from "./hooks";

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
const dateWords = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });

export type Mounted = {
    /** Everything the page started has come to rest. */
    idle(): Promise<void>;
    stop(): void;
};

export const mount = (root: HTMLElement, hooks: AccountsHooks, first: Tab = "profile"): Mounted => {
    const doc = root.ownerDocument;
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

    // ---------------------------------------------------------- the state
    let session: Session = hooks.session();
    let network = "";
    let tab: Tab = first;
    let program: ProgramState = { known: false };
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
    const readProgram = async () => {
        program = session.user ? await hooks.program(session.user) : { known: false };
        draw();
    };
    const readRequests = async () => {
        requests = session.user ? await hooks.requests() : [];
        draw();
    };
    const readTrusted = async () => {
        trusted = session.user ? await hooks.trusted() : [];
        draw();
    };
    const readAll = () => [readProgram, readRequests, readTrusted].forEach((read) => run(read()));

    // ----------------------------------------------------- what is pressed
    const choose = () => {
        if (step.at === "choosing" || step.at === "sending") return;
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
        if (step.at === "sending" || chosen.problem || !session.user) return;
        step = { at: "sending", chosen };
        draw();
        run(
            hooks
                .replaceProgram(session.user, chosen)
                .then(
                    () => void (step = { at: "idle", notice: "The program was replaced." }),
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
    const drawRequest = (request: Asking, waiting: number) => {
        const sheet = el("section", undefined, "request", "request");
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

        const actions = el("div", undefined, "actions");
        actions.append(
            button("Allow", "request-allow", () => answer(request, true), true, answering),
            button("Don't allow", "request-decline", () => answer(request, false), false, answering),
        );
        sheet.append(actions);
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

    const drawProgram = () => {
        const out: HTMLElement[] = [];
        const card = el("section", undefined, undefined, "program");
        card.append(el("h2", "Program"));
        const user = session.user;

        if (step.at === "idle" || step.at === "choosing") {
            if (program.known) {
                const status = el("p", undefined, undefined, "program-status");
                status.append(
                    accountName(user),
                    program.runs ? " runs a program" : " runs no program.",
                    ...(program.runs ? [program.since ? `, since ${dateWords(program.since)}.` : "."] : []),
                );
                card.append(status);
            }
            card.append(el("p", "A program makes an account an app: it answers when the account is called. Replacing it takes effect at once.", "note"));
            if (step.at === "idle" && step.notice) {
                const notice = el("p", step.notice, "notice", "program-notice");
                notice.setAttribute("role", "status");
                card.append(notice);
            }
            const actions = el("div", undefined, "actions");
            actions.append(button(step.at === "choosing" ? "Choosing…" : "Replace program", "program-replace", choose, true, step.at === "choosing"));
            card.append(actions);
        } else if (step.at === "refused") {
            const { chosen } = step;
            card.append(el("p", chosen.name, "file", "program-file"), el("p", chosen.problem, "bad", "program-problem"));
            const actions = el("div", undefined, "actions");
            actions.append(button("Choose another file", "program-choose-again", choose, true), button("Cancel", "program-cancel", cancel));
            card.append(actions, facts(factsOf(chosen)));
        } else {
            const { chosen } = step;
            const sending = step.at === "sending";
            const ask = el("p", undefined, undefined, "program-confirm");
            ask.append("Replace the program of ", accountName(user), ` with ${chosen.name}?`);
            card.append(ask);
            card.append(
                step.at === "failed"
                    ? el("p", `Not replaced: ${step.reason}`, "bad", "program-failed")
                    : el("p", "The file was checked on this device and is a program. The one that runs now stops being used.", "note", "program-checked"),
            );
            const actions = el("div", undefined, "actions");
            actions.append(
                button(sending ? "Replacing…" : step.at === "failed" ? "Try again" : "Replace program", "program-confirm-replace", () => replace(chosen), true, sending),
                button("Cancel", "program-cancel", cancel, false, sending),
            );
            card.append(actions, facts(factsOf(chosen)));
        }
        out.push(card);

        const list = el("section", undefined, undefined, "trusted");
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

    const managedElsewhere = (testid: string, title: string, words: string, app: string, href: string) => {
        const card = el("section", undefined, undefined, testid);
        card.append(el("h2", title), el("p", words));
        const actions = el("div", undefined, "actions");
        actions.append(link(`Open ${app}`, href, `${testid}-link`));
        card.append(actions);
        return [card];
    };

    const drawTab = (): HTMLElement[] => {
        if (tab === "program") return drawProgram();
        if (tab === "security")
            return managedElsewhere("security", "Security", "How you sign in, your keys and recovery are managed in the Account app today.", "Account", hooks.links.security());
        if (tab === "authority")
            return managedElsewhere("authority", "Authority", "Who may act for this account, and how many must agree, is managed in the Shared account app today.", "Shared account", hooks.links.authority());
        const card = el("section", undefined, undefined, "profile");
        card.append(el("h2", "Profile"));
        const name = el("p", undefined, "big", "profile-name");
        name.append(accountName(session.user));
        card.append(name, el("p", "More to come.", "note"));
        return [card];
    };

    const draw = () => {
        const path = el("nav", undefined, "path", "path");
        path.setAttribute("aria-label", "Where you are");
        // (In the dock the bar says the app and the account: the frame holds the app's content only.)
        path.dataset.dockHide = "";
        const crumbs = [network, "Accounts", ...(session.user ? [session.user] : [])].filter(Boolean);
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
            const actions = el("div", undefined, "actions");
            actions.append(link("Sign in", hooks.links.signIn(), "sign-in"));
            card.append(actions);
            parts.push(card);
        } else if (requests.length) {
            // A request waits: it is the one thing on the page until it is answered.
            parts.push(drawRequest(requests.find((r) => r.id === front) ?? requests[0], requests.length));
        } else {
            const tabs = el("div", undefined, "tabs");
            tabs.setAttribute("role", "tablist");
            for (const name of TABS) {
                const one = button(TAB_NAME[name], `tab-${name}`, () => {
                    tab = name;
                    // The address names the tab, so that it can be linked and comes back on a reload.
                    doc.defaultView?.history.replaceState(null, "", `#${name}`);
                    draw();
                    root.querySelector<HTMLElement>(`[data-testid="tab-${name}"]`)?.focus();
                });
                one.setAttribute("role", "tab");
                one.setAttribute("aria-selected", String(name === tab));
                tabs.append(one);
            }
            const panel = el("div", undefined, "panel", "panel");
            panel.setAttribute("role", "tabpanel");
            panel.setAttribute("aria-label", TAB_NAME[tab]);
            panel.append(...drawTab());
            parts.push(tabs, panel);
        }
        root.replaceChildren(...parts);
    };

    // ------------------------------------------------------------ wiring
    // Subscribe first, then read.
    const stops = [
        hooks.onChange((what) => run(what === "requests" ? readRequests() : what === "trusted" ? readTrusted() : readProgram())),
        hooks.onPresent((request) => {
            front = request;
            run(readRequests());
        }),
        hooks.onSession((next) => {
            const other = next.user !== session.user || next.ready !== session.ready;
            session = next;
            if (other) {
                // Another account: nothing read, chosen or half answered is this one's.
                step = { at: "idle", notice: "" };
                program = { known: false };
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
    draw();
    if (session.ready) readAll();

    return { idle, stop: () => stops.forEach((stop) => stop()) };
};
