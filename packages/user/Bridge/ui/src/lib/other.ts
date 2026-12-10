// THE OTHER CHAIN'S WINDOW, as the sending page holds it (LANDING-FLOW.md;
// the design book's flow D). One window at a time: the check window of the
// provider the person is sending to. It is opened only on a press; it is
// posted to only at that provider's bridge's origin; only messages from
// that window AND that origin are read. What it answers is advice.
import { type Answer, type Ask, type Message, type Offered, type Post, type Posted, type Want, type WhichNetwork, bridgeOrigin, checkAddress, readMessage } from "./talk";

/** A window that was opened, as far as this page uses one. */
export type Peer = { postMessage(message: unknown, origin: string): void; readonly closed: boolean; focus?(): void };
/** How windows are opened and heard: the browser's, or a test's. */
export type Windows = {
    /** `gone`: called if the window, asked for, is then not opened after all (under the dock, where the person is asked first). */
    open(address: string, gone?: () => void): Peer | null;
    onMessage(heard: (from: unknown, origin: string, data: unknown) => void): () => void;
};

export const browserWindows: Windows = {
    // (One named window: a second press brings the same one forward.)
    open: (address) => window.open(address, "bridge-check") as Peer | null,
    onMessage: (heard) => {
        const listener = (event: MessageEvent) => heard(event.source, event.origin, event.data);
        window.addEventListener("message", listener);
        return () => window.removeEventListener("message", listener);
    },
};

/**
 * A window as THE DOCK LIBRARY gives one (`dock.window`, DOCK-APPS.md
 * section 7): the page never holds the window, only this.
 */
export type DockWindow = { post(data: unknown): void; onMessage(handler: (data: unknown) => void): () => void; close(): void; closed: Promise<void> };

/**
 * UNDER THE DOCK a framed page can open no window: the dock asks the
 * person in its own bar, opens it, and passes the messages. This is that
 * window as the page's `Windows`: asked for on the press, posted to once
 * it is there (what was said before is not kept: the page repeats until
 * it is heard), and what is heard is reported as from the address's own
 * origin, which is what the library guarantees. A window the person
 * declined, or that was closed, reads as closed, and `gone` is called.
 */
export const dockWindows = (ask: (address: string) => Promise<DockWindow>): Windows => {
    const hearers = new Set<(from: unknown, origin: string, data: unknown) => void>();
    return {
        open: (address, gone) => {
            const origin = new URL(address).origin;
            let made: DockWindow | null = null;
            const state = { closed: false };
            const peer: Peer = {
                get closed() {
                    return state.closed;
                },
                // (Only ever to the origin it was asked for at: the library posts there and nowhere else.)
                postMessage: (message, to) => {
                    if (to === origin && !state.closed) made?.post(message);
                },
            };
            ask(address).then(
                (opened) => {
                    made = opened;
                    const unhear = opened.onMessage((data) => hearers.forEach((heard) => heard(peer, origin, data)));
                    void opened.closed.then(() => {
                        state.closed = true;
                        unhear();
                    });
                },
                () => {
                    state.closed = true;
                    gone?.();
                },
            );
            return peer;
        },
        onMessage: (heard) => {
            hearers.add(heard);
            return () => void hearers.delete(heard);
        },
    };
};

export type Other = {
    /**
     * Opens (or brings forward) the provider's check window. False: the
     * browser opened none. `fresh`: called if the window then says it is
     * a NEW one (the browser brought no earlier window forward).
     */
    open(provider: string, fresh?: () => void, gone?: () => void): boolean;
    /**
     * A window of that provider that THIS DOCUMENT did not open (the page
     * came back from the wallet; the window is still there): when it says
     * "here", it is this page's window again, and `found` is called, once.
     */
    expect(provider: string, found: () => void): void;
    /** Whether a window of that provider is open now. */
    isOpen(provider: string): boolean;
    /** Asks until heard; the answer comes to `answered`, once. */
    ask(ask: Ask, answered: (answer: Answer) => void): void;
    /** Hands the transfer over until heard; `wanted` when the window asks for its proof; `posted` each time the window says how a press there went. */
    post(post: Post, posted: (posted: Posted) => void, wanted?: (want: Want) => void): void;
    /** Asks the window which network it is, until heard; what it says of itself comes to `offered`, once. */
    which(which: WhichNetwork, offered: (offered: Offered) => void): void;
    /** Stops everything; the window is left as it is. */
    stop(): void;
};

