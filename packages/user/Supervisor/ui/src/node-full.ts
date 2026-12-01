// What the node says when it has no place for a socket.
//
// A node sends events to a limited number of sockets (psinode's
// --max-websockets). Past that it still answers each query asked on a new
// socket, subscribes it to nothing (a plain subscribe gets no
// `EventsSubscribed`), and closes it with this code a moment after the
// last request. What was answered stands; nothing more will come; and a
// socket opened again at once would be treated the same.

/** WebSocket close code 1013, "try again later". */
export const CLOSE_NODE_FULL = 1013;

/** Whether a socket's close says the node had no place for it. */
export const nodeIsFull = (event?: { code?: number }) =>
    event?.code === CLOSE_NODE_FULL;

/**
 * How long to wait before opening a socket to a node that said it is
 * full: 30 to 60 seconds, spread so that the pages it turned away do not
 * all come back together. `random` is in [0, 1).
 */
export const fullWaitMs = (random = Math.random()) =>
    30_000 + Math.floor(random * 30_000);
