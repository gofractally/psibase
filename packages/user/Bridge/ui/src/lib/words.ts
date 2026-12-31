// The page's words. Where the terminal view (../../cli-view/src/lib.rs)
// says the same thing, the sentence here is the view's, letter for letter,
// but for the name of a key: a page has buttons.
//
// NEVER ON THE PAGE, in the page's own words: "body", "record", "proof",
// "claim", "channel". (A refusal quoted from a service says what it says.)
import { type Progress, STATE, type Waiting } from "./plugin";

const messageOf = (error: unknown): string =>
    ((error as { message?: string })?.message ?? String(error)).trim();

// ---- a transfer's link ----

export type LinkParts = { from: string; seq: number; body: string };

/**
 * A link's three parts: the sending chain, the number, and what the
 * transfer is (which a link may lack). `…/receive?from=<chain>&n=<number>&body=<…>`,
 * with or without what comes before the `?`. The view's `link_parts`.
 */
export const linkParts = (link: string): LinkParts | null => {
    const query = link.trim().split("?").pop() ?? "";
    const part = (name: string) => {
        for (const pair of query.split("&")) {
            if (pair.startsWith(`${name}=`)) return pair.slice(name.length + 1);
        }
        return null;
    };
    const from = part("from");
    const n = part("n");
    if (from === null || n === null || !/^[0-9]+$/.test(n)) return null;
    const seq = Number(n);
    if (!Number.isSafeInteger(seq)) return null;
    return { from, seq, body: part("body") ?? "" };
};

/** The link this page was opened by, if it was: `/receive?from=…&n=…`. */
export const openedBy = (location: { pathname: string; search: string }): LinkParts | null =>
    /^\/receive\/?$/.test(location.pathname) ? linkParts(location.search) : null;

export const NOT_A_LINK = "That is not a transfer's link. Paste the whole link the sender gave you.";

/**
 * THE LINK IS COPIED AS THE PLUGIN GIVES IT: a path of the OTHER chain's
 * bridge page, with its values. The page puts no host before it: a wrong
 * guessed address is worse than none. This line stands beside it.
 */
export const OPEN_IT_THERE = "Open this on the other network's bridge page.";

// ---- a chain ----

/** A chain's id, short enough to read beside other things. */
export const shortId = (chain: string) => (chain.length > 8 ? `${chain.slice(0, 8)}…` : chain);

/** A day, as the other chain's clock had it (seconds since 1970). */
export const dayOf = (seconds: number | string) => {
    const at = new Date(Number(seconds) * 1000);
    return Number.isFinite(at.getTime()) ? at.toISOString().slice(0, 10) : "";
};

/** What the other chain has proven its name to be, and when; or that it has proven none. */
export const chainNameWords = (name?: string | null, nameTime?: number | string) => {
    if (!name) return "name not confirmed yet";
    const day = nameTime ? dayOf(nameTime) : "";
    return day ? `calls itself ${name}, as of ${day}` : `calls itself ${name}`;
};
export const SAME_NAME = "Another network here uses the same name.";

/** The host the person's device reaches that chain through: its DNS name, as entered. */
export const providerWords = (provider?: string | null) => provider || "address not known";

// ---- waiting for you ----

/** How far a transfer from another chain is. */
export const waitingState = (row: Waiting): string => {
    switch (row.state) {
        case STATE.received:
            return "Arrived.";
        case STATE.ready:
            return "Ready to receive.";
        case STATE.waiting:
            return "Sent a moment ago: it can be received shortly.";
        case STATE.expired:
            return "Too late: it was not received in time. Cancel it here, and its sender can take it back.";
        case STATE.voided:
            return "Cancelled: it was not received in time. Its sender takes it back.";
        case STATE.lost:
            return "Too late, and it can no longer be cancelled here.";
        case STATE.notSent:
            return "That network knows no such transfer.";
        case STATE.notReceived:
            return "Not received here yet.";
        default:
            return `Not known: ${row.problem}`;
    }
};

