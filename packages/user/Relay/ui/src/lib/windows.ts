// THE OTHER NETWORK'S WINDOW, as the Add page uses it: opened on a press,
// asked which network it is until it answers, and closed. Posted to only
// at that network's relay app's origin; only what that window says from
// that origin is read. Under the dock a framed page opens no window: the
// dock asks the person in its bar, opens it, and passes the messages.
import { type Offer, newId, offerAddress, offerOrigin, readMessage } from "./talk";

/** Why there is no answer: the browser opened no window; it was closed or declined; or what the window itself said. */
export class NoAnswer extends Error {
    constructor(
        public kind: "blocked" | "closed" | "failed",
        why = "",
    ) {
        super(why || kind);
    }
}
export type Asker = (address: string) => Promise<Pick<Offer, "claim" | "name" | "logo">>;

export const REPEAT_MS = 500;

/** A window as the dock library gives one (`dock.window`). */
export type DockWindow = { post(data: unknown): void; onMessage(handler: (data: unknown) => void): () => void; close(): void; closed: Promise<void> };

export const dockAsker =
    (open: (address: string) => Promise<DockWindow>): Asker =>
    (address) =>
        new Promise((resolve, reject) => {
            const id = newId();
            open(offerAddress(address)).then(
                (made) => {
                    const timer = setInterval(() => made.post({ relay: 1, type: "which", id }), REPEAT_MS);
                    const done = () => {
                        clearInterval(timer);
                        unhear();
                    };
                    const unhear = made.onMessage((data) => {
                        const message = readMessage(data);
                        if (!message || message.id !== id || message.type === "which") return;
                        done();
                        made.close();
                        if (message.type === "offered") resolve({ claim: message.claim, name: message.name, logo: message.logo });
                        else reject(new NoAnswer("failed", message.why));
                    });
                    void made.closed.then(() => {
                        done();
                        reject(new NoAnswer("closed"));
                    });
                    made.post({ relay: 1, type: "which", id });
                },
                () => reject(new NoAnswer("closed")),
            );
        });

type Peer = { postMessage(message: unknown, origin: string): void; readonly closed: boolean; close(): void };
export const browserAsker =
    (
        open: (address: string) => Peer | null = (address) => window.open(address, "relay-offer") as Peer | null,
        hear: (heard: (from: unknown, origin: string, data: unknown) => void) => () => void = (heard) => {
            const listener = (event: MessageEvent) => heard(event.source, event.origin, event.data);
            window.addEventListener("message", listener);
            return () => window.removeEventListener("message", listener);
        },
    ): Asker =>
    (address) =>
        new Promise((resolve, reject) => {
            const peer = open(offerAddress(address));
            if (!peer) return reject(new NoAnswer("blocked"));
            const id = newId();
            const origin = offerOrigin(address);
            const say = () => {
                if (peer.closed) {
                    done();
                    return reject(new NoAnswer("closed"));
                }
                peer.postMessage({ relay: 1, type: "which", id }, origin);
            };
            const timer = setInterval(say, REPEAT_MS);
            const unhear = hear((from, at, data) => {
                if (from !== peer || at !== origin) return;
                const message = readMessage(data);
                if (!message || message.id !== id || message.type === "which") return;
                done();
                peer.close();
                if (message.type === "offered") resolve({ claim: message.claim, name: message.name, logo: message.logo });
                else reject(new NoAnswer("failed", message.why));
            });
            const done = () => {
                clearInterval(timer);
                unhear();
            };
            say();
        });
