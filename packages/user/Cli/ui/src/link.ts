// This page's side of the supervisor's frame: the host of client plugins
// (packages/user/Supervisor/ui/src/host). The messages are common-lib's
// (messaging/client-plugin.ts), written out here so that the page needs
// nothing of the library: it holds no credential and opens no connection
// of its own to an app's service.
//
// THE ONE THING THIS PAGE MAY DO THAT NO OTHER MAY: open a channel as the
// view of an app it names (`view`). The supervisor's frame allows it for
// the origin of the account `cli` and refuses it from every other
// (Supervisor host/shell.ts). The page uses it for exactly one thing:
// carrying what an app's own terminal view sends to that app's own plugin.

const REQUEST = "CLIENT_PLUGIN_REQUEST";
const MESSAGE = "CLIENT_PLUGIN_MESSAGE";
const READY = "CLIENT_HOST_READY";
const PROTOCOL = 1;

export type State = { status: string; reason: string; user: string; service: string; session: number };
export type Handlers = {
    state?(state: State): void;
    reply?(id: number, ok: boolean, text: string): void;
    event?(name: string, json: string): void;
    present?(route: string, request: string): void;
    /** The host asks this page (the user's own files). */
    ask?(id: number, method: string, json: string): void;
    /** One answer of the live query `id`: what it selects, packed, and as of when. More follow, until its end. */
    live?(id: number, answer: { block: number; pending: boolean; followed: boolean; answer: Uint8Array }): void;
    /** The live query `id` is over: its plugin ended it (no `why`), or why. */
    liveEnd?(id: number, why?: string): void;
};
export interface Channel {
    call(id: number, method: string, args: string): void;
    /** Opens the live query `query` (its bytes, as the view gave them) on the view's own app's plugin, as `id`. */
    live(id: number, query: Uint8Array): void;
    /** Lets go of the live query `id`: nothing more of it is heard. */
    liveStop(id: number): void;
    answer(id: number, ok: boolean, json: string): void;
    /** What the frame or the host answers by `id`: `accounts`, the app's terminal view (`view-module`), which apps have one (`views`). */
    ask(action: "accounts" | "view-module" | "views", more?: Record<string, unknown>): Promise<Record<string, unknown> | undefined>;
}
export interface Link {
    /** A channel as the view of `view`; none named: this page's own (for the frame's own answers). */
    open(view: string | undefined, handlers: Handlers): Channel;
}

/** The network's root host (with its port), from this page's own. */
export const rootHost = (host: string = window.location.host) => host.split(".").slice(1).join(".");
/** An app's address on this network. */
export const siblingUrl = (app: string, path = "/", here: { protocol: string; host: string } = window.location) => `${here.protocol}//${app}.${rootHost(here.host)}${path}`;

/**
 * IN THE DOCK, whether this page is to wait instead of starting: the dock runs every app as ITS account (the
 * supervisor there is the dock's one), and this page's own host says the terminal is entered as somebody else, as
 * nobody, or could not say. The dock says so over this page, with the one press that enters the terminal as that
 * account, and the page is loaded again when that is done. Started all the same, this page would run as one
 * account while every screen's plugin answered as another: it would load itself again and then say that the
 * session is over, under the dock's note.
 */
export const waitsForDock = (hello: { account?: string | null } | null | undefined, who: string | null | undefined): boolean => !!hello && typeof hello.account === "string" && hello.account !== "" && who !== hello.account;

/**
 * The supervisor's host-only frame, once it has said it is ready.
 *
 * IN THE DOCK (`viaDock`: the dock said it holds the one supervisor for every app; common-lib dock.ts decides
 * whether this page is in the dock, by the browser's word) this page makes NO frame: the same requests go to its
 * parent, the dock, at the dock's origin, and the dock carries them to its one frame of the supervisor's host,
 * marked as the terminal page's (packages/user/Home/ui/src/carry.ts). What comes back is taken only from the
 * parent's window at the dock's origin.
 */
export const connect = (doc: Document = document, win: Window = window, here: { protocol: string; host: string } = win.location, viaDock = false): Promise<Link> =>
    new Promise((resolve, reject) => {
        const origin = new URL(siblingUrl(viaDock ? "home" : "supervisor", "/", here)).origin;
        const element = viaDock ? undefined : doc.createElement("iframe");
        if (element) {
            element.src = `${origin}/host.html`;
            element.style.display = "none";
        }
        const target = () => (element ? element.contentWindow : win.parent);
        const channels = new Map<string, { handlers: Handlers; asked: Map<number, (payload: Record<string, unknown>) => void> }>();
        const post = (channel: string, request: Record<string, unknown>) => target()?.postMessage({ type: REQUEST, channel, ...request }, origin);
        let lastAsk = 1 << 30;
        const timer = setTimeout(() => reject(new Error("the network's supervisor did not answer")), 20000);
        const link = (): Link => ({
                    open(view, handlers) {
                        const channel = crypto.randomUUID();
                        const asked = new Map<number, (payload: Record<string, unknown>) => void>();
                        channels.set(channel, { handlers, asked });
                        post(channel, { action: "open", ...(view === undefined ? {} : { view }) });
                        return {
                            call: (id, method, args) => post(channel, { action: "call", id, method, args }),
                            live: (id, query) => post(channel, { action: "live", id, query }),
                            liveStop: (id) => post(channel, { action: "live-stop", id }),
                            answer: (id, ok, json) => post(channel, { action: "host-answer", id, ok, json }),
                            ask: (action, more = {}) =>
                                new Promise((answered) => {
                                    const id = ++lastAsk;
                                    asked.set(id, answered);
                                    setTimeout(() => asked.delete(id) && answered(undefined), 30000);
                                    post(channel, { action, id, ...more });
                                }),
                        };
                    },
                });
        // (In the dock nothing is awaited: the dock's frame of the supervisor is up, or the dock keeps what is sent until it is.)
        if (viaDock) {
            clearTimeout(timer);
            resolve(link());
        }
        win.addEventListener("message", (event: MessageEvent) => {
            if (event.source !== target() || event.origin !== origin || !event.data) return;
            const data = event.data;
            if (data.type === READY) {
                if (viaDock) return;
                clearTimeout(timer);
                if (data.protocol !== PROTOCOL) return reject(new Error("the network's supervisor speaks another protocol than this page"));
                return resolve(link());
            }
            if (data.type !== MESSAGE || typeof data.channel !== "string" || !data.payload) return;
            const channel = channels.get(data.channel);
            if (!channel) return;
            const p = data.payload;
            if (p.kind === "state") channel.handlers.state?.(p.state);
            else if (p.kind === "reply") channel.handlers.reply?.(p.id, p.ok === true, p.ok === true ? p.json : String(p.message));
            else if (p.kind === "event") channel.handlers.event?.(p.name, p.json);
            else if (p.kind === "present") channel.handlers.present?.(p.route, p.request);
            else if (p.kind === "host-ask") channel.handlers.ask?.(p.id, p.method, p.json);
            else if (p.kind === "live") channel.handlers.live?.(p.id, { block: p.block, pending: p.pending === true, followed: p.followed === true, answer: p.answer });
            else if (p.kind === "live-end") channel.handlers.liveEnd?.(p.id, typeof p.message === "string" ? p.message : undefined);
            else if (typeof p.id === "number") {
                const answered = channel.asked.get(p.id);
                channel.asked.delete(p.id);
                answered?.(p);
            }
        });
        if (element) doc.body.appendChild(element);
    });
