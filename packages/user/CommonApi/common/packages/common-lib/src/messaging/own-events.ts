// STOPGAP for gofractally/psibase#2311 phase 4. Delete with
// Supervisor/ui/src/own-events.ts and Supervisor.subscribeOwnEvents.
//
// A page asks the supervisor for the live events of its OWN service. The
// request names no service and carries no credential: the supervisor takes
// the service from the origin of the page that asked, and signs the node's
// socket in with the user's query token for that app, which never leaves
// the supervisor. In the end state the events do not reach the page at
// all (the plugin holds the state); the format here will change before then.

export const OWN_EVENTS_REQUEST = "OWN_EVENTS_REQUEST" as const;
export const OWN_EVENTS_MESSAGE = "OWN_EVENTS_MESSAGE" as const;

/** Page to supervisor. `id` names one subscription; a new one ends the last. */
export interface OwnEventsRequest {
    type: typeof OWN_EVENTS_REQUEST;
    id: string;
    action: "subscribe" | "unsubscribe";
}

/**
 * What the page is told, in the order the node said it:
 * - `subscribed`: events follow from the block after `block`;
 * - `events`: the events of `block`, each a packed UiEventBody, in order;
 * - `reset`: events were lost, ask again from the beginning;
 * - `closed`: nothing more will come for this subscription (the socket
 *   closed or failed, the node refused the token, the user signed out or
 *   changed, or the page asked to stop). Subscribe again to go on.
 */
export type OwnEvents =
    | { kind: "subscribed" | "reset"; block: number }
    | { kind: "events"; block: number; bodies: Uint8Array[] }
    | { kind: "closed" };

/** Supervisor to page. */
export interface OwnEventsMessage {
    type: typeof OWN_EVENTS_MESSAGE;
    id: string;
    payload: OwnEvents;
}

export const isOwnEventsRequest = (data: any): data is OwnEventsRequest =>
    !!data &&
    data.type === OWN_EVENTS_REQUEST &&
    typeof data.id === "string" &&
    (data.action === "subscribe" || data.action === "unsubscribe");

export const isOwnEventsMessage = (data: any): data is OwnEventsMessage =>
    !!data &&
    data.type === OWN_EVENTS_MESSAGE &&
    typeof data.id === "string" &&
    !!data.payload;

export const buildOwnEventsRequest = (
    id: string,
    action: OwnEventsRequest["action"],
): OwnEventsRequest => ({ type: OWN_EVENTS_REQUEST, id, action });

export const buildOwnEventsMessage = (
    id: string,
    payload: OwnEvents,
): OwnEventsMessage => ({ type: OWN_EVENTS_MESSAGE, id, payload });
