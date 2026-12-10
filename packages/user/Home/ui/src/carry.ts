// ONE SUPERVISOR FOR EVERY APP, held by the dock (gofractally/psibase#2444).
//
// On a page of its own an app's page makes a hidden frame of the
// supervisor's host and speaks to it; the frame reads the app from the
// origin of the window that posted. In the dock there is ONE such frame,
// the dock's, and an app's page speaks to ITS PARENT, the dock. The dock
// carries each message to the frame on a channel it opened AS THE VIEW OF
// THAT APP: the dock names the app, by the window it made for that app's
// own origin, never by anything a page said. That is the allowance the
// supervisor makes for the dock (Supervisor host/shell.ts).
//
// WHAT IS CARRIED, and nothing else:
//   page → supervisor: `open`, `call`, `close`, `network-name`. A `view` a
//     page sends is dropped. A page's channel is renamed
//     `<app>:<the window's number>:<its own name>`, so that no page can
//     name another's, and two pages of one app (its tab in the dock and its
//     approval page on top of another app) never share one.
//   supervisor → page: `state`, `reply`, `event`, `network-name`, to the
//     window the channel was opened by, at that app's origin.
// WHAT THE DOCK ANSWERS ITSELF: `session` and `accounts` (who the dock is
// signed in as: the one account for every app here).
// WHAT THE SUPERVISOR TELLS THE DOCK, on the channel of the page that
// asked: `dock-present` (another app's plugin needs the person's decision:
// put that app's approval page on top) and `dock-dismiss` (it is decided:
// take the page away). The dock tells it `undecided` when the person
// closed that page without deciding.
//
// THE TERMINAL PAGE (`cli`) IN THE DOCK. The network's terminal page runs
// every app's text screen inside itself, and so it names the app each of
// its channels speaks for. On its own address the supervisor allows that
// to `cli`'s origin. In the dock, the dock passes the name on for the frame
// it made for `cli`, and for no other frame, WITH THE MARK `terminal`: the
// supervisor then holds that channel to the terminal page's narrower rule
// (an app's own actions only; no approval page is put up for it), under
// the dock's session. For that frame the dock also carries the terminal
// page's three own requests (`view-module`: an app's screen file; `views`:
// which apps have one; `host-answer`: what the person chose in a file
// chooser) and hands back their answers and the host's questions.
//
// Nothing here touches the document: `post` sends to the supervisor's
// frame, `tell` to a page's window, so that this is tested without a
// browser.

export const REQUEST = "CLIENT_PLUGIN_REQUEST";
export const MESSAGE = "CLIENT_PLUGIN_MESSAGE";
export const READY = "CLIENT_HOST_READY";
export const PROTOCOL = 1;
/** The id the page library gives its frame of the supervisor's host, and looks for (common-lib client-plugin.ts `HOST_FRAME`). */
export const HOST_FRAME_ID = "iframe-client-host";

const CARRIED: ReadonlySet<string> = new Set(["open", "call", "close", "network-name"]);
const BACK: ReadonlySet<string> = new Set(["state", "reply", "event", "network-name"]);
/** The network's terminal page: the one app whose frame may name the app a channel speaks for. */
export const TERMINAL_APP = "cli";
const CARRIED_FOR_TERMINAL: ReadonlySet<string> = new Set(["view-module", "views", "host-answer"]);
const BACK_TO_TERMINAL: ReadonlySet<string> = new Set(["view-module", "views", "host-ask", "present"]);
/** How long the supervisor's frame is given to say whether an app is entered. */
export const ENTERED_WAIT_MS = 8000;
const ID = /^[A-Za-z0-9_-]{1,64}$/;
const APP = /^[a-z][a-z0-9-]{0,17}$/;

/** A page the dock made a frame for: which app's, and a number of the dock's own for that frame. */
export type PageId = number;

/** The plugin of `app` needs the person's decision on its request `request`; `asker` is the page whose call waits. */
export type Asked = { app: string; request: string; asker: PageId; askerApp: string; channel: string };

export interface Carrier {
    /** A message from the page `page` (a frame the dock made for `app`). `true`: it was one of the supervisor's requests. */
    from(page: PageId, app: string, data: unknown): boolean;
    /** A message from the supervisor's frame (already known to be from its window and its origin). */
    back(data: unknown): void;
    /** The page is gone: its channels are closed, and what was shown for its calls is over. */
    gone(page: PageId): void;
    /** The person closed the approval page for `asked` without deciding. */
    undecided(asked: Asked): void;
    /** The network's name, as the supervisor says it (its own question of the network, on a channel of the dock's own); undefined: it has none, or could not say. */
    networkName(): Promise<string | undefined>;    /**
     * Whether `app` is entered as the dock's account, by THE SUPERVISOR'S OWN RECORD (asked on the dock's own
     * channel, now). No answer in time: no. The dock shows an app's page, tells it who is signed in and carries
     * its calls only after a yes.
     */
    entered(app: string): Promise<boolean>;
}

