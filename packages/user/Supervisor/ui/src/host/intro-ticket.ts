// A TICKET FOR THE DOCK'S CONNECTION TO A PROVIDER'S INTRODUCER (the node-local service `x-intro`,
// packages/local/XIntro): what this frame decides before it asks for one, and how it asks.
//
// The introducer takes a socket as an account's by a ticket it gave, moments before, to a request that carried
// the account's login token. The token is here and stays here ("No token is ever posted to a page", frame.ts): the
// frame makes that one request and hands on the TICKET, which opens one socket within half a minute and is good
// for nothing else: no query, no file, no transaction.
//
// TO THE DOCK ONLY, on a channel this frame made as the dock's own (the origin that posted is the dock's and the
// channel names no app's view): the dock is who holds the account's one connection and says which app's frame a
// blob is for. An app's page that asks, at its own address or through the dock, is refused: it reaches the
// introducer only through the dock (common-lib dock.ts `dock.peer`).
//
// ANOTHER PROVIDER'S NODE (an account whose profile names another node): NOT BUILT. It needs a login at that node
// (a login transaction for ITS root host, signed by the account's key in the vault, exchanged at its `/login`),
// and that node's `/login` answers only its own supervisor's origin today (transact RTransact.cpp `allowCors`).
// Such a request is answered `unavailable`, in words.
import { DOCK_APP } from "./origin";

export type TicketCode = "another-account" | "refused" | "unavailable";
export type TicketChannel = { app: string; shell?: string; terminal?: boolean };
export type TicketWhose = { ok: true; account: string; ticket: string; socket: string } | { ok: false; code: TicketCode; message: string };

const no = (code: TicketCode, message: string): TicketWhose => ({ ok: false, code, message });
/** The introducer's account on every node. */
export const INTRO_SERVICE = "x-intro";
const TICKET = /^[0-9a-f]{32}$/;

/**
 * Whose ticket a request is for and where it is asked for, or why it is not. `sessionApp`: the app of the origin
 * that posted; `channel`: what this frame made the channel as; `user`: whom the channel's host runs as;
 * `sibling`: an address of this network's own (rpc.ts `siblingUrl`).
 */
export const ticketWhose = (sessionApp: string, channel: TicketChannel, user: string | undefined, request: { as: unknown; provider?: unknown }, sibling: (app: string, path: string) => string): TicketWhose => {
    if (sessionApp !== DOCK_APP || channel.app !== DOCK_APP || channel.shell !== undefined || channel.terminal === true) return no("refused", "only the dock holds an account's connection to the introducer");
    if (!user) return no("another-account", "nobody is signed in on this page");
    if (typeof request.as !== "string" || request.as !== user) return no("another-account", "this page is not signed in as that account");
    const ticket = new URL(sibling(INTRO_SERVICE, "/ticket"));
    if (request.provider !== undefined) {
        // This network's own origin: the introducer's host less its first label.
        const own = `${ticket.protocol}//${ticket.host.slice(INTRO_SERVICE.length + 1)}`;
        if (typeof request.provider !== "string") return no("refused", "not a node's origin");
        if (request.provider !== own) return no("unavailable", "that account's provider is another node: a login there is not built");
    }
    return { ok: true, account: user, ticket: ticket.href, socket: `${ticket.protocol === "https:" ? "wss:" : "ws:"}//${ticket.host}/socket` };
};

/** Asks the introducer for a ticket with the account's token. Undefined: not given (no token, the node has no introducer, it refused). */
export const askTicket = async (url: string, token: string | undefined, ask: typeof fetch = fetch): Promise<string | undefined> => {
    if (!token) return undefined;
    try {
        const reply = await ask(url, { method: "POST", headers: { Authorization: `Bearer ${token}` }, credentials: "omit", cache: "no-store" });
        if (!reply.ok) return undefined;
        const said = (await reply.json()) as { ticket?: unknown } | null;
        return typeof said?.ticket === "string" && TICKET.test(said.ticket) ? said.ticket : undefined;
    } catch {
        return undefined;
    }
};
