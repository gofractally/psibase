// THE ACCOUNTS PAGE: psinet / Accounts / <username> / tabs.
//
// A view of its hooks (hooks.ts) and of nothing else: `mount` draws what
// they answer and tells them what the person did. The same code is the live
// page, the mock and what the unit tests press.
//
// WHAT ACCOUNTS DOES ITSELF IS SMALL, and the page shows that: it says who
// an account is, who its OWNER and its MANAGER are, changes either, and
// sends the person to the page that owns the rest.
//
// THE TABS:
//   Profile          who the account is, and the accounts it owns or manages
//   Security         the Owner card and the Manager card. Each says who or what holds that slot:
//                    - an individual account: the person's card, and Change;
//                    - an auth service: a card that DESCRIBES it (name, icon,
//                      one sentence, who publishes it, the one line it
//                      reports of this account), Change, and below it that
//                      service's OWN control panel for this account, shown in
//                      place in a frame ("Managed by <service>"). Keys,
//                      passkeys, recovery, members and approvals are in the
//                      panel, never drawn by this page. A service the
//                      producers do not stand behind, or one with no panel,
//                      is not embedded: its description and a way to its page.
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
// allow. Then the next one, then the tabs again.
//
// Words: a person reads "owner", "manager", "service", "app", "passkey".
// What a thing is made of is said only inside Details.
import {
    type Access,
    type AccountsHooks,
    type Asking,
    type AuthService,
    type Choice,
    type Holder,
    type Person,
    type Profile,
    type Related,
    type ServiceState,
    type Session,
    type Slot,
    type Slots,
    type TrustedApp,
    why,
} from "./hooks";

export const TABS = ["profile", "security", "services"] as const;
export type Tab = (typeof TABS)[number];
const TAB_NAME: Record<Tab, string> = { profile: "Profile", security: "Security", services: "Services" };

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
        .slice(0, 18);

/** Where the person cannot be given the App Store's page for it: the one sentence in its place. */
export const ELSEWHERE = "Replacing the program is done from the terminal for now.";

export const SLOT_NAME: Record<Slot, string> = { owner: "Owner", manager: "Manager" };
/** What each slot is, in a sentence. */
export const SLOT_WORDS: Record<Slot, string> = {
    owner: "Has the last word on this account, and is the only one who can change its owner or its manager.",
    manager: "Acts for this account in everything else.",
};
/** The height of a panel's frame: what it asks for, never less or more than these. */
export const PANEL_HEIGHT = { least: 120, most: 1200, first: 320 } as const;
export const panelHeight = (asked: unknown): number | null =>
    typeof asked === "number" && Number.isFinite(asked) ? Math.round(Math.min(PANEL_HEIGHT.most, Math.max(PANEL_HEIGHT.least, asked))) : null;
/** What a panel's frame may do: run, as its own site. Not: move the page above it, open windows, submit forms elsewhere. */
export const PANEL_SANDBOX = "allow-scripts allow-same-origin";
/** What it is given of the device: nothing, and never the passkey. */
export const PANEL_ALLOW = "publickey-credentials-get 'none'; publickey-credentials-create 'none'; camera 'none'; microphone 'none'; geolocation 'none'";

