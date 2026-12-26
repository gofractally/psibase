// THE ACCOUNTS PAGE: psinet / Accounts / <username> / tabs.
//
// A view of its hooks (hooks.ts) and of nothing else: `mount` draws what
// they answer and tells them what the person did. The same code is the live
// page, the mock and what the unit tests press.
//
// ONE WAY: the page WATCHES what it shows (each watch hands it every answer,
// now and whenever what it selects changes) and SENDS what the person did.
// It reads nothing, and nothing it does changes what is shown: the list a
// request leaves, the trust a row leaves, the owner that changed are drawn
// when a watch says so. An answer that says changes do not arrive by
// themselves has the page say "Not live"; one that could not be read says
// why, and what was shown stays.
//
// WHAT ACCOUNTS DOES ITSELF IS SMALL, and the page shows that: it says who
// an account is, who its OWNER and its MANAGER are, changes either, and
// sends the person to the page that owns the rest.
//
// THE TABS:
//   Profile          who the account is, and the accounts it owns or manages
//   Security         the Owner card and the Manager card. Each ALWAYS shows its
//                    own holder, the same way:
//                    - an individual account: the person's card, and Change;
//                    - an auth service: its card (icon, name, who publishes
//                      it, the one line it reports of this account for this
//                      slot), Change, and below it that service's OWN control
//                      panel for this account and this slot, in a frame that
//                      looks like a small window: its title bar carries the
//                      service's icon and name and nothing else, and one icon
//                      button that opens the service's full page. Keys,
//                      recovery, people and approvals are in the panel, never
//                      drawn by this page. A service the producers do not
//                      stand behind, or one with no panel, is not embedded:
//                      its card, a badge, and a way to its page.
//   Services         the service the account runs, as its App Store listing
//                    showing the whole package; versions, upgrades and
//                    publishing are in the App Store. And the apps the person
//                    always trusts to update a service of theirs.
// WHAT THE HOOKS CANNOT SAY IS NOT ON THE PAGE: a part they leave out is
// left out, and a tab they answer `null` for is not among the tabs. Nothing
// is disabled for want of support or promised.
//
// ONE PRIMARY ACTION at a time: each tab has at most one, and changing the
// owner or the manager (choose, then confirm) takes the tab's place while
// it is open.
//
// THE PANEL'S FRAME (ui/SPEC.md, `slot.panel` and the rows under it): its
// address comes from the hooks, never from this page's address; it is
// sandboxed (scripts and its own origin: no top navigation, no pop-ups) and
// is given no credential permission; the ONE thing this page takes from it
// is a height, a number, clamped. It asks Home's frame for the person and
// for signing, as any app page does: this page neither relays nor sees that.
//
// ANOTHER APP'S REQUEST takes the place of the tabs while one waits: the
// plugin's question as it is, "Always trust <app> for this", Allow / Don't
// allow. Then the next one, then the tabs again. A request about an
// account's PAGES (to publish them, to take them down) is drawn the same
// way, with the plugin's one line under the question; the box is there only
// where the plugin has words for it (taking pages down is asked every time).
//
// NO SENTENCE EXPLAINS THE INTERFACE OR THE MODEL: a card, a frame, a badge
// and a button say what they are by their shape and their label. The words
// that stay are facts about this account, and the one warning a person needs
// before the owner is changed.
//
// Words: a person reads "owner", "manager", "service", "app", "key".
// What a thing is made of is said only inside Details.
import {
    type Access,
    type AccountsHooks,
    type Asking,
    type AskingPages,
    type AuthService,
    type Choice,
    type Holder,
    type Live,
    type Person,
    type Profile,
    type Related,
    type ServiceState,
    type Session,
    type Slot,
    type Slots,
    type Stop,
    type TrustedApp,
    type TrustedPages,
    why,
} from "./hooks";
import { fingerprintWords } from "../../../../shared-ui/lib/fingerprint.ts";

export const TABS = ["profile", "security", "services"] as const;
export type Tab = (typeof TABS)[number];
const TAB_NAME: Record<Tab, string> = { profile: "Profile", security: "Security", services: "Services" };

/** A size for a person: "512 bytes", "47.1 KB", "2.4 MB". */
export const sizeWords = (bytes: number): string =>
    bytes < 1024 ? `${bytes} ${bytes === 1 ? "byte" : "bytes"}` : bytes < 1024 * 1024 ? `${(bytes / 1024).toFixed(1)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`;
/** A fingerprint as it is read aloud and compared: in fours. The pages' one function for it (packages/shared-ui/lib/fingerprint.ts). */
export { fingerprintWords };
/** A name as the network writes one, whatever was typed: small letters, digits and hyphens. */
export const cleanName = (typed: string): string =>
    typed
        .toLowerCase()
        .replace(/_/g, "-")
        .replace(/[^a-z0-9-]/g, "")
        // A name begins with a letter.
        .replace(/^[^a-z]+/, "")
        .slice(0, 24);

/** Where the person cannot be given the App Store's page for it: the one sentence in its place. */
export const ELSEWHERE = "Replacing the program is done from the terminal for now.";

export const SLOT_NAME: Record<Slot, string> = { owner: "Owner", manager: "Manager" };
/** The height of a panel's frame: what it asks for, never less or more than these. */
export const PANEL_HEIGHT = { least: 120, most: 1200, first: 320 } as const;
export const panelHeight = (asked: unknown): number | null =>
    typeof asked === "number" && Number.isFinite(asked) ? Math.round(Math.min(PANEL_HEIGHT.most, Math.max(PANEL_HEIGHT.least, asked))) : null;