/** What a transfer says, where its link said. */
export const waitingWhat = (row: Waiting): string | null =>
    row.has_body && row.receiver ? `${row.amount} ${row.token_name} for ${row.receiver}` : null;

/** Why a row says nothing of a transfer. */
export const waitingAbout = (row: Waiting): string | null => {
    if (!row.has_body)
        return "This link is incomplete: it does not say what the transfer is, so it cannot be received from here.";
    if (!row.receiver)
        return "Not a transfer: that network's word that a transfer sent from here did not arrive in time.";
    return null;
};

/** The line under a waiting transfer: what the bridge would refuse, else how far it is. */
export const waitingNote = (row: Waiting): string =>
    row.refused ? `The bridge would refuse it: ${row.refused}.` : waitingState(row);

export const NOTHING_WAITING = "No transfer is waiting to be opened. Paste a transfer's link to open one.";
export const SHOWN_NOT_KEPT = "Sign in to keep it in this list, and to receive it.";
/** Under a transfer whose link opened the page, for somebody signed in: it is shown, and kept only on their press. */
export const LINK_BROUGHT = "A link brought you this transfer. It is not in your list yet.";
export const KEEP_TRANSFER = "Keep this transfer";
export const SIGN_IN = "Sign in to send, and to see what arrived for you.";
export const FORGOTTEN = "That transfer is no longer listed here. It can still be received with its link.";
export const VOIDED =
    "Cancelled. The network it came from is told, and its sender can then take it back there.";

// ---- on its way ----

/** The two steps of a transfer sent from here. */
export const steps = (row: Progress): [string, string][] => {
    const sent = row.state === STATE.sent || row.state === STATE.canTakeBack || row.state === STATE.takenBack;
    const back = row.state === STATE.canTakeBack || row.state === STATE.takenBack;
    return [
        [row.locked ? "Held here" : "On its way home from here", sent ? "done" : "not known"],
        ["Arrived on the other network", back ? "not in time" : "not known here"],
    ];
};

/**
 * That it arrived there, and WHO DELIVERED IT: an account of the other
 * network (whoever was signed in on its page), which need not be the
 * sender's. Named wherever that page said who.
 */
export const arrivedWords = (provider: string, by = ""): string =>
    by ? `Delivered on ${provider || OTHER_NETWORK} by ${by}.` : `Arrived on ${provider || OTHER_NETWORK}.`;

/** What this chain knows of a transfer sent from here. */
export const sentState = (row: Progress, provider = ""): string => {
    switch (row.state) {
        case STATE.sent:
            // (The other network's page said so, and this device kept its word: this network itself is not told.)
            if (row.arrived) return arrivedWords(provider, row.arrived_by);
            return "On its way. It arrives when it is opened on the other network.";
        case STATE.canTakeBack:
            return row.has_body
                ? "It did not arrive in time and was cancelled there. You can take it back."
                : "It did not arrive in time and was cancelled there. To take it back you need the device it was sent from.";
        case STATE.takenBack:
            return "It did not arrive in time, and you took it back.";
        case STATE.notSent:
            return "Not shown as sent yet.";
        default:
            return `Could not be read: ${row.problem}`;
    }
};

/** A moment, as the clock says it everywhere: seconds since 1970, to the minute. */
export const momentOf = (seconds: number | string) => {
    const at = new Date(Number(seconds) * 1000);
    return Number.isFinite(at.getTime()) ? `${at.toISOString().slice(0, 10)} ${at.toISOString().slice(11, 16)} UTC` : "";
};

/**
 * UNTIL WHEN a transfer sent from here can be received, while this chain
 * shows it as sent; nothing where that is not known.
 */
export const untilWhen = (row: Progress): string | null => {
    if (row.state !== STATE.sent || !Number(row.expires)) return null;
    return row.expired
        ? `It could be received until ${dayOf(row.expires)}. If it was not, it is cancelled on the other network first; then you can take it back here.`
        : `It can be received until ${momentOf(row.expires)}.`;
};

