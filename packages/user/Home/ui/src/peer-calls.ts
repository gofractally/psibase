// CALLS THROUGH THE DOCK: the optional pairing over an app's message types (rust/psibase_client_plugin/src/
// message_calls.rs). A call only DOCUMENTS the type a peer answers a request with: the request and its replies
// are envelopes with the same `id`. A module of its own: ./peer.ts asks it a few questions and would route the
// same without it.
//
// A REQUEST MAY REACH SEVERAL DESTINATIONS (every instance of the account it is sent to), so there are 0..N
// replies. THE DOCK NEVER PICKS AMONG THEM: each one that fits is handed on, labelled with the full address of who
// sent it (account and instance, by the node's word), and the app chooses.
//
// WHAT THE DOCK KEEPS, on the envelope's header alone (./peer-schema.ts says which half an envelope is):
//   - a reply is passed, out or in, only for a request that waits for it: the same app, the same id, the type
//     that call's `reply` names; coming in, from the account the request was sent to (and, where the request
//     named ONE instance, from that instance: another was never sent it), once from each instance; going out, to
//     the instance that asked, once. Any other is UNSOLICITED: a page that sends one gets the typed error
//     `unsolicited-reply`; one that arrives is dropped;
//   - a request waits `CALL_MS`, or until the page that made it closes it. After that a reply is unsolicited.
// A call is live only: nothing here is kept beyond `CALL_MS`, and the dock has no mailbox.

/** How long a request waits for its replies. */
export const CALL_MS = 15_000;
/** The most requests waiting at once, each way. */
export const MAX_CALLS = 64;

export interface PeerCalls {
    /**
     * This account's app asks `peer` (`only`: the one instance; none: all): false when that id already waits, or
     * too many do. `over`: the time is up or it was closed.
     */
    asked(app: string, peer: string, id: bigint, reply: string, only?: string, over?: () => void): boolean;
    /** A reply of type `type` arrived from `instance` of `peer`: whether a request waits for it from there. */
    replied(app: string, peer: string, instance: string, id: bigint, type: string): boolean;
    /** The request is over (its page said so, or it was not sent after all). */
    close(app: string, peer: string, id: bigint): void;
    /** `instance` of `peer` asks this account's app: false when that id already waits, or too many do. */
    owed(app: string, peer: string, instance: string, id: bigint, reply: string): boolean;
    /** This account's app answers `instance` of `peer`: whether that request waited for this type (it is then answered). */
    answering(app: string, peer: string, instance: string, id: bigint, type: string): boolean;
    reset(): void;
}

export const peerCalls = (deps: { later(run: () => void, ms: number): () => void }): PeerCalls => {
    type Asked = { reply: string; only?: string; from: Set<string>; stop(): void; over?: () => void };
    type Owed = { reply: string; stop(): void };
    const asked = new Map<string, Asked>();
    const owed = new Map<string, Owed>();
    const end = (at: string) => {
        const waits = asked.get(at);
        if (!waits) return;
        asked.delete(at);
        waits.stop();
        waits.over?.();
    };
    return {
        asked: (app, peer, id, reply, only, over) => {
            const at = `${app}|${peer}|${id}`;
            if (asked.has(at) || asked.size >= MAX_CALLS) return false;
            asked.set(at, { reply, only, from: new Set(), over, stop: deps.later(() => end(at), CALL_MS) });
            return true;
        },
        replied: (app, peer, instance, id, type) => {
            const waits = asked.get(`${app}|${peer}|${id}`);
            if (!waits || waits.reply !== type || (waits.only !== undefined && waits.only !== instance) || waits.from.has(instance)) return false;
            waits.from.add(instance);
            return true;
        },
        close: (app, peer, id) => end(`${app}|${peer}|${id}`),
        owed: (app, peer, instance, id, reply) => {
            const at = `${app}|${peer}|${instance}|${id}`;
            if (owed.has(at) || owed.size >= MAX_CALLS) return false;
            owed.set(at, { reply, stop: deps.later(() => void owed.delete(at), CALL_MS) });
            return true;
        },
        answering: (app, peer, instance, id, type) => {
            const at = `${app}|${peer}|${instance}|${id}`;
            const waits = owed.get(at);
            if (!waits || waits.reply !== type) return false;
            owed.delete(at);
            waits.stop();
            return true;
        },
        reset: () => {
            for (const waits of owed.values()) waits.stop();
            owed.clear();
            for (const at of [...asked.keys()]) end(at);
        },
    };
};
