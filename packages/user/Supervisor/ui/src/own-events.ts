// STOPGAP for gofractally/psibase#2311 phase 4. Everything about it in the
// supervisor is in this file; it is entered from `registerOwnEvents` (main.ts)
// and `ownEventsTokenIs` (supervisor.ts), and deleting it means deleting
// those two calls, `Supervisor.ownEventsIdentity`, and in common-lib
// `messaging/own-events.ts` and `Supervisor.subscribeOwnEvents`.
//
// It relays the live events of ONE service, the app this supervisor is the
// frame of, to that app's page. In the end state of #2311 nothing is relayed:
// the state lives in the app's plugin, under the supervisor, and the page is
// only told that it changed. The wire format will change before then.
//
// What is enforced here, because the node does not enforce it (the user's
// query token is good for any service at the node):
//   - the service is the app of the page's origin, as the supervisor worked
//     it out; a request names no service and carries no token;
//   - the token goes to the node and nowhere else;
//   - messages are posted to the parent window with the page's origin as the
//     target, and a body whose service is not the app's is dropped.
import {
    type OwnEvents,
    buildOwnEventsMessage,
    isOwnEventsRequest,
} from "@psibase/common-lib/messaging";
import { siblingUrl } from "@psibase/common-lib/rpc";

import { type CallHandler, addCallHandler } from "./window-messaging";

/** Who a subscription is for, as `Supervisor.ownEventsIdentity` found it. */
export type OwnEventsIdentity = {
    /** The service of the page that asked. */
    app: string;
    /** That page's origin: the only place events are sent. */
    origin: string;
    /** The signed-in user's query token for `app`; none if nobody is. */
    token: string | undefined;
};

type Live = { id: string; origin: string; token?: string; socket: WebSocket };

// One page per supervisor, so one socket.
let live: Live | undefined;

const tell = (to: { id: string; origin: string }, events: OwnEvents) =>
    window.parent.postMessage(buildOwnEventsMessage(to.id, events), to.origin);

const close = (which: Live | undefined) => {
    if (!which || which !== live) return;
    live = undefined;
    which.socket.onmessage = which.socket.onclose = which.socket.onerror = null;
    which.socket.close();
    tell(which, { kind: "closed" });
};

/**
 * One binary message of the node (little-endian), without the bodies that
 * are not `service`'s:
 *
 *     [u8 0][u32 block]                              subscribed
 *     [u8 1][u32 block][u32 n][u32 size]*n [body]*n  events
 *     [u8 2][u32 block]                              reset
 *
 * A body is a packed UiEventBody, which begins with the u64 of the service
 * that emitted it. Throws on anything else.
 */
export const readOwnEvents = (data: ArrayBuffer, service: bigint): OwnEvents => {
    const view = new DataView(data);
    const kind = view.getUint8(0);
    const block = view.getUint32(1, true);
    if (kind === 0 || kind === 2) {
        if (data.byteLength !== 5) throw new Error("trailing bytes");
        return { kind: kind === 0 ? "subscribed" : "reset", block };
    }
    if (kind !== 1) throw new Error("unknown message");
    const count = view.getUint32(5, true);
    let offset = 9 + count * 4;
    if (offset > data.byteLength) throw new Error("too short");
    const bodies: Uint8Array[] = [];
    for (let i = 0; i < count; i++) {
        const size = view.getUint32(9 + i * 4, true);
        if (offset + size > data.byteLength) throw new Error("too short");
        if (size >= 8 && view.getBigUint64(offset, true) === service)
            bodies.push(new Uint8Array(data.slice(offset, offset + size)));
        offset += size;
    }
    if (offset !== data.byteLength) throw new Error("trailing bytes");
    return { kind: "events", block, bodies };
};

const open = async (id: string, { app, origin, token }: OwnEventsIdentity) => {
    // Loaded only when a page subscribes: it brings the key code with it.
    const { accountNumber } = await import("./sign-in/account-keys");
    const service = accountNumber(app);
    if (service === 0n) throw new Error(`${app} is not an account`);

    const socket = new WebSocket(
        siblingUrl(null, "x-events", "/subscribe").replace(/^http/, "ws"),
    );
    socket.binaryType = "arraybuffer";
    const mine: Live = { id, origin, token, socket };
    live = mine;
    socket.onopen = () => {
        // The token first: it says whose socket this is. Without one the
        // node sends public events only. A token the node refuses closes
        // the socket, which the page is told like any other close.
        if (token) socket.send(JSON.stringify({ token }));
        socket.send(JSON.stringify({ subscribe: [{ service: app }] }));
    };
    socket.onmessage = (message) => {
        try {
            tell(mine, readOwnEvents(message.data, service));
        } catch {
            close(mine);
        }
    };
    socket.onclose = socket.onerror = () => close(mine);
};

/**
 * The user's query token for this app as of this page's latest plugin call
 * (`undefined`: signed out). A socket signed in with another one is closed.
 *
 * GAP: this is the only way the supervisor learns of a sign-out or a change
 * of account, so one made elsewhere (another tab, the sign-in page) is not
 * seen until this page next calls a plugin, and one made by a call from this
 * page is seen at the call after it. Pages must therefore also stop and
 * subscribe again when their own current user changes.
 */
export const ownEventsTokenIs = (token: string | undefined) => {
    if (live && live.token !== token) close(live);
};

/** Takes the page's subscribe and unsubscribe requests. */
export const registerOwnEvents = (
    handlers: CallHandler[],
    identify: (callerOrigin: string) => Promise<OwnEventsIdentity>,
) =>
    addCallHandler(handlers, isOwnEventsRequest, async (msg) => {
        const { id, action } = msg.data;
        if (action === "unsubscribe") {
            if (live?.id === id) close(live);
            return;
        }
        close(live);
        try {
            await open(id, await identify(msg.origin));
        } catch (e) {
            console.error("Supervisor: own events:", e);
            tell({ id, origin: msg.origin }, { kind: "closed" });
        }
    });