export const KEEP_THE_LINK =
    "Anyone can receive it on the other network with this link, until then. Keep the link: without it the transfer can be neither received nor taken back.";
export const NOTHING_SENT = "Nothing you sent is on its way.";
/** How a transfer that was not received comes back. */
/** The summary of what Continue does, shown closed. */
export const HOW_IT_GOES = "What happens next";
export const HOW_IT_COMES_BACK =
    "A transfer that does not arrive in time is cancelled on the other network, and you can then take it back here.";

// ---- send ----

export const SEND_HINTS = ["Your tokens are held here, and the receiver gets the same amount on the other network. It can be sent back at any time."];
export const PROVE_ITS_NAME = "Confirm its name";
export const NAME_PROVEN = "Its name is confirmed here now.";

// ---- when the wallet needs the person (lib/ask.ts) ----

/** The one button under the wallet's sentence. */
export const DECIDE_IN_WALLET = "Decide in your wallet";
/** Said with it: what pressing does; and, where the person had typed something (`kept`), that it is not lost. */
export const youComeBack = (kept: boolean) => `You are taken to your wallet to decide, and brought back here.${kept ? " What you entered is kept." : ""}`;
/** Back from the wallet, while the send is tried again. */
export const TRYING_AGAIN = "Back from your wallet: sending now.";
/** Back from the wallet a second time for the same send: the person presses. */
/** Over the send form when an address filled it (another app's link): the same words as the wallet's Send says. */
export const FILLED_BY_LINK = "The link you opened filled in this form. Check who receives it and how much before you send.";
/** Back from the wallet long after the press: the form is filled, and nothing is sent by itself. */
export const SEND_KEPT_TOO_LONG = "That was more than ten minutes ago. Check the form and press Send.";
export const PRESS_SEND_AGAIN = "Your wallet still asks. After you have decided there, press Send.";

/**
 * THE BROWSER HOST'S REFUSAL of a transaction that two apps add to
 * (Supervisor/ui/src/host/consent.ts: "declined: this needs your
 * confirmation, which this client cannot ask for yet"). The wallet has
 * said yes by then; the host has no rule yet under which it signs the
 * wallet's action beside the bridge's. THIS GOES AWAY WHEN THE HOST'S RULE
 * LANDS: the same press then succeeds, and nothing here changes.
 */
const HOST_CANNOT_CONFIRM = "this needs your confirmation, which this client cannot ask for yet";
export const hostCannotConfirm = (text: unknown): boolean => messageOf(text).includes(HOST_CANNOT_CONFIRM);
export const CANNOT_SIGN_FOR_TWO_APPS = "this browser cannot sign it yet: a transaction that two apps add to. It works in the terminal client today.";
/** After a send the wallet approved. */
export const APPROVED_NOT_SIGNED = `Your wallet approved it, but ${CANNOT_SIGN_FOR_TWO_APPS}`;
/** For what the wallet is not asked about (out of the deposit into the balance). */
export const NOT_SIGNED = `T${CANNOT_SIGN_FOR_TWO_APPS.slice(1)}`;
/** The plugin's answer where the wallet's part of a receive was not signed. */

export const LET_IT_SEE = "Choose from my tokens";
export const NOT_LET = "You did not let the bridge see your balances: name the token by its name or its number.";
/**
 * AFTER A NO, the wallet does not put the bridge before the person again
 * until they have it forget the answer: the button here would do nothing.
 * So the way to change it is said, by the wallet's own screen and words
 * (Wallet, Settings, the card "Apps that can read your balances", Forget).
 */
