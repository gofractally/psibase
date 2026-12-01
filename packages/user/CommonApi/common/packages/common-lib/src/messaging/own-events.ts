// STOPGAP for gofractally/psibase#2311 phase 4. Delete with
// Supervisor/ui/src/own-events.ts and Supervisor.queryOwnService.
//
// A page asks the supervisor to run a query against its OWN service and to
// keep it subscribed to that service's events from the block after the
// answer. The request carries the query's text and nothing else: it names no
// service and carries no credential. The supervisor takes the service from
// the origin of the page that asked, and signs the node's socket in with the
// user's query token for that app, which never leaves the supervisor. In the
// end state neither the answer nor the events reach the page (the plugin
// holds the state); the format here will change before then.

export const OWN_EVENTS_REQUEST = "OWN_EVENTS_REQUEST" as const;
export const OWN_EVENTS_MESSAGE = "OWN_EVENTS_MESSAGE" as const;

/**
 * Page to supervisor. `id` names one request; a new one ends the last.
 * `query` is the GraphQL text, posted to the page's own service.
 */
export type OwnEventsRequest = {
    type: typeof OWN_EVENTS_REQUEST;
    id: string;
} & ({ action: "query"; query: string } | { action: "stop" });

/**
 * What the page is told, in the order the node said it:
 * - `result`: the answer (HTTP `status` and `body`), read at `block`. It
 *   comes before anything else;
 * - `events`: the events of a later `block`, each a packed UiEventBody, in
 *   the order they were emitted;
 * - `reset`: events were lost (the chain switched forks), or the supervisor
 *   saw the user sign out or change. In the second case it has run the
 *   query again as whoever the user is now (as nobody, if signed out), and
 *   that `result` and its events follow under the same `id`: what came
 *   before the `reset` was the user's before;
 * - `gap`: the node could not send the events that follow the answer;
 * - `closed`: nothing more will come for this request (the socket closed or
 *   failed, the node refused the token, another request took its place, or
 *   the page asked to stop). With `full`, the node closed the socket
 *   because it sends events to as many as it allows: it answered the query
 *   first if it could (that `result` came before this and stands), it will
 *   send no events, and asked again at once it would do the same. Ask
 *   again after half a minute or more.
 * After `reset`, `gap` or `closed`, ask again to go on: a query that names
 * the user is the wrong one after a change of user.
 */
export type OwnEvents =
    | { kind: "result"; block: number; status: number; body: string }
    | { kind: "events"; block: number; bodies: Uint8Array[] }
    | { kind: "reset" | "gap"; block: number }
    | { kind: "closed"; full?: boolean };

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
    (data.action === "stop" ||
        (data.action === "query" && typeof data.query === "string"));

export const isOwnEventsMessage = (data: any): data is OwnEventsMessage =>
    !!data &&
    data.type === OWN_EVENTS_MESSAGE &&
    typeof data.id === "string" &&
    !!data.payload;

/** `query`: the text to run; none: stop. */
export const buildOwnEventsRequest = (
    id: string,
    query?: string,
): OwnEventsRequest =>
    query === undefined
        ? { type: OWN_EVENTS_REQUEST, id, action: "stop" }
        : { type: OWN_EVENTS_REQUEST, id, action: "query", query };

export const buildOwnEventsMessage = (
    id: string,
    payload: OwnEvents,
): OwnEventsMessage => ({ type: OWN_EVENTS_MESSAGE, id, payload });