/** What a panel's frame may do: run, as its own site. Not: move the page above it, open windows, submit forms elsewhere. */
export const PANEL_SANDBOX = "allow-scripts allow-same-origin";
/** What it is given of the device: nothing, and never the passkey. */
export const PANEL_ALLOW = "publickey-credentials-get 'none'; publickey-credentials-create 'none'; camera 'none'; microphone 'none'; geolocation 'none'";

const ACCESS_WORDS: Record<Access, string> = {
    self: "Signed in",
    passkey: "Your passkey",
    "owner-manager": "Owner · Manager",
    owner: "Owner",
    manager: "Manager",
    "owner-team": "One of its owners",
    "manager-team": "One of its managers",
    none: "View only",
};
const RELATION_WORDS: Record<Related["relation"], string> = {
    "owner-manager": "Owns and manages it",
    owner: "Owns it",
    manager: "Manages it",
    "owner-team": "One of its owners",
    "manager-team": "One of its managers",
};

const dateWords = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });

export type Mounted = {
    /** Everything the page started has come to rest. */
    idle(): Promise<void>;
    /** Shows an account ("": the signed-in one) and a tab, as the address names them. */
    show(account: string, tab: Tab): void;
    stop(): void;
};

/** Changing a slot: choose who or what, then confirm. */
type Flow = {
    slot: Slot;
    stage: "choose" | "confirm" | "sending";
    /** The services offered; undefined: not said yet. */
    offered?: AuthService[];
    /** The name was sent to be looked up, and Continue waits for the answer. */
    looking?: boolean;
    /** Those the producers do not stand behind are shown too. */
    all: boolean;
    /** What is picked: a service's account, "@" for another account, "": nothing yet. */
    pick: string;
    name: string;
    /** The account named, once it was found. */
    person?: Person;
    note: string;
};

/** The address the page writes for a place of its own (place.ts `placeAddress`). `account`: the one shown; `own`: it is the signed-in one. */
export type WriteAddress = (place: { account: string; own: boolean; tab: Tab }) => string;
/** After `#`, the signed-in account left out: a page that has no paths of its own (the mock). */
export const byFragment: WriteAddress = (place) => `#${place.account && !place.own ? `${place.account}/` : ""}${place.tab}`;