export const SAID_NO = "You said no to this. To allow it, open Wallet, Settings, and under “Apps that can read your balances” press Forget next to bridge. Then ask again here.";
export const OPEN_WALLET_SETTINGS = "Open Wallet's Settings";
export const WALLET_SETTINGS_PATH = "/settings";
export const ASK_AGAIN = "Ask again";
export const NOTHING_TO_SEND = "You hold no token here. Name one by its name or its number if that is wrong.";
/** A token of the send form: its name, and what the person has of it. */
export const youHave = (name: string, balance: string) => `${name}   you have ${balance}`;
export const DEFAULT_DAYS = 7;
export const takeBackAfter = (days: string) => {
    const n = days.trim() === "" ? String(DEFAULT_DAYS) : days.trim();
    return `If it does not arrive in ${n} ${n === "1" ? "day" : "days"} you can take it back.`;
};

// ---- other chains ----

export const PROVIDER_WHY = "Where each other network is found. It is filled in when you send to one by its address.";
export const providerKept = (root: string) =>
    root.trim() ? `Kept: that network is at ${root.trim()}.` : "No address is kept for that network now.";
export const NO_OTHER_CHAINS =
    "None yet: a network is listed here once you send to it.";

/** The two hosts of a provider that must be allowed before it is used. */
export const hostsToAllow = (root: string): [string, string] => {
    const at = root.trim() || "<that network's address>";
    return [`relay.${at}`, `merkle.${at}`];
};
export const allowCommand = (host: string) => `psicl outside allow bridge ${host} --via relay`;
export const CANNOT_ASK_YET =
    "A page cannot ask you to allow a host yet. Until it can, allow these two in the terminal client, then try again:";

// ---- everywhere ----

export const NO_WRAPPED = "None: no token of another network has arrived here.";
/** Under a list that goes on: pressing it brings the next part of the list. */
export const SHOW_MORE = "Show more";
/** That button while the next part is fetched. */
export const LOADING_MORE = "Loading…";
/** Beside that button when a press failed: the reason as it was given. A reason that ends its own sentence (".", "?" or "!") is given no full stop more. */
export const couldNotLoadMore = (reason: string) => {
    const given = reason.trim();
    return /[.?!]$/.test(given) ? `Could not load more: ${given}` : `Could not load more: ${given}.`;
};
/**
 * Above that button where the first part of a list came with no row and there may be more: the button does not stand
 * alone. (The chain says only that there MAY be more, so neither sentence says that more follow.)
 */
export const NONE_SO_FAR_FIRST = "None among the tokens looked at so far. There may be more: press Show more.";
/** In its place when a press brought no row, there may be more, and no row of the list is shown. */
export const NONE_SO_FAR = "None among the tokens looked at so far. There may be more: press Show more again.";
/** What is said when a press brought no row and there may be more, by the rows of the list that are shown: with rows shown, "none so far" would be untrue. */
export const noRowCame = (shown: number) =>
    shown === 0 ? NONE_SO_FAR : `No more among the tokens looked at just now. There may be more than these ${shown}: press Show more again.`;
export const NOTHING_LOCKED = "Nothing you sent is held here.";
export const INTRO = "Send tokens to someone on another network.";

// ---- why something did not happen ----

/** The kinds of failure the plugin library puts before a sentence (`kind::ALL`). */
const KINDS = [
    "declined",
    "chain",
    "unknown-outcome",
    "instance-ended",
    "not-signed-in",
    "host",
    "needs-user",
    "no-place",
    "lost",
    "too-slow",
    "reset",
    "refused",
    "key-replaced",
    "out-of-fuel",
    "not-allowed",
    "plugin",
];


/** The kind a failure begins with, if it is one of the library's. */
export const kindOf = (error: unknown): string => {
    const first = messageOf(error).split(": ")[0];
    return KINDS.includes(first) ? first : "";
};

/**
 * A refusal as it is shown: the plugin's (or the service's) own sentence,
 * without the kind of failure before it, as the terminal view shows it.
 */
export const why = (error: unknown): string => {
    const text = messageOf(error);
    const kind = kindOf(error);
    if (kind === "not-signed-in") return SIGN_IN;
    return kind ? text.slice(kind.length + 2) : text;
};