export const carrier = (deps: {
    /** To the supervisor's frame. */
    post(message: object): void;
    /** To a page's window, at its app's origin. */
    tell(page: PageId, message: object): void;
    /** Who the dock is signed in as. */
    who(): string | null;
    /** The supervisor asks for `asked.app`'s approval page to be put on top. */
    present(asked: Asked): void;
    /** That request is decided: its page comes down. */
    dismiss(app: string, request: string): void;
    /**
     * Whether the dock may speak for `app` now: it is one of the dock's apps and the supervisor said it is entered
     * as the dock's account. For any other page nothing is answered and nothing is carried.
     */
    serves(app: string): boolean;
    /** The supervisor's frame says somebody else is signed in than the dock shows: the dock is to start again. */
    changed(): void;
}): Carrier => {
    /** The channel as the supervisor's frame knows it → the page it was opened by and the page's own name for it. */
    const channels = new Map<string, { page: PageId; app: string; own: string; terminal: boolean }>();
    const closeAll = (page: PageId) => {
        for (const [channel, of] of [...channels])
            if (of.page === page) {
                channels.delete(channel);
                deps.post({ type: REQUEST, channel, action: "close" });
            }
    };
    /** The dock's own channel to the supervisor (no app's): for the one thing the dock asks for itself. */
    const OWN = "dock";
    let named: ((name: string | undefined) => void) | undefined;
    let naming: Promise<string | undefined> | undefined;
    let ownOpen = false;
    const own = () => {
        if (!ownOpen) deps.post({ type: REQUEST, channel: OWN, action: "open" });
        ownOpen = true;
    };
    let lastAsked = 1;
    const asked = new Map<number, (yes: boolean) => void>();
    return {
        entered(app) {
            return new Promise<boolean>((resolve) => {
                if (!APP.test(app)) return resolve(false);
                own();
                const id = ++lastAsked;
                asked.set(id, resolve);
                setTimeout(() => asked.delete(id) && resolve(false), ENTERED_WAIT_MS);
                deps.post({ type: REQUEST, channel: OWN, action: "entered", id, app });
            });
        },
        networkName() {
            return (naming ??= new Promise<string | undefined>((resolve) => {
                named = resolve;
                own();
                deps.post({ type: REQUEST, channel: OWN, action: "network-name", id: 1 });
            }));
        },
        from(page, app, data) {
            const m = data as { type?: unknown; channel?: unknown; action?: unknown; id?: unknown; method?: unknown; args?: unknown; as?: unknown; view?: unknown; apps?: unknown; ok?: unknown; json?: unknown } | null;
            if (!m || m.type !== REQUEST) return false;
            const terminal = app === TERMINAL_APP;
            if (typeof m.channel !== "string" || m.channel.length > 64 || typeof m.action !== "string") return true;
            // NOTHING FOR A PAGE THE DOCK DOES NOT SPEAK FOR: not who is signed in, not a channel, not a call. (The dock
            // makes a frame only for such an app; this holds it here too, where the account's name and the calls go out.)
            if (!deps.serves(app)) return true;
            // The dock's own answers: who is signed in here, for every app.
            if ((m.action === "session" || m.action === "accounts") && typeof m.id === "number") {
                const user = deps.who();
                const payload = m.action === "session" ? { kind: "session", id: m.id, user, accounts: user ? [user] : [] } : { kind: "accounts", id: m.id, accounts: user ? [user] : [] };
                deps.tell(page, { type: MESSAGE, channel: m.channel, payload });
                return true;
            }
            if (!CARRIED.has(m.action) && !(terminal && CARRIED_FOR_TERMINAL.has(m.action))) return true;
            const channel = `${app}:${page}:${m.channel}`;
            if (m.action === "open") {
                if (channels.has(channel)) return true;
                // THE APP IS THE DOCK'S WORD: the window this message came from is one the dock made for `app`. Only
                // the terminal page's frame names another (the app whose text screen the channel carries), and its
                // channels say that they are the terminal page's.
                const view = terminal && m.view !== undefined ? m.view : app;
                if (typeof view !== "string" || !APP.test(view)) return true;
                channels.set(channel, { page, app, own: m.channel, terminal });
                deps.post({ type: REQUEST, channel, action: "open", view, ...(terminal ? { terminal: true } : {}) });
            } else if (!channels.has(channel)) return true;
            else if (m.action === "view-module") {
                if (typeof m.id === "number") deps.post({ type: REQUEST, channel, action: "view-module", id: m.id });
            } else if (m.action === "views") {
                if (typeof m.id === "number" && Array.isArray(m.apps)) deps.post({ type: REQUEST, channel, action: "views", id: m.id, apps: m.apps.filter((a): a is string => typeof a === "string").slice(0, 32) });
            } else if (m.action === "host-answer") {
                if (typeof m.id === "number" && typeof m.ok === "boolean" && typeof m.json === "string") deps.post({ type: REQUEST, channel, action: "host-answer", id: m.id, ok: m.ok, json: m.json });
            }
            else if (m.action === "call") {
                if (typeof m.id !== "number" || typeof m.method !== "string" || typeof m.args !== "string") return true;
                deps.post({ type: REQUEST, channel, action: "call", id: m.id, method: m.method, args: m.args, ...(typeof m.as === "string" ? { as: m.as } : {}) });
            } else if (m.action === "network-name") {
                if (typeof m.id === "number") deps.post({ type: REQUEST, channel, action: "network-name", id: m.id });
            } else {
                channels.delete(channel);
                deps.post({ type: REQUEST, channel, action: "close" });
            }
            return true;
        },
        back(data) {
            const m = data as { type?: unknown; channel?: unknown; payload?: { kind?: unknown; app?: unknown; request?: unknown } } | null;
            if (!m || m.type !== MESSAGE || typeof m.channel !== "string" || !m.payload || typeof m.payload.kind !== "string") return;
            if (m.channel === OWN) {
                const said = m.payload as { kind?: unknown; ok?: unknown; name?: unknown; id?: unknown; entered?: unknown };
                if (said.kind === "entered" && typeof said.id === "number") {
                    const answer = asked.get(said.id);
                    asked.delete(said.id);
                    answer?.(said.entered === true);
                    return;
                }
                if (said.kind === "network-name") {
                    named?.(said.ok === true && typeof said.name === "string" && said.name.trim() ? said.name.trim().slice(0, 60) : undefined);
                    named = undefined;
                }
                return;
            }
            const channel = channels.get(m.channel);
            if (!channel) return;
            const { kind, app, request } = m.payload;
            // SOMEBODY ELSE IS SIGNED IN than the dock shows (the account was switched in another tab, and the
            // supervisor's frame follows at once): the page is NOT told, so that it never acts or draws as the new
            // account inside the old one's dock; the dock starts again as whoever is signed in now.
            if (kind === "state") {
                const user = (m.payload as { state?: { user?: unknown } }).state?.user;
                if (typeof user === "string" && user !== "" && user !== deps.who()) return deps.changed();
            }
            if (kind === "dock-present" || kind === "dock-dismiss") {
                // Whose page: the supervisor's word (its broker's stamp). Which request: that app's own id, in the form of one.
                if (typeof app !== "string" || !APP.test(app) || typeof request !== "string" || !ID.test(request)) return;
                // (Never for the terminal page: a screen there that needs another app's approval is told so, and the
                // person decides it in that app. The supervisor sends none on such a channel; one that came is dropped.)
                if (channel.terminal) return;
                if (kind === "dock-present") deps.present({ app, request, asker: channel.page, askerApp: channel.app, channel: m.channel });
                else deps.dismiss(app, request);
                return;
            }
            if (BACK.has(kind) || (channel.terminal && BACK_TO_TERMINAL.has(kind))) deps.tell(channel.page, { type: MESSAGE, channel: channel.own, payload: m.payload });
        },
        gone: closeAll,
        undecided(asked) {
            if (channels.has(asked.channel)) deps.post({ type: REQUEST, channel: asked.channel, action: "undecided", app: asked.app, request: asked.request });
        },
    };
};