export const mount = (root: HTMLElement, hooks: AccountsHooks, first: Tab = "profile", firstAccount = "", write: WriteAddress = byFragment): Mounted => {
    const doc = root.ownerDocument;
    const view = doc.defaultView;
    // ---------------------------------------------------------- the state
    let session: Session = hooks.session();
    let network = "";
    let tab: Tab = first;
    /** The account shown, where it is not the signed-in one; "": that one. */
    let viewing = firstAccount;
    const shown = () => (viewing && viewing !== session.user ? viewing : session.user);

    // What the watches said last. `undefined`: nothing yet; `null`: the hooks cannot say (no such tab).
    let profile: Profile | undefined;
    let slots: Slots | null | undefined;
    let services: ServiceState = { known: false };
    let requests: Asking[] = [];
    let trusted: TrustedApp[] = [];
    // The same two about an account's pages: lists of their own, as the plugin's rows are.
    let pageRequests: AskingPages[] = [];
    let trustedPages: TrustedPages[] = [];
    /** A request that waits, whichever it is about. */
    type Waiting = { about: "program"; request: Asking } | { about: "pages"; request: AskingPages };
    /** Every request that waits, the oldest first. */
    const waiting = (): Waiting[] =>
        [...requests.map((request): Waiting => ({ about: "program", request })), ...pageRequests.map((request): Waiting => ({ about: "pages", request }))].sort(
            (a, b) => a.request.askedAt - b.request.askedAt || (a.request.id < b.request.id ? -1 : a.request.id > b.request.id ? 1 : 0),
        );
    /** A trust to publish, among the rows that are being removed: never the key of a trust with the program (three parts, and no name has a "/"). */
    const pagesKey = (row: TrustedPages) => `${row.account}/${row.app}/${row.kind}`;
    /** The request the client asked to be shown first; "": the oldest. */
    let front = "";
    let alwaysTrust = false;
    let answering = false;
    let requestNote = "";
    let trustNote = "";
    let pagesTrustNote = "";
    const removing = new Set<string>();
    /** The requests whose answer was taken: no longer the person's to press, and on the page until the watch says they are gone. */
    const answered = new Set<string>();
    /** What each watch said last beside its data, by what it watches ("requests", "profile", …). */
    type Kind = "profile" | "slots" | "services" | "requests" | "trusted" | "pageRequests" | "trustedPages";
    const told = new Map<Kind, { pending: boolean; followed: boolean; error: string }>();
    /** The open watches: of the signed-in person, of the account shown, and of a change being made. */
    let userStops: Stop[] = [];
    let accountStops: Stop[] = [];
    let flowStop: Stop | undefined;
    let personStop: Stop | undefined;

    type Note = { text: string; bad: boolean };
    const none: Note = { text: "", bad: false };
    /** What is being sent now ("": nothing): one thing at a time on a tab. */
    let busy = "";

    // Profile.
    let about: { displayName: string; bio: string } | null = null;
    let profileNote = none;
    // Security.
    let slotsNote = none;
    let flow: Flow | null = null;
    /**
     * Whether a slot's card is open, as the person left it while the page is open; undefined: not touched, and then
     * as the width has it: both closed on a narrow screen; on a wide one the manager's open (what a person uses)
     * and the owner's closed.
     */
    const opened: Partial<Record<Slot, boolean>> = {};
    /** The height each panel asked for, by its address: kept over a drawing. */
    const heights = new Map<string, number>();
    /** The panels that are on the page now. */
    let frames: { frame: HTMLIFrameElement; address: string; origin: string }[] = [];
    const narrow = () => !!view?.matchMedia?.("(max-width: 700px)").matches;
    const isOpen = (slot: Slot) => opened[slot] ?? (!narrow() && slot === "manager");

    /** The change being made is over: nothing is watched for it any more. */
    const closeFlow = () => {
        flowStop?.();
        personStop?.();
        flowStop = personStop = undefined;
        flow = null;
    };
    /** Nothing staged, typed or half done is another account's. */
    const forget = () => {
        profile = slots = undefined;
        services = { known: false };
        busy = "";
        about = null;
        closeFlow();
        delete opened.owner;
        delete opened.manager;
        profileNote = slotsNote = none;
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

    // ---------------------------------------------------------- watching
    // An item is what its watch says NOW: its data is kept and drawn; what it says of itself (pending, followed,
    // an error) is kept beside it. An item for an account that is no longer the one shown is dropped.
    const take =
        <T>(kind: Kind, keep: (data: T) => void, still: () => boolean = () => true) =>
        (item: Live<T>) => {
            if (!still()) return;
            told.set(kind, { pending: item.pending, followed: item.followed, error: item.error ?? "" });
            if (item.data !== undefined) keep(item.data);
            draw();
        };
    const stopAll = (stops: Stop[]) => stops.forEach((stop) => stop());
    /** The signed-in person's: the requests that wait, and the apps that are trusted. */
    const watchUser = () => {
        stopAll(userStops);
        userStops = [];
        told.delete("requests");
        told.delete("trusted");
        told.delete("pageRequests");
        told.delete("trustedPages");
        if (!session.ready || !session.user) return;
        const user = session.user;
        const still = () => user === session.user;
        // (A request whose answer was taken and that is in NEITHER list any more: gone. One list's answer says
        // nothing of a request of the other.)
        const settleAnswered = () => {
            for (const id of [...answered]) if (!requests.some((row) => row.id === id) && !pageRequests.some((row) => row.id === id)) answered.delete(id);
        };
        // (A row that was being removed and is in neither list any more: done.)
        const settleRemoving = () => {
            for (const key of [...removing]) if (!trusted.some((row) => `${row.account}/${row.app}` === key) && !trustedPages.some((row) => pagesKey(row) === key)) removing.delete(key);
        };
        userStops = [
            hooks.watchRequests(
                take<Asking[]>(
                    "requests",
                    (rows) => {
                        requests = rows;
                        settleAnswered();
                    },
                    still,
                ),
            ),
            hooks.watchTrusted(
                take<TrustedApp[]>(
                    "trusted",
                    (rows) => {
                        trusted = rows;
                        settleRemoving();
                    },
                    still,
                ),
            ),
            hooks.watchPageRequests(
                take<AskingPages[]>(
                    "pageRequests",
                    (rows) => {
                        pageRequests = rows;
                        settleAnswered();
                    },
                    still,
                ),
            ),
            hooks.watchTrustedPages(
                take<TrustedPages[]>(
                    "trustedPages",
                    (rows) => {
                        trustedPages = rows;
                        settleRemoving();
                    },
                    still,
                ),
            ),
        ];
    };
    /** The account shown: who it is, its owner and manager, the service it runs. */
    const watchAccount = () => {
        stopAll(accountStops);
        accountStops = [];
        told.delete("profile");
        told.delete("slots");
        told.delete("services");
        const account = shown();
        if (!session.ready || !account) return;
        const still = () => account === shown();
        accountStops = [
            hooks.watchProfile(account, take<Profile>("profile", (answer) => void (profile = answer), still)),
            hooks.watchSlots(account, take<Slots | null>("slots", (answer) => void (slots = answer), still)),
            hooks.watchServices(account, take<ServiceState>("services", (answer) => void (services = answer), still)),
        ];
    };

    /** The tabs there are: one whose hooks cannot say anything is not among them. */
    const tabs = (): Tab[] => TABS.filter((name) => (name === "security" ? !!slots : true));
    const address = () => view?.history.replaceState(null, "", write({ account: shown(), own: shown() === session.user, tab }));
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
        if (other) watchAccount();
    };

    /** One sending at a time: `work`, then what it says. (What it changed is drawn when a watch says so.) */
    const send = (name: string, work: () => Promise<Note | void>, say: (note: Note) => void) => {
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
                    draw();
                }),
        );
    };

    // ----------------------------------------------------- what is pressed
    const answer = (request: Asking | AskingPages, allow: boolean) => {
        if (answering) return;
        answering = true;
        requestNote = "";
        draw();
        run(
            hooks
                // "Always" is a way of allowing: a refusal is never kept as a trust. And it is said only of a request
                // that has words for it: a box ticked for another request is not this one's.
                .answerRequest(request.id, allow, allow && alwaysTrust && request.always !== "")
                .then(
                    () => {
                        alwaysTrust = false;
                        if (front === request.id) front = "";
                        // TAKEN. The request is not taken off the page here: the watch says when it is gone.
                        if (requests.some((row) => row.id === request.id) || pageRequests.some((row) => row.id === request.id)) answered.add(request.id);
                    },
                    (e) => void (requestNote = why(e)),
                )
                .then(() => {
                    answering = false;
                    draw();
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
                // TAKEN: the row stays, not to be pressed again, until the watch says it is gone.
                .then(
                    () => void (trusted.some((one) => `${one.account}/${one.app}` === key) || removing.delete(key)),
                    (e) => {
                        removing.delete(key);
                        trustNote = why(e);
                    },
                )
                .then(draw),
        );
    };
    const removePages = (row: TrustedPages) => {
        const key = pagesKey(row);
        if (removing.has(key)) return;
        removing.add(key);
        pagesTrustNote = "";
        draw();
        run(
            hooks
                // (The row's own kind is handed back: the page knows no kind by number.)
                .distrustEntry(row.account, row.app, row.kind)
                .then(
                    () => void (trustedPages.some((one) => pagesKey(one) === key) || removing.delete(key)),
                    (e) => {
                        removing.delete(key);
                        pagesTrustNote = why(e);
                    },
                )
                .then(draw),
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
    const field = (label: string, testid: string, value: string, keep: (value: string) => void, options: { clean?: (typed: string) => string; enter?: () => void; long?: boolean } = {}) => {
        const wrap = el("label", undefined, "field");
        const input = el(options.long ? "textarea" : "input", undefined, undefined, testid) as HTMLInputElement | HTMLTextAreaElement;
        input.value = value;
        wrap.append(el("span", label));
        if (input instanceof doc.defaultView!.HTMLInputElement) {
            input.type = "text";
            input.autocomplete = "off";
            input.spellcheck = false;
            if (options.clean) input.setAttribute("autocapitalize", "none");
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
    const drawRequest = ({ about, request }: Waiting, count: number) => {
        const sheet = spec(el("section", undefined, "request", "request"), "services.requests");
        sheet.setAttribute("aria-labelledby", "request-question");
        const asked = el("h2", request.question, undefined, "request-question");
        asked.id = "request-question";
        sheet.append(asked);
        // What allowing does, in the plugin's one line (a request about pages has one).
        if (about === "pages" && request.note) sheet.append(el("p", request.note, undefined, "request-does"));
        if (count > 1) sheet.append(el("p", `${count - 1} more ${count === 2 ? "request waits" : "requests wait"} after this one.`, "note", "request-more"));

        const taken = answering || answered.has(request.id);
        // The box is the plugin's words for it: where it has none (taking pages down is asked every time), there is no box.
        if (request.always) {
            const check = el("label", undefined, "check");
            const box = el("input", undefined, undefined, "request-always");
            box.type = "checkbox";
            box.checked = alwaysTrust;
            box.disabled = taken;
            box.addEventListener("change", () => void (alwaysTrust = box.checked));
            check.append(box, el("span", request.always));
            sheet.append(check);
        }

        sheet.append(actions(button("Allow", "request-allow", () => answer(request, true), true, taken), button("Don't allow", "request-decline", () => answer(request, false), false, taken)));
        if (requestNote) sheet.append(el("p", requestNote, "note bad", "request-note"));
        if (about === "pages") {
            // The folder's id is the plugin's text of it, the one the file store shows for the folder; a request to
            // take pages down names no folder. (The same names as the plugin's terminal view gives them.)
            sheet.append(facts([["Asked", dateWords(request.askedAt)], ...(request.folderId ? ([["Folder id", request.folderId]] as [string, string][]) : [])]));
            return sheet;
        }
        // The hash of a request is the chain's: of the code as it is stored, not of a file. Its size is what the app
        // STATED for the code and nobody checked: it is named so, and nothing here calls the code a program. (The
        // same names as the plugin's terminal view gives them: packages/system/Accounts/cli-view/src/model.rs.)
        sheet.append(
            facts([
                ["Asked", dateWords(request.askedAt)],
                ["Size stated for the code", `${sizeWords(request.size)} (${request.size} bytes)`],
                ["Code hash (SHA-256 of the stored code)", fingerprintWords(request.codeHash)],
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
            if (known.kind === "service") {
                const kind = el("p", undefined, undefined, "profile-kind");
                const to = button("Services", "profile-to-services", () => openTab("services"));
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

    // ----------------------------------------------- Security: Owner, Manager
    const picture = (address: string, name: string, className: string, testid?: string) => {
        if (address) {
            const made = el("img", undefined, className, testid);
            made.src = address;
            made.alt = "";
            return made;
        }
        return el("div", name.slice(0, 1).toUpperCase(), className, testid);
    };
    /** A person's card: picture, name, account name. */
    const personCard = (person: Person) => {
        const made = el("div", undefined, "holder-who", "holder-person");
        made.dataset.account = person.account;
        const text = el("div", undefined, "holder-text");
        const name = el("div", person.displayName || undefined, "card-name");
        if (!person.displayName) name.append(accountName(person.account));
        if (person.you) name.append(" ", el("span", "You", "badge", "holder-you"));
        text.append(name);
        if (person.displayName) {
            const account = el("small");
            account.append(accountName(person.account));
            text.append(account);
        }
        made.append(picture(person.picture, person.displayName || person.account, "avatar small"), text);
        return made;
    };
    /** An auth service's card: icon, name, who publishes it. */
    const serviceCard = (service: AuthService) => {
        const made = el("div", undefined, "holder-who", "holder-service");
        made.dataset.service = service.service;
        const text = el("div", undefined, "holder-text");
        const by = el("small", undefined, undefined, "service-publisher");
        if (service.publisher) by.append("By ", accountName(service.publisher));
        else by.append("Not listed in the App Store");
        text.append(el("div", service.name, "card-name"), by);
        made.append(picture(service.icon, service.name, "icon"), text);
        return made;
    };
    const unbackedBadge = () => el("span", "Not backed by the producers", "badge warn", "service-unbacked");
    /** The way to an auth service's full page, as an icon: an arrow out of a box. */
    const outIcon = () => {
        const NS = "http://www.w3.org/2000/svg";
        const svg = doc.createElementNS(NS, "svg");
        svg.setAttribute("viewBox", "0 0 24 24");
        svg.setAttribute("aria-hidden", "true");
        const path = doc.createElementNS(NS, "path");
        path.setAttribute("d", "M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5");
        svg.append(path);
        return svg;
    };
    const sameHolder = (holder: Holder, choice: Choice) => (holder.kind === "account" ? choice.kind === "account" && choice.account === holder.person.account : choice.kind === "service" && choice.service === holder.service.service);
    /** A way to another app's page: said to be one, and never the primary action unless it is the screen's one thing to do. */
    const away = (text: string, href: string, testid: string, primary = false) => link(text, href, testid, primary ? "button primary" : "button");

    /** The service's own control panel for the account, in a frame; everything in it is the service's. */
    const drawPanel = (slot: Slot, service: AuthService, account: string) => {
        const panel = service.panel!;
        const wrap = spec(el("div", undefined, "panel-frame", `panel-${slot}`), "slot.panel");
        // The title bar: whose frame this is, by its icon and its name, and nothing else.
        const bar = el("div", undefined, "panel-bar", "panel-bar");
        bar.append(picture(service.icon, service.name, "icon tiny"), el("span", service.name, "panel-name", "panel-name"));
        if (service.page) {
            const out = spec(el("a", undefined, "icon-button", "service-page"), "slot.page");
            out.href = service.page;
            out.setAttribute("aria-label", `Open ${service.name} for ${account} as a full page`);
            out.append(outIcon());
            bar.append(out);
        }
        const frame = el("iframe", undefined, undefined, "panel-frame");
        frame.title = `${service.name}: the ${slot} of ${account}`;
        // Before the address: what the frame may do is settled before it loads anything.
        frame.setAttribute("sandbox", PANEL_SANDBOX);
        frame.setAttribute("allow", PANEL_ALLOW);
        frame.referrerPolicy = "no-referrer";
        frame.style.height = `${heights.get(panel.address) ?? PANEL_HEIGHT.first}px`;
        frame.src = panel.address;
        frames.push({ frame, address: panel.address, origin: panel.origin });
        wrap.append(bar, frame);
        return wrap;
    };
    /** A frame says how tall it is. Taken from a panel this page put there, of the origin it was put there for; a number, and nothing else. */
    const heard = (event: MessageEvent) => {
        const from = frames.find((one) => one.frame.contentWindow && one.frame.contentWindow === event.source);
        if (!from || event.origin !== from.origin) return;
        const height = panelHeight(event.data);
        if (height === null) return;
        heights.set(from.address, height);
        from.frame.style.height = `${height}px`;
    };

    const drawSlot = (state: Slots, slot: Slot) => {
        const account = shown();
        const holder = state[slot];
        const card = spec(el("section", undefined, "slot", `slot-${slot}`), `${slot}.card`);
        // THE CARD IS A SECTION THAT OPENS AND CLOSES: its whole header is the control. Closed, the header still
        // says who or what holds the slot (icon, name, the one line); open, the card below says it, with Change
        // and the service's panel.
        const open = isOpen(slot);
        const title = el("h2", undefined, "disclosure");
        const toggle = el("button", undefined, undefined, `slot-toggle-${slot}`);
        toggle.type = "button";
        toggle.setAttribute("aria-expanded", String(open));
        toggle.addEventListener("click", () => {
            opened[slot] = !open;
            draw();
        });
        toggle.append(el("span", "›", "chevron"), el("span", SLOT_NAME[slot], "disclosure-title"));
        if (!open) {
            const brief = el("span", undefined, "disclosure-holder", "slot-brief");
            if (holder.kind === "account") brief.append(picture(holder.person.picture, holder.person.displayName || holder.person.account, "avatar tiny"), el("span", holder.person.displayName || `@${holder.person.account}`, "disclosure-name"));
            else {
                brief.append(picture(holder.service.icon, holder.service.name, "icon tiny"), el("span", holder.service.name, "disclosure-name"));
                if (holder.summary) brief.append(el("span", holder.summary, "badge strong"));
            }
            toggle.append(brief);
        }
        title.append(toggle);
        card.append(title);
        if (!open) return card;
        const head = el("div", undefined, "holder");
        const change = () => {
            if (!state.canChange[slot]) return;
            const made = button("Change", `slot-change-${slot}`, () => {
                closeFlow();
                const at: Flow = (flow = { slot, stage: "choose", all: false, pick: "", name: "", note: "" });
                slotsNote = none;
                draw();
                // What the network offers is watched while the person chooses.
                flowStop = hooks.watchAuthServices(account, (item) => {
                    if (flow !== at) return;
                    if (item.data !== undefined) at.offered = item.data;
                    else if (item.error !== undefined) {
                        at.offered ??= [];
                        at.note = item.error;
                    }
                    draw();
                });
            });
            made.setAttribute("aria-label", `Change the ${slot} of ${account}`);
            head.append(spec(made, "slot.change"));
        };

        if (holder.kind === "account") {
            head.append(spec(personCard(holder.person), "slot.person"));
            change();
            card.append(head);
            return card;
        }

        const { service, summary } = holder;
        head.append(spec(serviceCard(service), "slot.service"));
        change();
        card.append(head);
        const chips = el("p", undefined, "summary");
        if (summary) chips.append(spec(el("span", summary, "badge strong", "service-summary"), "slot.summary"));
        if (!service.backed) chips.append(spec(unbackedBadge(), "slot.unbacked"));
        if (chips.childElementCount) card.append(chips);
        // Only a service the producers stand behind is ever shown inside the page, whatever is said of a panel.
        if (service.backed && service.panel) card.append(drawPanel(slot, service, account));
        else if (service.page) card.append(actions(spec(away("Open its page", service.page, "service-page"), service.backed ? "slot.nopanel" : "slot.unbacked")));
        card.append(facts([["Service account", service.service], ...(service.panel ? ([["The panel is the page at", service.panel.origin]] as [string, string][]) : [])]));
        return card;
    };

    const drawFlow = (state: Slots, at: Flow) => {
        const account = shown();
        const owner = at.slot === "owner";
        const now = state[at.slot];
        const card = spec(el("section", undefined, "request", "flow"), "slot.change");
        const leave = () => {
            closeFlow();
            draw();
        };
        const chosen = (): Choice | null => (at.pick === "@" ? (at.person ? { kind: "account", account: at.person.account } : null) : at.pick ? { kind: "service", service: at.pick } : null);
        const service = () => at.offered?.find((one) => one.service === at.pick);

        if (at.stage === "choose") {
            card.append(sentence(`Change the ${at.slot} of @${account}`, undefined, "flow-title", "h2"));
            if (!at.offered) {
                card.append(el("p", "Looking up what the network offers", "empty", "flow-loading"), actions(button("Cancel", "flow-cancel", leave)));
                return card;
            }
            const group = el("div", undefined, "cards");
            group.setAttribute("role", "radiogroup");
            group.setAttribute("aria-label", `The new ${at.slot}`);
            const option = (value: string, testid: string, inside: HTMLElement[]) => {
                const one = el("label", undefined, "card", testid);
                one.dataset.pick = value;
                const radio = el("input", undefined, undefined, "flow-pick");
                radio.type = "radio";
                radio.name = "flow-pick";
                radio.checked = at.pick === value;
                radio.addEventListener("change", () => {
                    at.pick = value;
                    at.note = "";
                    draw();
                    if (value === "@") root.querySelector<HTMLElement>('[data-testid="flow-name"]')?.focus();
                });
                one.append(radio, ...inside);
                return one;
            };
            const backed = at.offered.filter((one) => one.backed);
            const others = at.offered.filter((one) => !one.backed);
            const offer = (one: AuthService) => {
                const made = option(one.service, "flow-service", [serviceCard(one)]);
                const text = made.querySelector(".holder-text")!;
                const name = text.querySelector(".card-name")!;
                if (now.kind === "service" && now.service.service === one.service) name.append(" ", el("span", "Now", "badge", "flow-current"));
                if (!one.backed) name.append(" ", el("span", "Not backed by the producers", "badge warn", "flow-unbacked"));
                text.append(el("small", one.words));
                return made;
            };
            const list = spec(el("div", undefined, "cards"), "slot.change.offered");
            list.append(...backed.map(offer));
            const person = spec(option("@", "flow-account", []), "slot.change.account");
            const text = el("div", undefined, "holder-text");
            text.append(el("div", "Another account", "card-name"));
            person.append(picture("", "@", "icon"), text);
            group.append(list, person);
            if (at.pick === "@")
                group.append(
                    field(
                        "Account name",
                        "flow-name",
                        at.name,
                        (value) => {
                            // Another name: the one before is watched no more.
                            personStop?.();
                            personStop = undefined;
                            Object.assign(at, { name: value, person: undefined, looking: false });
                        },
                        { clean: cleanName, enter: () => next() },
                    ),
                );
            if (others.length) {
                const more = spec(el("div", undefined, "cards", "flow-others"), "slot.change.unbacked");
                if (at.all) more.append(...others.map(offer));
                else {
                    const reveal = button("Show services the producers do not stand behind", "flow-show-all", () => {
                        at.all = true;
                        draw();
                    });
                    reveal.className = "inline";
                    more.append(reveal);
                }
                group.append(more);
            }
            card.append(group);
            if (at.note) card.append(sentence(at.note, "note bad", "flow-note"));
            const next = () => {
                const go = (choice: Choice | null) => {
                    if (!choice) at.note = at.pick === "@" ? "Type the account's name." : `Choose who or what becomes the ${at.slot}.`;
                    else if (choice.kind === "account" && choice.account === account) at.note = `@${account} cannot be its own ${at.slot}.`;
                    else if (sameHolder(now, choice)) at.note = `That is the ${at.slot} now.`;
                    else Object.assign(at, { stage: "confirm", note: "" });
                    draw();
                };
                if (at.pick !== "@" || !at.name || at.person) return go(chosen());
                if (at.looking) return;
                // The account of that name is watched from here on, while the person is asked to confirm it: the
                // first answer goes on (or says there is none), a later one is drawn where the flow is.
                const name = at.name;
                at.looking = true;
                personStop?.();
                personStop = hooks.watchPerson(name, (item) => {
                    if (flow !== at || at.name !== name) return;
                    const first = at.looking;
                    at.looking = false;
                    if (item.data === undefined) {
                        at.note = item.error ?? "";
                        return draw();
                    }
                    if (!item.data) {
                        at.person = undefined;
                        Object.assign(at, { stage: "choose", note: `No account is named @${name}.` });
                        return draw();
                    }
                    at.person = item.data;
                    if (first) go(chosen());
                    else draw();
                });
            };
            card.append(actions(button("Continue", "flow-continue", next, true), button("Cancel", "flow-cancel", leave)));
            return card;
        }

        const sending = at.stage === "sending";
        const picked = service();
        const to = at.pick === "@" ? `@${at.person!.account}` : picked!.name;
        card.append(sentence(`Make ${to} the ${at.slot} of @${account}?`, undefined, "flow-title", "h2"));
        card.append(spec(at.pick === "@" ? personCard(at.person!) : serviceCard(picked!), "slot.change.confirm"));
        // The one warning: what a person must know before the owner is changed.
        if (owner) card.append(sentence(`${to} can do anything with @${account}. You cannot take it back.`, "warn", "flow-consequence"));
        card.append(el("p", "Signed by the owner, with your passkey.", "note", "flow-passkey"));
        if (at.note) card.append(noteOf({ text: at.note, bad: true }, "flow-note"));
        const confirm = () => {
            const choice = chosen();
            if (at.stage === "sending" || !choice) return;
            at.stage = "sending";
            at.note = "";
            draw();
            run(
                hooks
                    .changeSlot(account, at.slot, choice)
                    .then(
                        (outcome) => {
                            closeFlow();
                            // What was changed is shown (by the watch of the slots, when it says so).
                            opened[at.slot] = true;
                            slotsNote = { text: outcome.applied ? `${to} is now the ${at.slot} of @${account}.` : `Sent. It waits for the other owners of @${account} to approve.`, bad: false };
                        },
                        (e) => void Object.assign(at, { stage: "confirm", note: `Not changed: ${why(e)}` }),
                    )
                    .then(draw),
            );
        };
        card.append(
            actions(
                button(sending ? "Sending…" : at.note ? "Try again" : `Change ${at.slot}`, "flow-confirm", confirm, true, sending),
                button(
                    "Back",
                    "flow-back",
                    () => {
                        Object.assign(at, { stage: "choose", note: "" });
                        draw();
                    },
                    false,
                    sending,
                ),
                button("Cancel", "flow-cancel", leave, false, sending),
            ),
        );
        return card;
    };

    const drawSlots = (state: Slots) => {
        if (flow && state.canChange[flow.slot]) return [drawFlow(state, flow)];
        const out: HTMLElement[] = [];
        if (slotsNote.text) {
            const note = sentence(slotsNote.text, slotsNote.bad ? "note bad" : "notice", "slots-note");
            note.setAttribute("role", "status");
            out.push(note);
        }
        if (state.waiting?.length) {
            const card = spec(el("section", undefined, undefined, "waiting"), "slot.waiting");
            card.append(el("h2", "Waiting for the other owners"));
            for (const change of state.waiting) {
                const line = el("div", undefined, "row", "waiting-row");
                line.append(sentence(change.words, "what"));
                card.append(line);
            }
            out.push(card);
        }
        out.push(drawSlot(state, "owner"), drawSlot(state, "manager"));
        return out;
    };

    // ----------------------------------------------------------- Services
    const drawServices = () => {
        const out: HTMLElement[] = [];
        const user = shown();
        const card = el("section", undefined, undefined, "services");
        card.append(el("h2", "Services"));
        if (!services.known) {
            // Whether it runs one cannot be said here: where its program is replaced, and nothing to press.
            card.append(el("p", ELSEWHERE, "note", "services-elsewhere"));
        } else if (!services.runs) {
            const status = spec(el("p", undefined, undefined, "services-status"), "services.status");
            status.append(accountName(user), " runs no service.");
            card.append(status);
            const to = hooks.links.listInStore(user);
            if (to) card.append(actions(spec(away("List your app in the App Store", to, "services-list", true), "services.none")));
        } else if (!services.listing) {
            const status = spec(el("p", undefined, undefined, "services-status"), "services.status");
            status.append(accountName(user), " runs a service", services.since ? `, since ${dateWords(services.since)}.` : ".");
            const told = spec(el("div", undefined, "listing unlisted", "services-unlisted"), "services.unlisted");
            told.append(el("div", "Not listed in the App Store", "card-name"));
            card.append(status, told);
            const to = hooks.links.listInStore(user);
            if (to) card.append(actions(spec(away("List it in the App Store", to, "services-list", true), "services.unlisted")));
        } else {
            const { listing } = services;
            const status = spec(el("p", undefined, undefined, "services-status"), "services.status");
            status.append(accountName(user), " runs a service", services.since ? `, since ${dateWords(services.since)}.` : ".");
            card.append(status);
            const box = spec(el("div", undefined, "listing", "listing"), "services.listing");
            const head = el("div", undefined, "holder-who");
            const text = el("div", undefined, "holder-text");
            const by = el("small", undefined, undefined, "listing-publisher");
            by.append("By ", accountName(listing.publisher));
            text.append(el("div", listing.name, "card-name big", "listing-name"), by, el("small", `Version ${listing.version} installed`, undefined, "listing-version"));
            head.append(picture(listing.icon, listing.name, "icon large"), text);
            box.append(head, el("p", listing.words, undefined, "listing-words"));
            const inside = spec(el("div", undefined, "contains", "listing-contains"), "services.contains");
            inside.append(el("h3", "In this package"));
            for (const one of listing.contains) {
                const line = el("div", undefined, "row", "listing-row");
                line.dataset.account = one.account;
                const words = el("div");
                const name = el("div");
                name.append(accountName(one.account));
                if (one.account === user) name.append(" ", el("span", "This account", "badge", "listing-this"));
                words.append(name, el("small", one.words));
                line.append(words);
                inside.append(line);
            }
            box.append(inside);
            card.append(box, actions(spec(away("Manage in the App Store", listing.manage, "services-manage", true), "services.manage")));
        }
        out.push(card);

        const list = spec(el("section", undefined, undefined, "trusted"), "services.trusted");
        list.append(el("h2", "Apps you always trust"));
        // (Nothing is said of the list before its watch has said it: "none" is an answer too.)
        if (!trusted.length && told.has("trusted") && !told.get("trusted")!.error) list.append(el("p", "No app is trusted.", "empty", "trusted-empty"));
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
            removal.setAttribute("aria-label", `Remove ${row.app} from the apps you always trust`);
            line.append(text, removal);
            list.append(line);
        }
        if (trustNote) list.append(el("p", trustNote, "note bad", "trusted-note"));
        out.push(list);

        // The apps trusted to publish an account's pages: a list of its own, there only while it has a row (or
        // something to say of a row that was pressed).
        if (trustedPages.length || pagesTrustNote) {
            const pages = spec(el("section", undefined, undefined, "trusted-pages"), "services.trusted");
            pages.append(el("h2", "Apps you always trust to publish pages"));
            for (const row of trustedPages) {
                const line = el("div", undefined, "row", "trusted-pages-row");
                line.dataset.app = row.app;
                const text = el("div");
                const name = el("div");
                name.append(accountName(row.app));
                const since = el("small");
                since.append("for ", accountName(row.account), `, since ${dateWords(row.since)}`);
                text.append(name, since);
                const removal = button("Remove", "trusted-pages-remove", () => removePages(row), false, removing.has(pagesKey(row)));
                removal.setAttribute("aria-label", `Remove ${row.app} from the apps you always trust to publish the pages of ${row.account}`);
                line.append(text, removal);
                pages.append(line);
            }
            if (pagesTrustNote) pages.append(el("p", pagesTrustNote, "note bad", "trusted-pages-note"));
            out.push(pages);
        }
        return out;
    };

    /** What each tab shows is watched by these. */
    const WATCHED: Record<Tab, Kind[]> = { profile: ["profile"], security: ["slots"], services: ["services", "trusted", "trustedPages"] };
    /**
     * What the watches of what is on the page said of themselves: "Not live" where an answer said changes do not
     * arrive by themselves, and why where one could not be read. Nothing where all is well.
     */
    const said = (kinds: Kind[]): HTMLElement[] => {
        const out: HTMLElement[] = [];
        if (kinds.some((kind) => told.get(kind)?.followed === false)) out.push(el("span", "Not live", "badge live-state", "not-live"));
        const errors = [...new Set(kinds.map((kind) => told.get(kind)?.error ?? "").filter(Boolean))];
        for (const error of errors) {
            const note = el("p", error, "note bad", "live-error");
            note.setAttribute("role", "status");
            out.push(note);
        }
        return out;
    };

    const drawTab = (): HTMLElement[] => {
        if (tab === "services") return drawServices();
        if (tab === "security") return slots ? drawSlots(slots) : [];
        return drawProfile();
    };

    const draw = () => {
        // What the person is typing in stays theirs: the same field has the focus after the drawing.
        const active = doc.activeElement as HTMLElement | null;
        const focused = active && root.contains(active) && active.dataset.testid ? { testid: active.dataset.testid, at: [...root.querySelectorAll(`[data-testid="${active.dataset.testid}"]`)].indexOf(active) } : null;
        frames = [];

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
            // INSIDE HOME THE PAGE HAS NO SIGN-IN OF ITS OWN: Home is asked, and signs the person in for every app.
            card.append(actions(hooks.home.inside() ? button("Sign in", "sign-in", () => hooks.home.askSignIn(), true) : link("Sign in", hooks.links.signIn(), "sign-in")));
            parts.push(card);
        } else if (requests.length || pageRequests.length) {
            // A request waits: it is the one thing on the page until it is answered. (The one the client asked to
            // be shown, or the oldest of both lists.)
            const all = waiting();
            const sheet = drawRequest(all.find((one) => one.request.id === front) ?? all[0], all.length);
            sheet.prepend(...said(["requests", "pageRequests"]));
            parts.push(sheet);
        } else {
            // A tab the hooks have nothing for is not there: the address may have named it.
            if (tab === "security" && slots === null) tab = "profile";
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
            const kinds = WATCHED[tab];
            // (Something of it is on its way to the network, or has not been said yet.)
            if (kinds.some((kind) => told.get(kind)?.pending ?? true)) panel.setAttribute("aria-busy", "true");
            panel.append(...said(kinds), ...drawTab());
            parts.push(strip, panel);
        }
        root.replaceChildren(...parts);
        if (focused) root.querySelectorAll<HTMLElement>(`[data-testid="${focused.testid}"]`)[focused.at]?.focus();
    };

    // ------------------------------------------------------------ wiring
    view?.addEventListener("message", heard);
    const stops = [
        () => view?.removeEventListener("message", heard),
        () => stopAll(userStops),
        () => stopAll(accountStops),
        () => closeFlow(),
        hooks.onPresent((request) => {
            // (What it is, is in what the watch of the requests says.)
            front = request;
            draw();
        }),
        hooks.onSession((next) => {
            const other = next.user !== session.user || next.ready !== session.ready;
            session = next;
            if (other) {
                // Another account: nothing shown, chosen or half answered is this one's.
                viewing = "";
                forget();
                requests = [];
                trusted = [];
                pageRequests = [];
                trustedPages = [];
                front = "";
                alwaysTrust = false;
                requestNote = trustNote = pagesTrustNote = "";
                answered.clear();
                removing.clear();
                // (And nothing a watch said of the one before is said of this one.)
                told.clear();
            }
            draw();
            if (other) {
                watchUser();
                watchAccount();
            }
        }),
    ];
    run(
        hooks.network().then((name) => {
            network = name;
            draw();
        }),
    );
    draw();
    watchUser();
    watchAccount();

    return { idle, show, stop: () => stops.forEach((stop) => stop()) };
};