/** The wallet has not let the bridge read the person's balances (the wallet's own kind of failure). */
export const notGranted = (error: unknown) => messageOf(error).startsWith("not-granted:");

/** A call failed because a host of the provider is not on the person's list. */
export const notAllowed = (error: unknown) => kindOf(error) === "not-allowed";

// ---- where a transfer goes: the other chain's window (LANDING-FLOW.md) ----

export const TO_FORM = "Write who receives it as name@network, as in bob@closed.localhost.";
export const WHERE_TITLE = "This goes to";
/** What is about to be sent: the token by ITS OWN LABEL, as the plugin read what was typed. */
export const sending = (amount: string, token: string, receiver: string) => `You are sending ${amount.trim()} ${token} to ${receiver}.`;
export const firstTime = (provider: string) =>
    `You have not sent to ${provider} before. Check the name: anyone can run a network with a name close to one you know.`;
export const SEND = "Send";
export const needAccount = (provider: string) => `To finish the transfer there you need an account on ${provider}.`;
export const whatOpens = (provider: string, receiver: string) =>
    `A window of ${provider} opens and checks that ${receiver} can receive this. Nothing is sent until it answers.`;
export const VALIDATE = "Continue";
export const noAccount = (provider: string) =>
    `No account on ${provider}? You can still send: its window answers without one. It then arrives when someone with an account there opens it.`;
export const waitingAnswer = (provider: string) => `Waiting for ${provider}.`;
export const saysNo = (provider: string) => `${provider} cannot take this. Its window says why. Nothing was sent.`;
/** Under the dock: the dock asks before it opens the window; and where the person said no, or closed it. */
export const openInBar = (provider: string) => `Press “Open” in the bar at the top to open ${provider}'s window.`;
export const windowGone = (provider: string) => `${provider}'s window was not opened. Press again when you want it.`;
export const NO_WINDOW = "Your browser blocked the window. Allow pop-ups for this page, then press again.";
export const namedChain = (provider: string) => `${provider} can take it. This is the network you are sending to:`;
export const SEND_TO_IT = "Send";
export const otherChainNow = (provider: string) =>
    `${provider} is not the network this device sent to under that name before. Nothing was sent.`;
export const SHOWING = "It arrives in a few seconds.";
export const handedOver = (provider: string) => `Waiting for ${provider}.`;
export const cannotShowYet = (provider: string) => `It was sent, but has not arrived after a minute. Press “${finishOn(provider)}” on the transfer below.`;
export const finishOn = (provider: string) => `Finish on ${provider}`;
export const postedSaid = (ok: boolean, provider: string, by = "") => (ok ? arrivedWords(provider, by) : `It has not arrived on ${provider} yet. Its window says why.`);
export const NO_PROVIDER_KEPT = "This device does not know where that network is. Send to it once by its address.";
export const notItsHome = (provider: string) => `This token came from another network and can only go back there. ${provider} is not that network. Nothing was sent.`;
export const NOT_READABLE = "This page could not write what it has to tell the other network's window. Nothing was sent.";

// ---- where a send is paid from ----

export const FROM = "From";
/** One place a token can be paid from, as the wallet told the bridge: "Your sub-account rent · 40.00". */
export const sourceWords = (source: { what: string; from: { trustee: string }; name: string; amount: string; whole_only: boolean }): string => {
    const place =
        source.what === "balance"
            ? "Your balance"
            : source.what === "sub-account"
              ? `Your sub-account ${source.name}`
              : source.what === "bridge"
                ? "Held for you by the bridge already, to send"
                : `Held for you by ${source.from.trustee}`;
    return `${place} · ${source.amount}${source.whole_only ? " (taken out whole or not at all)" : ""}`;
};

// ---- what the bridge says of a token (the page the wallet links as its issuer's) ----

