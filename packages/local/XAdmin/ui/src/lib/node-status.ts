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
