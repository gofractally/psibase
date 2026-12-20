// WHETHER THE PAGE IS KEPT CURRENT, AND WHEN IT READS AGAIN. No timer is set here or anywhere in the page
// (gofractally/psibase#2858; live.test.ts fails on one).
//
// The supervisor runs a small query against this page's own service on the node's event socket
// (`Supervisor.queryOwnService`) and then passes on the escrow's events that name this account as a reader
// (`stepped`, `changed`) and the public one (`agentSet`). Each tells the page that something it shows changed:
// what it read is read again. (The events are not decoded: `changed` carries only a ticket's id, and a ticket's
// amounts are the token service's rows, which the page reads through the query in any case.)
//
// AN EVENT COMES BEFORE ITS BLOCK IS DONE, and a query answers finished blocks. The page does not wait for the
// block itself: it raises its read floor to the event's block (common-lib read-floor.ts) and reads at once; every
// read then says that block to the node, and waiting for it is the host's one rule, not the page's.
//
// NOT LIVE: the node sends events to as many sockets as it allows and closed this one (`full`), the socket
// failed, or the query was refused. The page says so, with the time of what it shows, and does nothing by
// itself. It asks for the stream and reads again AT THE PERSON'S MOMENT: the page comes to the front, they go to
// another place in it, they press Check. (At a full node the host asks the node once more by itself; a page
// does not.)
import type { OwnEvents } from "../../../../CommonApi/common/packages/common-lib/src/messaging/own-events";

/** `connecting`: asked for, not answered yet. `live`: the events come. `not live`: they do not, and nothing is asked. */
export type LiveState = "connecting" | "live" | "not live";

export type LiveDeps = {
    /** Asks for the stream (`supervisor.queryOwnService` with the page's query). Returns how to stop it. */
    subscribe(onMessage: (message: OwnEvents) => void): () => void;
    /** Nothing the page reads from now on is older than `block` (common-lib `raiseReadFloor`). */
    floor(block: number): void;
    /** What the page read is read again. */
    read(): void;
    /** Told of every change of state; the state before the first is `connecting`. */
    onState(state: LiveState): void;
    /** Tells `handler` each time the page is shown to the person again (common-lib `dock.onVisibility`). Returns how to stop. */
    onShown(handler: () => void): () => void;
};

export type Live = {
    /** The person's moment (they went to another place in the page, they pressed Check): where the page is not live the stream is asked for and the page read. */
    check(): void;
    /** The page is done with it (another account, the page left). */
    stop(): void;
};

export const startLive = (deps: LiveDeps): Live => {
    let disposed = false;
    let state: LiveState = "connecting";
    let stop: (() => void) | undefined;
    /** Which stream is the one asked for: what an older one still says is dropped. */
    let asked = 0;

    const say = (next: LiveState) => {
        if (state === next) return;
        state = next;
        deps.onState(next);
    };
    const end = () => {
        asked++;
        stop?.();
        stop = undefined;
    };
    const connect = () => {
        end();
        say("connecting");
        const mine = asked;
        const stopMine = deps.subscribe((message) => {
            if (disposed || mine !== asked) return;
            switch (message.kind) {
                case "result":
                    if (message.status !== 200) {
                        end();
                        return say("not live");
                    }
                    say("live");
                    // What happened before the stream began.
                    deps.floor(message.block);
                    return deps.read();
                case "events":
                    deps.floor(message.block);
                    return deps.read();
                case "reset":
                case "gap":
                    // Events were lost: the stream is asked for again at once where it was live, and its answer
                    // reads the page again. Lost before that answer, it is left: asking in a circle is a clock.
                    if (state === "live") return connect();
                    end();
                    return say("not live");
                case "closed":
                    end();
                    return say("not live");
            }
        });
        // (Unless it was over before it began.)
        if (mine === asked) stop = stopMine;
        else stopMine();
    };
    const check = () => {
        if (disposed || state !== "not live") return;
        connect();
        deps.read();
    };

    const unshown = deps.onShown(check);
    connect();
    return {
        check,
        stop: () => {
            disposed = true;
            unshown();
            end();
        },
    };
};

/** "as of 14:05": the time of the read that is shown. */
export const asOf = (readMs: number, locale?: string, zone?: string): string =>
    `as of ${new Date(readMs).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit", hour12: false, timeZone: zone })}`;

/** Of the reads on the page (each the time it was answered; 0: not yet), the oldest; null where nothing was read. */
export const oldestRead = (times: number[]): number | null => {
    const read = times.filter((at) => at > 0);
    return read.length ? Math.min(...read) : null;
};
