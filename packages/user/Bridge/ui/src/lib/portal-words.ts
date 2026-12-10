// THE FRONT PAGE'S WORDS, in one table. The other side of a connection is
// called a NETWORK everywhere here (the owner's sketch said "chain": to
// change the word, change `NETWORK` / `NETWORKS` and read the sentences
// below once). No word of the machinery appears: what secures a
// connection is said as who stands behind it.
import type { Network, NetworkToken, Offered } from "./plugin";

export const NETWORK = "network";
export const NETWORKS = "networks";

export const WELCOME = "Welcome to Psibase Bridge";
export const WELCOME_LINE = `Send and receive tokens between this ${NETWORK} and other psibase ${NETWORKS}.`;
export const HISTORY_BUTTON = "History";
export const SEND_BUTTON = "Send";
export const YOUR_ADDRESS = "Your address";
export const COPY = "Copy";
export const COPIED = "Copied";
export const ADDRESS_HELP = `Give this to someone on another ${NETWORK}: they type it in “To” and the tokens arrive here for you.`;
export const SIGN_IN_FOR_ADDRESS = "Sign in to see your address, send, and see what arrived for you.";
export const SIGN_IN = "Sign in";
export const addressOf = (account: string, domain: string) => `${account}@${domain}`;

export const connectedTitle = (count: number) => `Connected ${NETWORKS} (${count})`;
export const ADD_BUTTON = `Add a ${NETWORK}`;
export const NONE_YET = `No ${NETWORKS} are connected yet.`;
export const CONNECT_FIRST = "Connect the first one";
export const COULD_NOT_READ = `The ${NETWORKS} could not be read. Try again.`;
export const DETAILS = "Details";
export const BACK_TO_BRIDGE = "Bridge";

/** What a network is called on its card: the name it confirmed here; else the address this device has for it; else that it has none yet. */
export const NO_NAME_YET = `A ${NETWORK} with no confirmed name yet`;
export const cardName = (network: Pick<Network, "name" | "provider">) => network.name || network.provider || NO_NAME_YET;
/** What a network's own page is addressed by: its name where it is the only one of that name, else its id (never shown as a label). */
export const networkKey = (network: Pick<Network, "name" | "same_name" | "chain">) => (network.name && !network.same_name ? network.name : network.chain);
export const findNetwork = (networks: Network[], key: string) => networks.find((n) => networkKey(n) === key) ?? networks.find((n) => n.chain === key);
/** The mark on a card: the first letter of what it is called. Never a picture fetched from the other network: nothing confirms one. */
export const markOf = (network: Pick<Network, "name" | "provider">) => (network.name || network.provider || "?").slice(0, 1).toUpperCase();
export const reachedAt = (provider: string) => (provider ? `Reached at ${provider}` : "");

export const STATUS = {
    connected: "Connected · secured by its block producers",
    "one-producer": "Connected · rests on one block producer",
    proposed: `Proposed · waiting for this ${NETWORK}'s block producers`,
} as const;
export const STATUS_HELP = {
    connected: `What this ${NETWORK} accepts from it is signed by a large share of its block producers, and this ${NETWORK}'s own block producers accepted the connection.`,
    "one-producer": `What this ${NETWORK} accepts from it rests on the word of any one of its block producers. Treat it as you would treat that one operator.`,
    proposed: `Someone connected it here. Tokens move only after this ${NETWORK}'s block producers accept it, which they do on their own schedule. Nothing you send is at risk meanwhile: nothing can be sent yet.`,
} as const;
export const statusOf = (network: Pick<Network, "status">) => STATUS[network.status as keyof typeof STATUS] ?? STATUS.proposed;
export const statusHelp = (network: Pick<Network, "status">) => STATUS_HELP[network.status as keyof typeof STATUS_HELP] ?? STATUS_HELP.proposed;
export const canSend = (network: Pick<Network, "status" | "provider">) => network.status !== "proposed";

/** A token's line on a card: which way it went and what stands behind it now. */
export const tokenLine = (token: NetworkToken) =>
    token.received_here ? `Received here · ${token.token_name} · ${token.standing} issued here` : `Sent there · ${token.token_name} · ${token.standing} held here`;
const plural = (count: string, one: string, many: string) => `${count} ${count === "1" ? one : many}`;
export const transfersLine = (network: Pick<Network, "sent" | "received">) =>
    network.sent === "0" && network.received === "0" ? "No transfers yet" : `${plural(network.sent, "transfer", "transfers")} sent there · ${network.received} received`;
export const todayLine = (token: NetworkToken) => {
    const parts = [token.sent_today !== "0" ? `${token.sent_amount_today} sent` : "", token.received_today !== "0" ? `${token.received_amount_today} received` : ""].filter(Boolean);
    return parts.length ? `Today: ${parts.join(", ")}` : "";
};
export const SAME_NAME_WARNING = `Another ${NETWORK} known here calls itself the same. Check the address before you send: a name alone does not tell them apart.`;
export const confirmedOn = (network: Pick<Network, "name" | "name_time">) =>
    network.name && network.name_time ? `It confirmed its name on ${new Date(network.name_time * 1000).toISOString().slice(0, 10)}.` : "";