const ACCESS_WORDS: Record<Access, string> = {
    self: "You can act as this account because you are signed in as it.",
    passkey: "You can act as this account because your passkey signs in to it.",
    "owner-manager": "You can act as this account because you own and manage it.",
    owner: "You can act as this account because you own it.",
    manager: "You can act as this account because you manage it.",
    "owner-team": "You can act as this account because you are one of its owners.",
    "manager-team": "You can act as this account because you are one of its managers.",
    none: "You cannot act as this account.",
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
    /** The services offered; undefined: not read yet. */
    offered?: AuthService[];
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

    // What was read. `undefined`: not read yet; `null`: the hooks cannot say (no such tab).
    let profile: Profile | undefined;
    let slots: Slots | null | undefined;
    let services: ServiceState = { known: false };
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
    let slotsNote = none;
    let flow: Flow | null = null;
    /** Whether a slot's panel is open; undefined: as the width has it (open, but closed on a narrow screen). */
    const opened: Partial<Record<Slot, boolean>> = {};
    /** The height each panel asked for, by its address: kept over a drawing. */
    const heights = new Map<string, number>();
    /** The panels that are on the page now. */
    let frames: { frame: HTMLIFrameElement; address: string; origin: string }[] = [];
    const narrow = () => !!view?.matchMedia?.("(max-width: 700px)").matches;

    /** Nothing staged, typed or half done is another account's. */
    const forget = () => {
        profile = slots = undefined;
        services = { known: false };
        busy = "";
        about = null;
        flow = null;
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
    const readSlots = read<Slots | null>(
        (account) => hooks.slots(account),
        (answer) => void (slots = answer),
        null,
    );
    const readServices = read<ServiceState>(
        (account) => hooks.services(account),
        (answer) => void (services = answer),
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
    const readAll = () => [readProfile, readSlots, readServices, readRequests, readTrusted].forEach((one) => run(one()));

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
    const drawRequest = (request: Asking, waiting: number) => {
        const sheet = spec(el("section", undefined, "request", "request"), "services.requests");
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
            if (known.kind === "service") {
                const kind = el("p", "This account runs a service: it is an app. ", undefined, "profile-kind");
                const to = button("See its services", "profile-to-services", () => openTab("services"));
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
    const holderWords = (holder: Holder) => (holder.kind === "account" ? `@${holder.person.account}` : holder.service.name);
    const sameHolder = (holder: Holder, choice: Choice) => (holder.kind === "account" ? choice.kind === "account" && choice.account === holder.person.account : choice.kind === "service" && choice.service === holder.service.service);
    /** A way to another app's page: said to be one, and never the primary action unless it is the screen's one thing to do. */
    const away = (text: string, href: string, testid: string, primary = false) => link(text, href, testid, primary ? "button primary" : "button");

    /** The service's own control panel for the account, in a frame; everything in it is the service's. */
    const drawPanel = (slot: Slot, service: AuthService, account: string) => {
        const panel = service.panel!;
        const wrap = spec(el("div", undefined, "panel-frame", `panel-${slot}`), "slot.panel");
        const bar = el("div", undefined, "panel-bar");
        const words = el("div");
        words.append(el("div", `Managed by ${service.name}`, "panel-by", "panel-by"), el("small", `What is inside this frame comes from ${service.name}, not from Accounts.`));
        const close = button("Close", `panel-close-${slot}`, () => {
            opened[slot] = false;
            draw();
        });
        close.setAttribute("aria-label", `Close the panel of ${service.name}`);
        bar.append(words, close);
        const frame = el("iframe", undefined, undefined, "panel-frame");
        frame.title = `${service.name}: its panel for ${account}`;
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
        const holder = slot === "owner" ? state.owner : state.manager;
        const card = spec(el("section", undefined, "slot", `slot-${slot}`), `${slot}.card`);
        card.append(el("h2", SLOT_NAME[slot]), el("p", SLOT_WORDS[slot], "note"));
        if (!state.canChange[slot]) card.append(spec(sentence(`Only the owner of @${account} can change this.`, "note", "slot-fixed"), "slot.fixed"));
        const head = el("div", undefined, "holder");
        const change = () => {
            if (!state.canChange[slot]) return;
            const made = button("Change", `slot-change-${slot}`, () => {
                flow = { slot, stage: "choose", all: false, pick: "", name: "", note: "" };
                slotsNote = none;
                draw();
                const at = flow;
                run(
                    hooks.authServices(account).then(
                        (offered) => {
                            if (flow !== at) return;
                            at.offered = offered;
                            draw();
                        },
                        (e) => {
                            if (flow !== at) return;
                            at.offered = [];
                            at.note = why(e);
                            draw();
                        },
                    ),
                );
            });
            made.setAttribute("aria-label", `Change the ${slot} of ${account}`);
            head.append(spec(made, "slot.change"));
        };

        if (!holder) {
            // The manager is whoever the owner is.
            head.append(spec(el("p", `The same as the owner: ${holderWords(state.owner)}.`, "holder-text", "slot-same"), "manager.same"));
            change();
            card.append(head);
            return card;
        }
        if (holder.kind === "account") {
            head.append(spec(personCard(holder.person), "slot.person"));
            change();
            card.append(head);
            return card;
        }

        const { service, summary } = holder;
        head.append(spec(serviceCard(service), "slot.service"));
        change();
        card.append(head, el("p", service.words, undefined, "service-words"));
        if (summary) {
            const line = spec(el("p", undefined, "summary", "service-summary"), "slot.summary");
            line.append(el("span", summary, "badge strong"));
            card.append(line);
        }
        const open = opened[slot] ?? !narrow();
        if (!service.backed) {
            const told = spec(el("div", undefined, "told", "service-unbacked"), "slot.unbacked");
            told.append(el("p", `The network's producers do not stand behind ${service.name}, so it is not shown inside Accounts. It is set up on its own page.`, "note"));
            if (service.page) told.append(actions(away("Open its page", service.page, "service-page")));
            card.append(told);
        } else if (!service.panel) {
            const told = spec(el("div", undefined, "told", "service-no-panel"), "slot.nopanel");
            told.append(el("p", service.page ? `${service.name} has nothing to show here. It is set up on its own page.` : `${service.name} has nothing to set up.`, "note"));
            if (service.page) told.append(actions(away("Open its page", service.page, "service-page")));
            card.append(told);
        } else if (open) {
            card.append(drawPanel(slot, service, account));
            if (service.page) card.append(actions(spec(away("Open full page", service.page, "service-page"), "slot.page")));
        } else {
            const manage = button("Manage", `panel-open-${slot}`, () => {
                opened[slot] = true;
                draw();
            });
            manage.setAttribute("aria-label", `Manage ${service.name} for ${account}`);
            card.append(actions(spec(manage, "slot.panel")));
        }
        card.append(facts([["Service account", service.service], ...(service.panel ? ([["The panel is the page at", service.panel.origin]] as [string, string][]) : [])]));
        return card;
    };

    const drawFlow = (state: Slots, at: Flow) => {
        const account = shown();
        const owner = at.slot === "owner";
        const now = owner ? state.owner : (state.manager ?? state.owner);
        const card = spec(el("section", undefined, "request", "flow"), "slot.change");
        const leave = () => {
            flow = null;
            draw();
        };
        const chosen = (): Choice | null => (at.pick === "@" ? (at.person ? { kind: "account", account: at.person.account } : null) : at.pick ? { kind: "service", service: at.pick } : null);
        const service = () => at.offered?.find((one) => one.service === at.pick);

        if (at.stage === "choose") {
            card.append(sentence(`Change the ${at.slot} of @${account}`, undefined, "flow-title", "h2"));
            card.append(
                owner
                    ? sentence(`Take care. Whoever becomes the owner can do anything with @${account}, and can keep you out of it. You cannot undo this yourself.`, "warn", "flow-warning")
                    : sentence(`The manager acts for @${account}. The owner does not change, and can change the manager again.`, "note", "flow-words"),
            );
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
            text.append(el("div", "Another account", "card-name"), el("small", "A person, or an account that several people share."));
            person.append(picture("", "@", "icon"), text);
            group.append(list, person);
            if (at.pick === "@")
                group.append(field("Account name", "flow-name", at.name, (value) => void ((at.name = value), (at.person = undefined)), { clean: cleanName, enter: () => next() }));
            if (others.length) {
                const more = spec(el("div", undefined, "cards", "flow-others"), "slot.change.unbacked");
                if (at.all) more.append(el("p", "The network's producers have not checked these. Choose one only if you trust who publishes it.", "warn", "flow-others-words"), ...others.map(offer));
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
                run(
                    hooks.person(at.name).then(
                        (found) => {
                            if (flow !== at) return;
                            if (!found) {
                                at.note = `No account is named @${at.name}.`;
                                return draw();
                            }
                            at.person = found;
                            go(chosen());
                        },
                        (e) => {
                            at.note = why(e);
                            draw();
                        },
                    ),
                );
            };
            card.append(actions(button("Continue", "flow-continue", next, true), button("Cancel", "flow-cancel", leave)));
            return card;
        }

        const sending = at.stage === "sending";
        const picked = service();
        const to = at.pick === "@" ? `@${at.person!.account}` : picked!.name;
        const was = holderWords(now);
        card.append(sentence(`Make ${to} the ${at.slot} of @${account}?`, undefined, "flow-title", "h2"));
        card.append(spec(at.pick === "@" ? personCard(at.person!) : serviceCard(picked!), "slot.change.confirm"));
        card.append(
            sentence(
                owner
                    ? `${to} will own @${account} and can do anything with it. ${was} will no longer own it and cannot take it back.`
                    : `${to} will act for @${account}. ${was} will no longer manage it. The owner does not change.`,
                owner ? "warn" : undefined,
                "flow-consequence",
            ),
        );
        if (picked) card.append(spec(sentence(`${picked.name} is set up for @${account} first: nothing changes until it is ready.`, "note", "flow-ready"), "slot.change.ready"));
        card.append(
            sentence(
                `This needs the owner of @${account}. Your passkey is asked for when you confirm, to sign the change as the owner. If others own @${account} with you, it waits until enough of them approve.`,
                "note",
                "flow-passkey",
            ),
        );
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
                            flow = null;
                            delete opened[at.slot];
                            slotsNote = { text: outcome.applied ? `${to} is now the ${at.slot} of @${account}.` : `Sent. It waits for the other owners of @${account} to approve.`, bad: false };
                        },
                        (e) => void Object.assign(at, { stage: "confirm", note: `Not changed: ${why(e)}` }),
                    )
                    .then(() => Promise.all([readSlots(), readProfile()])),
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
            card.append(el("p", "It is approved where the owners are managed, below.", "note"));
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
            card.append(el("p", "A service makes an account an app: it answers when the account is called.", "note"), el("p", ELSEWHERE, "note", "services-elsewhere"));
        } else if (!services.runs) {
            const status = spec(el("p", undefined, undefined, "services-status"), "services.status");
            status.append(accountName(user), " runs no service.");
            card.append(status, el("p", "An account that runs a service is an app. Apps are published and kept up to date in the App Store.", "note"));
            const to = hooks.links.listInStore(user);
            if (to) card.append(actions(spec(away("List your app in the App Store", to, "services-list", true), "services.none")));
        } else if (!services.listing) {
            const status = spec(el("p", undefined, undefined, "services-status"), "services.status");
            status.append(accountName(user), " runs a service", services.since ? `, since ${dateWords(services.since)}.` : ".");
            const told = spec(el("div", undefined, "listing unlisted", "services-unlisted"), "services.unlisted");
            told.append(el("div", "Not listed in the App Store", "card-name"), el("p", "People cannot see what it is, who publishes it or which version runs until it is listed.", "note"));
            card.append(status, told);
            const to = hooks.links.listInStore(user);
            if (to) card.append(actions(spec(away("List it in the App Store", to, "services-list", true), "services.unlisted")));
        } else {
            const { listing } = services;
            const status = spec(el("p", undefined, undefined, "services-status"), "services.status");
            status.append(accountName(user), " runs a service", services.since ? `, since ${dateWords(services.since)}.` : ".", " It is part of this app:");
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
            card.append(box, el("p", "Versions, upgrades and publishing are in the App Store.", "note"), actions(spec(away("Manage in the App Store", listing.manage, "services-manage", true), "services.manage")));
        }
        out.push(card);

        const list = spec(el("section", undefined, undefined, "trusted"), "services.trusted");
        list.append(el("h2", "Apps you always trust"), el("p", "These apps update a service of yours without asking you each time.", "note"));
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
            removal.setAttribute("aria-label", `Remove ${row.app} from the apps you always trust`);
            line.append(text, removal);
            list.append(line);
        }
        if (trustNote) list.append(el("p", trustNote, "note bad", "trusted-note"));
        out.push(list);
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
        } else if (requests.length) {
            // A request waits: it is the one thing on the page until it is answered.
            parts.push(drawRequest(requests.find((r) => r.id === front) ?? requests[0], requests.length));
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
            panel.append(...drawTab());
            parts.push(strip, panel);
        }
        root.replaceChildren(...parts);
        if (focused) root.querySelectorAll<HTMLElement>(`[data-testid="${focused.testid}"]`)[focused.at]?.focus();
    };

    // ------------------------------------------------------------ wiring
    // Subscribe first, then read.
    const reads: Record<string, () => Promise<void>> = { requests: readRequests, trusted: readTrusted, services: readServices, profile: readProfile, slots: readSlots };
    view?.addEventListener("message", heard);
    const stops = [
        () => view?.removeEventListener("message", heard),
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
    draw();
    if (session.ready) readAll();

    return { idle, show, stop: () => stops.forEach((stop) => stop()) };
};
