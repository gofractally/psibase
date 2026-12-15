// WHAT A NODE WITH NO CHAIN IS DOING, for the banner at the top of the admin
// pages (src/components/status-banner.tsx). The node says `needgenesis`
// while it has no block: that is a node nobody has done anything with, and
// it is also a node that was told a moment ago to join a network and has
// not been sent its first block yet. The two are told apart by the node's
// configured peers, which a join writes before it is answered
// (src/hooks/use-connect.ts).
//
// Nothing here reads `window` (test/node-status.test.mjs).

export type WithoutChain =
    /** Nobody has made or joined a network: "create one or join one". */
    | { state: "nothing" }
    /** It is set to join through these peers and has none of the chain's blocks yet. */
    | { state: "joining"; peers: string[] }
    /** The node's configuration has not been read yet: nothing can be said. */
    | { state: "unknown" };

/** `peers`: the node's configured peers; undefined while the page has not read them. */
export const withoutChain = (peers: readonly string[] | undefined): WithoutChain =>
    peers === undefined
        ? { state: "unknown" }
        : peers.length > 0
          ? { state: "joining", peers: [...peers] }
          : { state: "nothing" };

// WHERE THE ADMIN LANDS, as the pages are loaded (src/routing.tsx). On a node nobody has made or joined a network
// with, that is the choice, "Create network" or "Join network", whatever address the browser came with: the
// address may be one it kept from a chain that ran at this address before (a restored tab, a completed address:
// `#/dashboard`), and the dashboard of a node with no chain is a warning and nothing else. The page itself stores
// no place: there is nothing to key by chain or to drop. Decided ONCE for a load: from the choice the admin may
// still go to Setup, Peers or Logs, which a node with no chain has.

/** What the node says of its chain, as far as the page has read it. */
export type ChainStanding = "chain" | WithoutChain["state"];
export const chainStanding = (status: readonly string[] | undefined, peers: readonly string[] | undefined): ChainStanding =>
    status === undefined ? "unknown" : status.includes("needgenesis") ? withoutChain(peers).state : "chain";

/** The pages that make or join a chain. */
export const CHOICE = "/setup";
/**
 * Where a load at `path` is sent instead, if anywhere. `unknown`: nothing is decided yet (the caller asks again
 * when the node has answered).
 */
export const landingFor = (standing: ChainStanding, path: string): string | undefined =>
    standing === "nothing" && path !== CHOICE && !path.startsWith(`${CHOICE}/`) ? CHOICE : undefined;
