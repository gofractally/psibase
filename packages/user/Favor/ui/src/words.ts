// The page's own words: how an amount, a part kept, a day and a history
// entry are said. A favor is a non-binding accounting of good will or
// favors done; favors should balance out. What a command answered and why
// one was refused are NOT here: those sentences are the plugin's, shown as
// they are.
import { display, percent } from "./money.mjs";
import type { Entry, Request, Tie } from "./plugin";

/** The denomination an invite's favor is recorded in, and what a form opens on (the plugin's `INVITE_SYMBOL`). */
export const DEFAULT_SYMBOL = "PSI";

/** "1,200.5 PSI": the figure exactly as recorded, with its denomination as a label. */
export const amountOf = (value: string, symbol: string): string => `${display(value || "0", 0)} ${symbol}`;

export const isZero = (value: string | undefined | null): boolean => !value || /^0*(\.0*)?$/.test(value);

/** "1%" of 10000 millionths. */
export const partKept = (ppm: number): string => `${percent(ppm)}%`;
/** "keep 1% of each", "keep nothing". */
const keeps = (ppm: number): string => (ppm ? `${partKept(ppm)} of each` : "nothing");

/** The label of the figure that says how much favor you can show them now. */
export const flowToThemLabel = (tie: Pick<Tie, "peer" | "shown_to_you">): string =>
    isZero(tie.shown_to_you) ? `Can flow to @${tie.peer}` : `Can flow back to @${tie.peer}`;

/** The six figures of a tie, in the order they are shown, each with the name of the plugin's member it is. */
export const figuresOf = (tie: Tie): { key: string; label: string; value: string }[] => [
    { key: "shown_to_you", label: "Favors they have shown you", value: amountOf(tie.shown_to_you, tie.symbol) },
    { key: "shown_by_you", label: "Favors you have shown them", value: amountOf(tie.shown_by_you, tie.symbol) },
    { key: "you_extend", label: "Good will you extend", value: amountOf(tie.you_extend, tie.symbol) },
    { key: "they_extend", label: "Good will they extend", value: amountOf(tie.they_extend, tie.symbol) },
    { key: "can_flow_to_you", label: "Can flow to you", value: amountOf(tie.can_flow_to_you, tie.symbol) },
    { key: "can_flow_to_them", label: flowToThemLabel(tie), value: amountOf(tie.can_flow_to_them, tie.symbol) },
];

/** How favors between others pass through this tie, said for each side; nothing where the side extends no good will. */
export const passingOf = (tie: Tie): string[] => {
    const said: string[] = [];
    if (!isZero(tie.you_extend))
        said.push(
            tie.your_forwarding
                ? `Favors between others may pass through you toward @${tie.peer}; you keep ${keeps(tie.your_fee_ppm)}.`
                : `Favors between others do not pass through you toward @${tie.peer}.`,
        );
    if (!isZero(tie.they_extend))
        said.push(
            tie.their_forwarding
                ? `Favors between others may pass through @${tie.peer} toward you; they keep ${keeps(tie.their_fee_ppm)}.`
                : `Favors between others do not pass through @${tie.peer} toward you.`,
        );
    return said;
};

/** Whether the balance stands even, in your favor or in theirs: one line under a person's name. */
export const standingOf = (tie: Tie): string => {
    if (!isZero(tie.shown_to_you)) return `@${tie.peer} has shown you ${amountOf(tie.shown_to_you, tie.symbol)} of favors: return the favor when you can.`;
    if (!isZero(tie.shown_by_you)) return `You have shown @${tie.peer} ${amountOf(tie.shown_by_you, tie.symbol)} of favors.`;
    return `Favors between you and @${tie.peer} are even in ${tie.symbol}.`;
};

export type Told = {
    /** What happened, in favor words. */
    title: string;
    /** A second line: by way of whom, what was kept, who recorded it. Empty: none. */
    detail: string;
    amount: string;
    /** "Invite" on an invite's entry; empty otherwise. */
    mark: string;
};