/** How often a message is repeated until the window says it heard: the window may still be loading, or signing in. */
export const REPEAT_MS = 700;

export const otherWindow = (windows: Windows, every: (run: () => void, ms: number) => () => void = (run, ms) => {
    const timer = window.setInterval(run, ms);
    return () => window.clearInterval(timer);
}): Other => {
    let peer: Peer | null = null;
    let provider = "";
    let repeating: (() => void) | null = null;
    let waiting: { id: string; heard: boolean; on: (message: Message) => void } | null = null;
    let expected: (() => void) | null = null;
    let onFresh: (() => void) | null = null;
    const origin = () => bridgeOrigin(provider);
    const quiet = () => {
        repeating?.();
        repeating = null;
    };
    const unhear = windows.onMessage((from, at, data) => {
        // A WINDOW THIS PAGE EXPECTS (it was opened before the page left for the wallet): taken back from its
        // own "here", which the browser says came from that origin.
        if (expected && (!peer || peer.closed) && provider && at === origin() && readMessage(data)?.type === "here" && from && typeof (from as Peer).postMessage === "function") {
            peer = from as Peer;
            const found = expected;
            expected = null;
            found();
            return;
        }
        // Only the window this page opened, and only at the origin it was opened at.
        if (!peer || from !== peer || at !== origin()) return;
        const message = readMessage(data);
        if (message?.type === "fresh") {
            const said = onFresh;
            onFresh = null;
            return said?.();
        }
        if (!message || !waiting || message.id !== waiting.id) return;
        if (message.type === "heard") {
            waiting.heard = true;
            quiet();
        } else if (message.type === "offered") {
            quiet();
            const on = waiting.on;
            waiting = null;
            on(message);
        } else if (message.type === "answer") {
            quiet();
            const on = waiting.on;
            waiting = null;
            on(message);
        } else if (message.type === "want") {
            // (The window asks for the proof: the caller posts again, the same id, with it.)
            quiet();
            waiting.on(message);
        } else if (message.type === "posted") {
            // (Each time: pressed too early there, it is pressed again later.)
            quiet();
            waiting.on(message);
        }
    });
    const say = (message: Ask | Post | WhichNetwork, on: (message: Message) => void) => {
        quiet();
        waiting = { id: message.id, heard: false, on };
        const once = () => {
            if (peer && !peer.closed) peer.postMessage(message, origin());
        };
        once();
        repeating = every(once, REPEAT_MS);
    };
    return {
        open(to, fresh, gone) {
            if (peer && !peer.closed && provider === to) {
                peer.focus?.();
                return true;
            }
            quiet();
            waiting = null;
            expected = null;
            onFresh = fresh ?? null;
            provider = to;
            peer = windows.open(checkAddress(to), gone);
            return !!peer;
        },
        expect(to, found) {
            if (peer && !peer.closed && provider === to) return found();
            quiet();
            waiting = null;
            peer = null;
            provider = to;
            expected = found;
        },
        isOpen: (to) => !!peer && !peer.closed && provider === to,
        ask: (ask, answered) => say(ask, (message) => message.type === "answer" && answered(message)),
        which: (which, offered) => say(which, (message) => message.type === "offered" && offered(message)),
        post: (post, posted, wanted) =>
            say(post, (message) => {
                if (message.type === "posted") posted(message);
                else if (message.type === "want") wanted?.(message);
            }),
        stop() {
            quiet();
            waiting = null;
            expected = null;
            unhear();
        },
    };
};
