// THE OTHER NETWORK'S WINDOW, as the Add page uses it: opened on a press,
// told one thing until it answers, and closed. Two things are said to it:
// "which network are you?" (the look-up), and "connect this network there
// too" (after Connect here, for a person who has an account on both).
// Posted to only at that network's relay app's origin; only what that
// window says from that origin is read. Under the dock a framed page opens
// no window: the dock asks the person in its bar, opens it, and passes the
// messages.
import { type Connected, type Message, type Offer, newId, offerAddress, offerOrigin, readMessage } from "./talk";

/** Why there is no answer: the browser opened no window; it was closed or declined; or what the window itself said. */
export class NoAnswer extends Error {
    constructor(
        public kind: "blocked" | "closed" | "failed",
        why = "",
    ) {
        super(why || kind);
    }
}
/** What is said to the window, without the id of the exchange. */
export type Said = { type: "which" } | { type: "connect"; claim: Uint8Array; name: Uint8Array };
/** One exchange: the window of the network at `address` is opened, told `said` until it answers, and closed. */
export type Exchange = (address: string, said: Said) => Promise<Offer | Connected>;

export const REPEAT_MS = 500;

/** A window as the dock library gives one (`dock.window`). */
export type DockWindow = { post(data: unknown): void; onMessage(handler: (data: unknown) => void): () => void; close(): void; closed: Promise<void> };

const answerTo = (said: Said, id: string, data: unknown): Offer | Connected | NoAnswer | null => {
    const message: Message | null = readMessage(data);
    if (!message || message.id !== id) return null;
    if (message.type === "failed") return new NoAnswer("failed", message.why);
    if (said.type === "which" && message.type === "offered") return message;
    if (said.type === "connect" && message.type === "connected") return message;
    return null;
};

export const dockExchange =
    (open: (address: string) => Promise<DockWindow>): Exchange =>
    (address, said) =>
        new Promise((resolve, reject) => {
            const id = newId();
            const message = { relay: 1, id, ...said };
            open(offerAddress(address)).then(
                (made) => {
                    const timer = setInterval(() => made.post(message), REPEAT_MS);
                    const done = () => {
                        clearInterval(timer);
                        unhear();
                    };
                    const unhear = made.onMessage((data) => {
                        const answer = answerTo(said, id, data);
                        if (!answer) return;
                        done();
                        made.close();
                        if (answer instanceof NoAnswer) reject(answer);
                        else resolve(answer);
                    });
                    void made.closed.then(() => {
                        done();
                        reject(new NoAnswer("closed"));
                    });
                    made.post(message);
                },
                () => reject(new NoAnswer("closed")),
            );
        });

type Peer = { postMessage(message: unknown, origin: string): void; readonly closed: boolean; close(): void };
export const browserExchange =
    (
        open: (address: string) => Peer | null = (address) => window.open(address, "relay-offer") as Peer | null,
        hear: (heard: (from: unknown, origin: string, data: unknown) => void) => () => void = (heard) => {
            const listener = (event: MessageEvent) => heard(event.source, event.origin, event.data);
            window.addEventListener("message", listener);
            return () => window.removeEventListener("message", listener);
        },
    ): Exchange =>
    (address, said) =>
        new Promise((resolve, reject) => {
            const peer = open(offerAddress(address));
            if (!peer) return reject(new NoAnswer("blocked"));
            const id = newId();
            const message = { relay: 1, id, ...said };
            const origin = offerOrigin(address);
            const say = () => {
                if (peer.closed) {
                    done();
                    return reject(new NoAnswer("closed"));
                }
                peer.postMessage(message, origin);
            };
            const timer = setInterval(say, REPEAT_MS);
            const unhear = hear((from, at, data) => {
                if (from !== peer || at !== origin) return;
                const answer = answerTo(said, id, data);
                if (!answer) return;
                done();
                peer.close();
                if (answer instanceof NoAnswer) reject(answer);
                else resolve(answer);
            });
            const done = () => {
                clearInterval(timer);
                unhear();
            };
            say();
        });