/** When this network last heard from it, to the minute, in the reader's own time zone as their device writes dates. */
export const lastUpdate = (network: Pick<Network, "name" | "provider" | "last_update">, write: (seconds: number) => string = (seconds) => new Date(seconds * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })) =>
    network.last_update ? `Last update from ${network.name || network.provider || `that ${NETWORK}`}: ${write(network.last_update)}.` : "";
export const followed = (changes: number) =>
    changes === 0 ? "Its block producers have not changed since it started." : `This ${NETWORK} has followed ${changes} change${changes === 1 ? "" : "s"} of its block producers.`;
/** Of a network not connected yet: what it says of itself. */
export const changedSince = (changes: number) =>
    changes === 0 ? "Its block producers have not changed since it started." : `Its block producers have changed ${changes} time${changes === 1 ? "" : "s"} since it started.`;
export const NO_ADDRESS_HERE = `This device has no address for it yet. To send, type its address in “To” once: it is remembered.`;
export const NOT_FOUND = `There is no such ${NETWORK} here.`;

/** The columns of a network's own page. */
export const TABLE = { token: "Token", direction: "Direction", issuer: "Issued there by", standing: "Now", moved: "Moved", transfers: "Transfers" } as const;
export const directionOf = (token: NetworkToken) => (token.received_here ? "Received here" : "Sent there");
export const standingOf = (token: NetworkToken) => `${token.standing} ${token.received_here ? "issued here" : "held here"}`;
export const movedOf = (token: NetworkToken) => {
    const back = token.returned !== "0" ? ` (${token.returned_amount} came back)` : "";
    return `${token.sent_amount} sent${back} · ${token.received_amount} received`;
};
export const transfersOf = (token: NetworkToken) => `${token.sent} sent · ${token.received} received`;
export const issuerThere = (token: NetworkToken) => (token.received_here ? (token.home_issuer ? `@${token.home_issuer}${token.home_name ? ` (as ${token.home_name})` : ""}` : "not said yet") : "issued on this network");

// ---- adding a network ----

export const ADD_TITLE = `Add a ${NETWORK}`;
export const ADD_INTRO = `Connect another psibase ${NETWORK} so that tokens can move between it and this one.`;
export const STEP_1 = `1. Where is it?`;
export const DOMAIN_LABEL = `Its address`;
export const DOMAIN_PLACEHOLDER = "example.org";
export const DOMAIN_HELP = `The address you open that ${NETWORK} at, without “https://”.`;
export const LOOK_UP = "Look it up";
export const NOT_AN_ADDRESS = "That is not an address: a name such as example.org, with a port where it has one.";
export const OWN_ADDRESS = `That is this ${NETWORK}'s own address.`;
export const lookingUp = (domain: string) => `Asking ${domain} which ${NETWORK} it is. A window of ${domain} opens: leave it open.`;
export const openInBarToLookUp = (domain: string) => `Press “Open” in the bar at the top to open ${domain}'s window.`;
export const NO_WINDOW = "Your browser blocked the window. Allow pop-ups for this page, then press again.";
export const windowGone = (domain: string) => `${domain}'s window was not opened. Press again when you want it.`;
export const noAnswer = (domain: string) => `${domain} did not answer. Check the address; it must be a psibase ${NETWORK} with the Bridge app.`;
export const STEP_2 = `2. Is this the ${NETWORK} you mean?`;
export const SECURED = { many: "Secured by a large share of its block producers", one: "Rests on the word of any one of its block producers" } as const;
export const CHECKS = (domain: string) => [
    `You typed ${domain} yourself, or got it from someone you trust: anyone can run a ${NETWORK} with a name close to one you know.`,
    `Connecting it moves nothing. Tokens move only when someone sends them, and only after this ${NETWORK}'s block producers accept the connection.`,
    `You sign once here, and it uses a little of your account's resources.`,
];
export const nameSaid = (name: string) => (name ? `It calls itself ${name}` : `Its name is confirmed when you connect it`);
export const alreadyKnown = (offered: Offered) =>
    offered.this_network
        ? `That is this ${NETWORK} itself: there is nothing to connect.`
        : offered.known === "proposed"
          ? `This ${NETWORK} knows it already${offered.name_here ? ` as ${offered.name_here}` : ""}. It is waiting for this ${NETWORK}'s block producers.`
          : offered.known
            ? `This ${NETWORK} is connected to it already${offered.name_here ? `, as ${offered.name_here}` : ""}.`
            : "";
export const STEP_3 = "3. Connect";
export const CONNECT = "Connect";
export const CONNECTING = "Connecting…";
export const SIGN_IN_TO_CONNECT = `Sign in to connect a ${NETWORK}: you sign for it once.`;
export const CANNOT_CONNECT_YET = `This ${NETWORK} cannot connect another from a browser yet.`;
export const WHAT_NEXT = (domain: string) =>
    `What happens next: this ${NETWORK}'s block producers accept it. For tokens to move both ways, ${domain} must also know this ${NETWORK}, and its block producers accept that.`;
export const finishOn = (domain: string) => `Finish on ${domain}`;
export const SEE_IT = "See it on the front page";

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
export const RELAY_NOT_READY = `The relay to this ${NETWORK} is not ready yet.`;
/** The relay app's own page for a network to be added, on this network: where it goes, and where it brings the person back. */
export const relayAdd = (address: string) => `/add?${new URLSearchParams({ address })}`;