/**
 * The one frame of the supervisor's host, made in this document, and the
 * carrier on it. What arrives is taken only from that frame's window at the
 * supervisor's origin, both as the browser reports them.
 */
export const startCarrier = (origin: string, deps: Omit<Parameters<typeof carrier>[0], "post">): Carrier => {
    const element = document.createElement("iframe");
    // THE ONE FRAME OF THE SUPERVISOR'S HOST ON THIS PAGE. The page library, when the dock's own page uses it (for
    // the dock's account: who has been signed in here), finds this element by its id and speaks to this same
    // frame on a channel of its own (common-lib client-plugin.ts, `hostOnlyFrame`): it makes no second one.
    element.id = HOST_FRAME_ID;
    element.dataset.dock = "1";
    element.src = `${origin}/host.html`;
    element.hidden = true;
    element.title = "";
    let ready = false;
    const waiting: object[] = [];
    const carry = carrier({
        ...deps,
        post: (message) => {
            if (ready) element.contentWindow?.postMessage(message, origin);
            else waiting.push(message);
        },
    });
    window.addEventListener("message", (event: MessageEvent) => {
        if (event.source !== element.contentWindow || event.origin !== origin || !event.data) return;
        const data = event.data as { type?: unknown; protocol?: unknown };
        if (data.type === READY) {
            if (data.protocol !== PROTOCOL || ready) return;
            ready = true;
            // (For the page library on this page: the frame is up, and which of its own questions it answers.)
            element.dataset.answers = JSON.stringify(Array.isArray((data as { answers?: unknown }).answers) ? (data as { answers: unknown[] }).answers : []);
            element.dataset.ready = "1";
            for (const message of waiting.splice(0)) element.contentWindow?.postMessage(message, origin);
            return;
        }
        carry.back(event.data);
    });
    document.body.append(element);
    return carry;
};
