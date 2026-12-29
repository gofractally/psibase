// THE NETWORK'S CHAIN ID, ASKED OF THE NODE ITSELF.
//
// What this origin keeps on the device is filed under the chain's id (storage-keys.ts), and the sign-in pages forget
// their session where the id is another one than the last time (sign-in/network-record.ts). An answer the browser
// kept from before, handed over in the node's place, would name a chain that may no longer be the one at this
// address. So the request says `no-store`: the browser's cache is neither read nor written, and the answer is the
// node's, now.
//
// FOR THE SAME REASON NO PAGE OF THIS ORIGIN ASKS FOR IT AHEAD (`<link rel="preload">`): that request is the
// browser's own, in the browser's own cache mode whatever the script's request says, and a browser either hands
// its answer to the script's request or asks twice. One asker, one mode. The cost: the id is asked when the script
// runs, not while the page is parsed.
import { notesOf } from "./signed-log";

/**
 * The id as `/common/chainid` answers it. The page's notes of what it sends are told it (signed-log.ts `notesOf`).
 * Rejects, with the status, where the node does not answer it.
 */
export const askChainId = async (): Promise<string> => {
    const res = await fetch("/common/chainid", { credentials: "same-origin", cache: "no-store" });
    if (!res.ok) throw new Error(`the chain id could not be read (${res.status})`);
    const id = (await res.json()) as string;
    notesOf(id);
    return id;
};