type AboutSaid = { token_name: string; bridged: boolean; home_token: number; home_name: string; home_issuer: string; same_name: string; unrecallable: boolean; unfreezable: boolean };
export const BRIDGE_TITLE = "Bridge";
export const NO_SUCH_TOKEN = "There is no such token on this network.";
export const ABOUT_COULD_NOT_BE_READ = "What the bridge knows of this token could not be read. Try again.";
export const ABOUT_OPEN = "Open the bridge";
export const NOT_KNOWN_HERE = "not known here";
export const aboutTitle = (about: AboutSaid) => (about.bridged ? `${about.token_name} is a bridge token` : `${about.token_name} is not a bridge token`);
export const aboutNotBridged = (about: AboutSaid) =>
    `The bridge did not issue ${about.token_name}: it is a token of this network. What the bridge holds of it is held here for what was sent to other networks.`;
/** Followed by the chain, as it is shown. With its name there known: "It stands for psi (token #1) of this chain:". */
export const aboutStandsFor = (about: AboutSaid) =>
    about.home_name ? `It stands for ${about.home_name} (token #${about.home_token}) of this network:` : `It stands for token #${about.home_token} of this network:`;
export const aboutNameThere = (about: AboutSaid) => `Its name there: ${about.home_name || NOT_KNOWN_HERE}.`;
export const aboutIssuerThere = (about: AboutSaid) => `Its issuer there: ${about.home_issuer ? `@${about.home_issuer}` : NOT_KNOWN_HERE}.`;
/** Why a bridge token has no name of its own: every name it could be given (its network's part, a hyphen, its name there; then with a digit 2 to 9) is another token's. Empty: nothing to say. */
export const aboutSameName = (about: AboutSaid) =>
    about.same_name
        ? `It has no name of its own here: every name it could have is taken, the first of them by ${about.same_name}, which stands for another token. The two are different tokens: check the number above before you send or accept it.`
        : "";
export const aboutHere = (about: AboutSaid) =>
    `On this network it is issued by @bridge. ${about.token_name} is given out here only for the same amount of the original held on that network.`;
export const aboutBack = (about: AboutSaid) =>
    `You can send ${about.token_name} back through the bridge and get ${about.home_name || "the original token"} on that network, if you have an account there or name somebody who has.`;
export const aboutPowers = (about: AboutSaid) => {
    const can = [about.unrecallable ? null : "take it back from you", about.unfreezable ? null : "freeze what you hold"].filter((what): what is string => !!what);
    return can.length ? `Its issuer here can ${can.join(" and ")}.` : "Its issuer here can neither take it back from you nor freeze what you hold.";
};

// ---- a send, said plainly ----

export const DETAILS = "Details";
/** After the send itself: "Sent 10 psi to bob@closed.localhost." (the plugin's own account of it is under "Details"). */
export const sentTo = (amount: string, receiver: string, provider: string) => `Sent ${amount} to ${receiver}@${provider}.`;
/** How long the page waits for the other network's window to say it is still there, after a return from the wallet. */
export const WINDOW_GONE_SECONDS = 6;
export const windowClosed = (provider: string) => `To finish, press “${finishOn(provider)}” on the transfer below: the window of ${provider} is closed.`;
export const OTHER_NETWORK = "the other network";

// ---- the page's sections and buttons ----

export const TITLES = {
    send: "Send to another network",
    received: "Arrived for you",
    sent: "Sent",
    more: "More",
    waiting: "Open a transfer by its link",
    chains: "Other networks",
    wrapped: "Tokens from other networks",
    locked: "Held here for other networks",
};
export const CANCEL_TRANSFER = "Cancel transfer";
export const VALID_DAYS = "Valid for (days)";
/** Under a transfer's Details, where "Arrived" is the other network's page's word. */
export const asReported = (provider: string, by = "") =>
    by ? `Delivered on ${provider || OTHER_NETWORK} by ${by}, as ${provider || OTHER_NETWORK}'s page reported.` : `As ${provider || OTHER_NETWORK}'s page reported.`;
export const earlierWindow = (provider: string) => `An earlier window of ${provider} may still be open: you can close it.`;
