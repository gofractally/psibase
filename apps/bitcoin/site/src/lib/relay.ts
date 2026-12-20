// THE BITCOIN RELAY, as the Relay screen shows it: the block headers the
// relay has, and which of them a proof may name. It is another app's
// (`btcrelay`), whose own plugin says it; this app's plugin hands that
// answer on (src/queries/relay.graphql), and the page reads nothing of it
// by itself.
//
// (Pure: the answer's types and what the screen makes of them.)
import type { RelayData } from "@/generated/relay.pql";

/** The relay: its state, and the newest blocks of the chain it selected. */
export type Relay = NonNullable<RelayData["relay"]>;
/** One of those blocks. */
export type RelayBlock = Relay["blocks"][number];

/**
 * The blocks a proof may name: from the relay's trusted block to the newest
 * block that is deep enough. Undefined: none is yet.
 */
export const provableRange = (relay: Pick<Relay, "first" | "height" | "required">): { from: number; to: number } | undefined => {
    const to = relay.height - Math.max(relay.required, 1) + 1;
    return to >= relay.first ? { from: relay.first, to } : undefined;
};

/** How many headers the relay keeps: every one from its trusted block on. */
export const headersKept = (relay: Pick<Relay, "first" | "height">) => Math.max(relay.height - relay.first + 1, 0);

/** "Blocks 11 to 25", "Block 11", or "None yet". */
export const provableText = (relay: Pick<Relay, "first" | "height" | "required">) => {
    const range = provableRange(relay);
    if (!range) return "None yet";
    const n = (height: number) => height.toLocaleString("en");
    return range.from === range.to ? `Block ${n(range.from)}` : `Blocks ${n(range.from)} to ${n(range.to)}`;
};

/** What the screen says of one block's standing: "Proof may name it", or how many blocks it still waits for. */
export const blockProofText = (block: Pick<RelayBlock, "confirmations" | "provable" | "height">, relay: Pick<Relay, "first" | "required">) => {
    if (block.provable) return "Proof may name it";
    if (block.height < relay.first) return "Before the trusted block";
    const more = Math.max(relay.required - block.confirmations, 1);
    return `${more} more block${more === 1 ? "" : "s"}`;
};

/**
 * A block's hash, short: a Bitcoin block's hash begins with zeros (its
 * proof of work), so what tells two apart is its end.
 */
export const shortId = (id: string) => (id.length > 20 ? `${id.slice(0, 6)}…${id.slice(-10)}` : id);
