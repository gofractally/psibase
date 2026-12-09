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
export const OPEN_IT_THERE = "Open this on the other chain's bridge page.";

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
    if (!name) return "name not proven yet";
    const day = nameTime ? dayOf(nameTime) : "";
    return day ? `calls itself ${name}, as of ${day}` : `calls itself ${name}`;
};
export const SAME_NAME = "Another chain here uses the same name.";

/** The host the person's device reaches that chain through: its DNS name, as entered. */
export const providerWords = (provider?: string | null) => provider || "no provider entered";

// ---- waiting for you ----

/** How far a transfer from another chain is. */
export const waitingState = (row: Waiting): string => {
    switch (row.state) {
        case STATE.received:
            return "Received.";
        case STATE.ready:
            return "Ready.";
        case STATE.waiting:
            return "Sent only a moment ago: it can be received shortly.";
        case STATE.expired:
            return "Expired, not received. Void it; its sender then takes it back.";
        case STATE.voided:
            return "Voided: it was not received in time. Its sender takes it back.";
        case STATE.lost:
            return "Expired, and the time to void it has passed.";
        case STATE.notSent:
            return "That chain knows no such transfer.";
        case STATE.notReceived:
            return "Not received here yet. Enter where that chain is reached under “Other chains”, to see more and to receive it.";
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
        return "Not a transfer: that chain's word that a transfer sent from here was not received in time.";
    return null;
};

/** The line under a waiting transfer: what the bridge would refuse, else how far it is. */
export const waitingNote = (row: Waiting): string =>
    row.refused ? `The bridge would refuse it: ${row.refused}.` : waitingState(row);

export const NOTHING_WAITING = "No transfer you were given is waiting. Open one by its link.";
export const SHOWN_NOT_KEPT = "Sign in to keep it in this list, and to receive it.";
export const SIGN_IN = "Sign in to send, and to receive what waits for you.";
export const forgotten = (seq: number | string) =>
    `Transfer number ${seq} is no longer shown here. It can still be received by its link.`;
export const VOIDED =
    "Voided. The chain it came from is sent word of it, and the sender takes the transfer back there once that word is received.";

// ---- on its way ----

/** The two steps of a transfer sent from here. */
export const steps = (row: Progress): [string, string][] => {
    const sent = row.state === STATE.sent || row.state === STATE.canTakeBack || row.state === STATE.takenBack;
    const back = row.state === STATE.canTakeBack || row.state === STATE.takenBack;
    return [
        [row.locked ? "Locked here" : "Wrapped token on its way home from here", sent ? "done" : "not known"],
        ["Received on that chain", back ? "not received in time" : "this chain is not told"],
    ];
};

/** What this chain knows of a transfer sent from here. */
export const sentState = (row: Progress): string => {
    switch (row.state) {
        case STATE.sent:
            return "Sent. It arrives when somebody receives it there with the link below. This chain is not told when it has: ask the receiver.";
        case STATE.canTakeBack:
            return row.has_body
                ? "It was not received in time and was voided there."
                : "It was not received in time and was voided there. To take it back this device needs the transfer's link, which it does not have: the device it was sent from has it.";
        case STATE.takenBack:
            return "It was not received in time, and you took it back.";
        case STATE.notSent:
            return "This chain does not show this transfer as sent yet.";
        default:
            return `Whether it was sent could not be read: ${row.problem}`;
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
        ? `It could be received until ${dayOf(row.expires)}. If it was not, it is first voided on the other chain; this chain is then told, and you take it back here.`
        : `It can be received until ${momentOf(row.expires)}.`;
};

export const KEEP_THE_LINK =
    "Anyone can receive it on that chain with this link, until it expires. Without the link it can be neither received nor taken back: keep it.";
export const NOTHING_SENT = "Nothing you sent from this device is on its way.";
/** How a transfer that was not received comes back. */
export const HOW_IT_COMES_BACK =
    "A transfer that is not received in time is first voided on the other chain: anybody can do that, from that chain's bridge page or with the carrier program. This chain is then told, and only then can you take it back here.";

// ---- send ----

export const SEND_HINTS = [
    "Token: its number or its symbol.",
    "The amount is locked here. The receiver gets the same amount wrapped on the other chain, which can be sent back at any time. A wrapped token is sent only to its home chain.",
    "You get a link: the transfer is received with it. Keep it.",
];
export const PROVE_ITS_NAME = "Prove its name";
export const NAME_PROVEN = "Its name is proven here now.";

// ---- when the wallet needs the person (lib/ask.ts) ----

/** The one button under the wallet's sentence. */
export const DECIDE_IN_WALLET = "Decide in your wallet";
/** Said with it: what pressing does; and, where the person had typed something (`kept`), that it is not lost. */
export const youComeBack = (kept: boolean) => `You are taken to your wallet to decide, and brought back here.${kept ? " What you entered is kept." : ""}`;
/** Framed, where the host that should show the wallet does not answer yet. */
export const HOST_WAS_ASKED = "This page asked the home page to show your wallet. If nothing opens, open the bridge in a tab of its own.";
/** Back from the wallet, while the send is tried again. */
export const TRYING_AGAIN = "Back from your wallet: sending now.";
/** Back from the wallet a second time for the same send: the person presses. */
export const PRESS_SEND_AGAIN = "Your wallet still asks. After you have decided there, press Next.";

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

export const CANNOT_SEE_BALANCES = "The bridge cannot see your balances yet.";
export const LET_IT_SEE = "Let the bridge see your balances";
export const NOT_LET = "You did not let the bridge see your balances: name the token by its symbol or its number.";
export const NOTHING_TO_SEND = "You hold no token here. Name one by its symbol or its number if that is wrong.";
/** A token of the send form: its name, and what the person has of it. */
export const youHave = (name: string, balance: string) => `${name}   you have ${balance}`;
export const DEFAULT_DAYS = 7;
export const takeBackAfter = (days: string) => {
    const n = days.trim() === "" ? String(DEFAULT_DAYS) : days.trim();
    return `If it is not received in ${n} ${n === "1" ? "day" : "days"} you can take it back.`;
};

// ---- other chains ----

export const PROVIDER_WHY =
    "To receive a transfer, this chain is shown that the other chain really sent it. That is fetched from a network that runs the other chain: type its address, as in example.org:8443. Before it is first used, two of its hosts (relay. and merkle. before that address) must be on your list of outside hosts for the bridge.";
export const providerKept = (root: string) =>
    root.trim() ? `Kept: that chain is reached through ${root.trim()}.` : "No provider is kept for that chain now.";
export const NO_OTHER_CHAINS =
    "None yet: a chain is listed here once you send to it or open a link from it.";

/** The two hosts of a provider that must be allowed before it is used. */
export const hostsToAllow = (root: string): [string, string] => {
    const at = root.trim() || "<that chain's address>";
    return [`relay.${at}`, `merkle.${at}`];
};
export const allowCommand = (host: string) => `clpsi outside allow bridge ${host} --via relay`;
export const CANNOT_ASK_YET =
    "A page cannot ask you to allow a host yet. Until it can, allow these two in the terminal client, then try again:";

// ---- everywhere ----

export const NO_WRAPPED = "None: no token of another chain has arrived here.";
export const NOTHING_LOCKED = "Nothing you sent from this device is locked here.";
export const INTRO =
    "A token is locked on the chain it comes from, and the receiver gets it wrapped on the other.";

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
    "unvouch-failed",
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

export const TO_FORM = "Write who receives it as account@provider, as in bob@example.org.";
export const WHERE_TITLE = "This goes to";
export const firstTime = (provider: string) =>
    `You have not sent to ${provider} from this device before. Read the name again: anyone can run a site with a name close to one you know.`;
export const NEXT = "Next";
export const needAccount = (provider: string) => `You must have an account on ${provider} to post the receipt there.`;
export const whatOpens = (provider: string, receiver: string) =>
    `A window of ${provider} opens, where you sign in, and it checks that ${receiver} can receive this there. Nothing is sent until it answers.`;
export const VALIDATE = "Validate address";
export const noAccount = (provider: string) =>
    `Don't have an account on ${provider}? You can still send the tokens: its window answers without one. The transfer then stays listed below as sent, and is not received until someone with an account there posts the receipt.`;
export const waitingAnswer = (provider: string) => `Waiting for ${provider}'s answer in its window.`;
export const saysNo = (provider: string) => `${provider} says no. Its window says why. Nothing was sent.`;
export const NO_WINDOW = "Your browser did not open the window. Allow this page to open windows, then press again.";
export const namedChain = (provider: string) => `${provider} says yes, and that it is this chain. Read it before you send:`;
export const SEND_TO_IT = "Send to it";
export const otherChainNow = (provider: string) =>
    `${provider} now names another chain than the one this device has used it for. Nothing was sent.`;
export const SHOWING = "This chain is getting ready to show the other that it was sent: about 2 seconds after a send.";
export const handedOver = (provider: string) => `Go to the window of ${provider} and press “Post receipt?”.`;
export const cannotShowYet = (waited: number) => `After ${waited} seconds this chain still cannot show the other that it was sent. Press “Post receipt” on the transfer below to try again.`;
export const POST_RECEIPT = "Post receipt";
export const postedSaid = (ok: boolean, provider: string) =>
    ok ? `${provider}'s page says it was received there.` : `${provider}'s page says it was not received. Its window says why.`;
export const NO_PROVIDER_KEPT = "This device does not know where that chain is reached. Enter it under “Other chains”.";
export const notItsHome = (provider: string) => `This token came from another chain and can only be sent back there. ${provider} is not that chain. Nothing was sent.`;
export const NOT_READABLE = "This page could not write what it has to tell the other chain's window. Nothing was sent.";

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

type AboutSaid = { token_name: string; bridged: boolean; home_token: number; home_symbol: string; home_issuer: string; unrecallable: boolean; unfreezable: boolean };
export const BRIDGE_TITLE = "Bridge";
export const NO_SUCH_TOKEN = "There is no such token on this chain.";
export const ABOUT_COULD_NOT_BE_READ = "What the bridge knows of this token could not be read. Try again.";
export const ABOUT_OPEN = "Open the bridge";
export const NOT_KNOWN_HERE = "not known here";
export const aboutTitle = (about: AboutSaid) => (about.bridged ? `${about.token_name} is a bridge token` : `${about.token_name} is not a bridge token`);
export const aboutNotBridged = (about: AboutSaid) =>
    `The bridge did not issue ${about.token_name}: it is a token of this chain. What the bridge holds of it is locked here for what was sent to other chains.`;
/** Followed by the chain, as it is shown. With the symbol proven: "It stands for PSI (token #1) of this chain:". */
export const aboutStandsFor = (about: AboutSaid) =>
    about.home_symbol ? `It stands for ${about.home_symbol.toUpperCase()} (token #${about.home_token}) of this chain:` : `It stands for token #${about.home_token} of this chain:`;
export const aboutSymbolThere = (about: AboutSaid) => `Its symbol there: ${about.home_symbol ? about.home_symbol.toUpperCase() : NOT_KNOWN_HERE}.`;
export const aboutIssuerThere = (about: AboutSaid) => `Its issuer there: ${about.home_issuer ? `@${about.home_issuer}` : NOT_KNOWN_HERE}.`;
export const aboutHere = (about: AboutSaid) =>
    `On this chain it is issued by @bridge. ${about.token_name} is given out here only for the same amount of the original locked on that chain.`;
export const aboutBack = (about: AboutSaid) =>
    `You can send ${about.token_name} back through the bridge and get ${about.home_symbol ? about.home_symbol.toUpperCase() : "the original token"} on that chain, if you have an account there or name somebody who has.`;
export const aboutPowers = (about: AboutSaid) => {
    const can = [about.unrecallable ? null : "take it back from you", about.unfreezable ? null : "freeze what you hold"].filter((what): what is string => !!what);
    return can.length ? `Its issuer here can ${can.join(" and ")}.` : "Its issuer here can neither take it back from you nor freeze what you hold.";
};
