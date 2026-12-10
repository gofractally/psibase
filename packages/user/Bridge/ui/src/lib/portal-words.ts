// THE TOKEN BRIDGE'S FRONT PAGE'S WORDS, in one table. The other side is
// a NETWORK everywhere. The networks themselves (their cards, how each is
// secured, adding one) are the relay app's page's: here a network is a
// name in a line, and where a token goes.
import type { Network, NetworkToken } from "./plugin";

export const NETWORK = "network";
export const NETWORKS = "networks";

export const YOUR_ADDRESS = "Your address";
export const COPY = "Copy";
export const COPIED = "Copied";
export const addressOf = (account: string, domain: string) => `${account}@${domain}`;

/** What a network is called: the name it confirmed here; else the address this device has for it. */
export const NO_NAME_YET = `Unnamed ${NETWORK}`;
/** (Another network's own words: one line of text, cut to a length.) */
export const cardName = (network: Pick<Network, "name" | "provider"> & { display_name?: string }) => (network.display_name ?? "").replace(/\s+/g, " ").trim().slice(0, 60) || network.name || network.provider || NO_NAME_YET;
/** A network's mark until it has a proven picture: its first letter. */
export const markOf = (network: Pick<Network, "name" | "provider"> & { display_name?: string }) => (cardName(network) === NO_NAME_YET ? "?" : cardName(network)).slice(0, 1).toUpperCase();
/** Relay says the connection can be used. */
export const canSend = (network: Pick<Network, "status">) => network.status !== "proposed";

// ---- the Token Bridge's own front page ----

export const TITLE = "Token Bridge";
export const SEND_TO = "You can send to";
export const NO_NETWORKS_LINE = `No ${NETWORK} to send to yet.`;
export const MANAGE = `Manage ${NETWORKS}`;
export const TOKENS_TITLE = "Tokens";
export const NO_TOKENS = "No token has crossed yet. Yours can be the first.";
export const tokenWhere = (token: NetworkToken, network: string) => (token.received_here ? `from ${network}` : `to ${network}`);
/** A token's figures, as small tiles: a label over a figure. */
export const tokenTiles = (token: NetworkToken): [string, string][] => [
    [token.received_here ? "Issued here" : "Held here", token.standing],
    ["Transfers", String(Number(token.sent) + Number(token.received))],
    ["Moved", token.received_here ? token.received_amount : token.sent_amount],
];
/** No relay to the network a person typed (the owner's words, with this page's word for the other side). */
export const NO_RELAY = `No relay exists to this ${NETWORK}. Would you like to create one?`;
export const CREATE = "Create";
export const RELAY_NOT_READY = `The relay to this ${NETWORK} is not in use.`;
/** The relay app's own page for a network to be added, on this network, the address filled in (a visit with no request behind it). */
export const relayAdd = (address: string) => `/add?${new URLSearchParams({ address })}`;
/** A picture as the plugin answers it (`logo`), as an address a page can draw; "" for no bytes or a kind that is no picture. */
export const pictureOf = (logo: { image?: string; content_type?: string } | null | undefined): string => {
    const pairs = logo?.image?.match(/[0-9a-fA-F]{2}/g) ?? [];
    if (!pairs.length || !["image/png", "image/jpeg", "image/webp"].includes(logo?.content_type ?? "")) return "";
    let text = "";
    for (const pair of pairs) text += String.fromCharCode(parseInt(pair, 16));
    return `data:${logo!.content_type};base64,${btoa(text)}`;
};
/** THE MARK'S COLOUR, made from an id (a network's, or a token's name): the same everywhere, as on the relay app's page. */
export const HUES = ["bg-sky-600", "bg-emerald-600", "bg-violet-600", "bg-amber-600", "bg-rose-600", "bg-teal-600", "bg-indigo-600", "bg-fuchsia-600"] as const;
export const hueOf = (chain: string) => HUES[(parseInt(chain.slice(0, 6) || "0", 16) || 0) % HUES.length];
export const hueOfName = (name: string) => HUES[Array.from(name).reduce((sum, letter) => sum + letter.charCodeAt(0), 0) % HUES.length];