/** A history entry in favor words. */
export const tell = (entry: Entry): Told => {
    const amount = amountOf(entry.amount, entry.symbol);
    const at = (name: string) => `@${name}`;
    switch (entry.kind) {
        case "SHOWN_TO_YOU":
            return {
                title: `Favor ${at(entry.peer)} showed you`,
                detail: entry.to && entry.to !== entry.peer ? `Recorded by you, by way of ${at(entry.to)}` : "Recorded by you",
                amount,
                mark: "",
            };
        case "SHOWN_BY_YOU":
            return {
                title: `Favor you showed ${at(entry.peer)}`,
                detail: entry.from && entry.from !== entry.peer ? `Recorded by ${at(entry.peer)}, by way of ${at(entry.from)}` : `Recorded by ${at(entry.peer)}`,
                amount,
                mark: "",
            };
        case "PASSED_ON":
            return {
                title: `Favor passed on from ${at(entry.from)} to ${at(entry.to)}`,
                detail: isZero(entry.earned) ? "It went by way of you; you kept nothing" : `It went by way of you; you kept ${amountOf(entry.earned, entry.symbol)}`,
                amount,
                mark: "",
            };
        case "RETURN_RECORDED":
            return { title: `${at(entry.peer)} returned a favor`, detail: "Recorded by you", amount, mark: "" };
        case "RETURNED":
            return { title: `You returned a favor to ${at(entry.peer)}`, detail: `Recorded by ${at(entry.peer)}`, amount, mark: "" };
        case "INVITE_SHOWN_TO_YOU":
            return { title: `Favor ${at(entry.peer)} showed you`, detail: "Your invitation: the fuel and the welcome gift your account began with", amount, mark: "Invite" };
        case "INVITE_SHOWN_BY_YOU":
            return { title: `Favor you showed ${at(entry.peer)}`, detail: "Your invitation to them: the fuel and the welcome gift their account began with", amount, mark: "Invite" };
        default:
            return { title: entry.peer ? `Recorded with ${at(entry.peer)}` : "Recorded", detail: "", amount, mark: "" };
    }
};

/** "10 December 2026, 14:05", of seconds since 1970. */
export const whenOf = (seconds: number): string =>
    new Date(seconds * 1000).toLocaleString("en-GB", { day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit" });

/** What a request is now. `now`: the chain's time, seconds since 1970. */
export const requestState = (request: Pick<Request, "used" | "revoked" | "expires_at">, now: number): "open" | "used" | "revoked" | "ended" =>
    request.used ? "used" : request.revoked ? "revoked" : request.expires_at <= now ? "ended" : "open";

export const REQUEST_STATE_WORDS = { open: "Open", used: "Used", revoked: "Revoked", ended: "Ran out" } as const;

/** "Any amount in PSI" or "5 PSI"; and for whom. */
export const requestLine = (request: Pick<Request, "amount" | "symbol" | "from">): string =>
    `${isZero(request.amount) ? `Any amount in ${request.symbol}` : amountOf(request.amount, request.symbol)} · ${request.from ? `for @${request.from}` : "for whoever holds its secret"}`;

/** A call that gave no answer, in the words it came with. */
export const why = (error: unknown): string => {
    const text = ((error as { message?: string })?.message ?? String(error)).trim();
    return /[.!?]$/.test(text) ? text : `${text}.`;
};

/** An account's name as a person types it: "@Alice " is "alice". */
export const accountTyped = (text: string): string => text.trim().replace(/^@/, "").toLowerCase();
export const ACCOUNT = /^(?=.{1,24}$)[a-z0-9]+(?:-[a-z0-9]+)*$/;

/** What the page says while the network has not finished setting Favor up. */
export const NOT_READY = "Favors cannot be recorded on this network yet: its operator has not finished setting Favor up";

/**
 * Where a person's picture is asked for: `avatar` is a path of the profiles app's site, as Profiles' plugin gave
 * it, and a page asks another app's file THROUGH ITS OWN HOST (`/proxy/<service>/...`): the node refuses a page
 * that asks another app's host.
 */
export const pictureUrl = (avatar: string): string => (avatar.startsWith("/") ? `/proxy/profiles${avatar}` : avatar);
