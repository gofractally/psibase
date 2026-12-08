// A SPIKE, off unless switched on (`?one=1` once, kept in this origin's
// storage; `?one=0` turns it off): ONE SUPERVISOR FOR EVERY APP, held by
// the dock (gofractally/psibase#2444).
//
// Today each app's page makes its own hidden frame of the supervisor's
// host (`supervisor.<network>/host.html`) and speaks to it; the frame reads
// the app from the origin of the window that posted. Here the dock holds
// the one frame, and an app's page in the dock speaks to ITS PARENT (the
// dock) instead. The dock carries each message to the frame on a channel
// it opened AS THE VIEW OF THAT APP: it names the app, by the window it
// created for it. That is the allowance the supervisor makes for the
// network's terminal page (Supervisor host/shell.ts), extended to the dock.
//
// WHAT THE DOCK CARRIES, and nothing else:
//   app → supervisor: `open`, `call`, `close`, `network-name`. The app a
//     channel is for is the dock's word (`view`), never the page's: a
//     `view` a page sends is dropped, and a page's channel is renamed
//     `<app>:<its own name>` so that no page can name another's.
//   supervisor → app: `state`, `reply`, `event`, `network-name`, to the
//     window of the app the channel was opened for, at that app's origin.
// What a page asks of the frame itself is not carried: in the dock the
// account is the dock's. `session` and `accounts` the dock answers itself
// (who it is signed in as: the one account for every app here), so that a
// page with an account menu does not start the legacy supervisor to ask;
// `sign-out` and `switch-intent` are not answered (the page's library asks
// the dock for those rounds: common-lib account.ts).

const REQUEST = "CLIENT_PLUGIN_REQUEST";
const MESSAGE = "CLIENT_PLUGIN_MESSAGE";
const READY = "CLIENT_HOST_READY";
const PROTOCOL = 1;
const KEY = "home.one-supervisor";

/** Whether the spike is on in this browser. */
export const oneSupervisor = (): boolean => {
    try {
        const asked = new URLSearchParams(location.search).get("one");
        if (asked === "1") localStorage.setItem(KEY, "1");
        if (asked === "0") localStorage.removeItem(KEY);
        return localStorage.getItem(KEY) === "1";
    } catch {
        return false;
    }
};

type Carried = "open" | "call" | "close" | "network-name";
const CARRIED: ReadonlySet<string> = new Set<Carried>(["open", "call", "close", "network-name"]);
const BACK: ReadonlySet<string> = new Set(["state", "reply", "event", "network-name"]);

export interface One {
    /** A message of an app's page (known by its window) that is one of the supervisor's requests. `true`: it was one. */
    from(app: string, data: unknown): boolean;
    /** The app's frame is gone: its channels are closed. */
    gone(app: string): void;
}

/**
 * The one frame. `origin`: the supervisor's; `tell(app, message)`: posts to
 * the window of `app`, at that app's origin; `who()`: the dock's account.
 */
export const startOne = (origin: string, tell: (app: string, message: object) => void, who: () => string | null): One => {
    const element = document.createElement("iframe");
    element.src = `${origin}/host.html`;
    element.hidden = true;
    element.title = "";
    let ready = false;
    const waiting: object[] = [];
    /** The channel as the frame knows it → the app it was opened for and the page's own name for it. */
    const channels = new Map<string, { app: string; own: string }>();
    const post = (message: object) => {
        if (ready) element.contentWindow?.postMessage(message, origin);
        else waiting.push(message);
    };
    window.addEventListener("message", (event: MessageEvent) => {
        if (event.source !== element.contentWindow || event.origin !== origin || !event.data) return;
        const data = event.data as { type?: unknown; protocol?: unknown; channel?: unknown; payload?: { kind?: unknown } };
        if (data.type === READY) {
            if (data.protocol !== PROTOCOL || ready) return;
            ready = true;
            for (const message of waiting.splice(0)) element.contentWindow?.postMessage(message, origin);
            return;
        }
        if (data.type !== MESSAGE || typeof data.channel !== "string" || !data.payload || typeof data.payload.kind !== "string") return;
        const channel = channels.get(data.channel);
        if (!channel || !BACK.has(data.payload.kind)) return;
        tell(channel.app, { type: MESSAGE, channel: channel.own, payload: data.payload });
    });
    document.body.append(element);
    return {
        from(app, data) {
            const m = data as { type?: unknown; channel?: unknown; action?: unknown; id?: unknown; method?: unknown; args?: unknown; as?: unknown } | null;
            if (!m || m.type !== REQUEST) return false;
            if (typeof m.channel !== "string" || m.channel.length > 64 || typeof m.action !== "string") return true;
            // The dock's own answers: who is signed in here, for every app.
            if ((m.action === "session" || m.action === "accounts") && typeof m.id === "number") {
                const user = who();
                tell(app, { type: MESSAGE, channel: m.channel, payload: m.action === "session" ? { kind: "session", id: m.id, user, accounts: user ? [user] : [] } : { kind: "accounts", id: m.id, accounts: user ? [user] : [] } });
                return true;
            }
            if (!CARRIED.has(m.action)) return true;
            const channel = `${app}:${m.channel}`;
            if (m.action === "open") {
                if (channels.has(channel)) return true;
                channels.set(channel, { app, own: m.channel });
                // THE APP IS THE DOCK'S WORD: the window this message came from is the one made for `app`.
                post({ type: REQUEST, channel, action: "open", view: app });
            } else if (!channels.has(channel)) return true;
            else if (m.action === "call") {
                if (typeof m.id !== "number" || typeof m.method !== "string" || typeof m.args !== "string") return true;
                post({ type: REQUEST, channel, action: "call", id: m.id, method: m.method, args: m.args, ...(typeof m.as === "string" ? { as: m.as } : {}) });
            } else if (m.action === "network-name") {
                if (typeof m.id === "number") post({ type: REQUEST, channel, action: "network-name", id: m.id });
            } else {
                channels.delete(channel);
                post({ type: REQUEST, channel, action: "close" });
            }
            return true;
        },
        gone(app) {
            for (const [channel, of] of [...channels])
                if (of.app === app) {
                    channels.delete(channel);
                    post({ type: REQUEST, channel, action: "close" });
                }
        },
    };
};
