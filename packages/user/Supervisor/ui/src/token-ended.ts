// What the node says when it no longer takes the token a socket said.
//
// A socket to the node's event service says who it reads as with a token: in
// its first message, and (the home feed's) with each query. A token ends
// (it was given up elsewhere, or the node retired it). The node then closes
// the socket with this code: after a `token` message it refuses
// (and it says no `EventsSubscribed` first), and at a query on a socket whose
// token has ended since. A socket opened again with the same token would be
// closed the same way: so it is not made again on a timer, and whoever holds
// it has the token asked for again.
//
// ONLY THE NUMBER IS READ. The words the node sends with it are the node's
// to change.

/** WebSocket close code 4401, of the range an application's own codes are in. */
export const CLOSE_TOKEN_ENDED = 4401;

/** Whether a socket's close says the node no longer takes the token the socket said. */
export const tokenEnded = (event?: { code?: number }) =>
    event?.code === CLOSE_TOKEN_ENDED;
