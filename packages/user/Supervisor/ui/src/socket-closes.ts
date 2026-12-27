// Two closes of the node's event service that are neither a lost
// connection, nor the token's end (token-ended.ts), nor a node that has no
// place (node-full.ts).
//
// 4403  THE NODE REFUSED A MESSAGE FOR WHAT THE PAGE THAT OPENED THE SOCKET
//       MAY ASK: its one rule between two apps' hosts, which it asks for
//       every message that names a service, before it looks at any token
//       (gofractally/psibase#3424). The rule goes by where the socket was
//       opened from. A socket opened again from the same place, with the
//       same subscriptions, would be closed the same way, and another token
//       changes nothing: so it is NOT MADE AGAIN, on a timer or otherwise,
//       and nobody is asked to sign in. (A message with a query in it is
//       answered 403 under the query's number instead, and the socket
//       stays: that is no close, and is read where answers are.)
//
// 1012  THE CHAIN GOES ON FROM ANOTHER BRANCH, and the node closes each
//       socket whose token it looked at in a block of the branch it left.
//       Nothing says that the token ended, and nothing is wrong with the
//       connection: it is made again, and its token is looked at against
//       the chain as it now is. Nobody is asked to sign in.
//
// ONLY THE NUMBER IS READ. The words the node sends with either are the
// node's to change; they go to the console and to no page.

/** WebSocket close code 4403, of the range an application's own codes are in. */
export const CLOSE_BETWEEN_HOSTS = 4403;

/** WebSocket close code 1012, "service restart". */
export const CLOSE_BRANCH_SWITCHED = 1012;

/** Whether a socket's close says the node refused a message for what the page that opened the socket may ask. */
export const refusedBetweenHosts = (event?: { code?: number }) =>
    event?.code === CLOSE_BETWEEN_HOSTS;

/** Whether a socket's close says the chain goes on from another branch. */
export const branchSwitched = (event?: { code?: number }) =>
    event?.code === CLOSE_BRANCH_SWITCHED;
