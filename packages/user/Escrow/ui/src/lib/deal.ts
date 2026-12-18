// What a ticket IS for the account looking at it: its state in words, and
// exactly the steps that account may take now. Nothing here touches the
// network or React, so all of it is tested directly (deal.test.ts).

export type Token = {
    precision: number;
    /** What the token is called, shown exactly as given. */
    label: string;
    cancelled: boolean;
    issuerRun: boolean;
};

/** A ticket as the query service answers it. Amounts are digits, in the token's smallest unit. */
export type Ticket = {
    /** The ticket's number, as decimal digits (a 64-bit number: too wide for a JSON number). */
    id: string;
    open: boolean;
    tokenId: number;
    buyer: string;
    seller: string;
    agent: string;
    expires: number;
    roles: string[];
    full: boolean;
    /** The seed its buyer opened it under; null where it is not read (and for a ticket that is over). */
    seed: number | null;
    window: number | null;
    releasedAt: number | null;
    disputed: boolean | null;
    proposer: string | null;
    proposalToSeller: string | null;
    proposalToBuyer: string | null;
    held: string | null;
    releasedToSeller: string | null;
    releasedToBuyer: string | null;
    heldTerms: number | null;
    token: Token | null;
};

const units = (digits: string | null | undefined): bigint =>
    digits ? BigInt(digits) : 0n;

/** An amount in the token's smallest unit, as a decimal: 1250 of 2 places is "12.50". */
export function formatUnits(digits: string | bigint, precision: number): string {
    const text = digits.toString().padStart(precision + 1, "0");
    if (precision === 0) return text;
    return `${text.slice(0, -precision)}.${text.slice(-precision)}`;
}

/** The token as a ticket names it: its label, or its number where the token could not be read. */
export function tokenLabel(tokenId: number, token: Token | null): string {
    return token?.label || `token ${tokenId}`;
}

/** "12.50 alice.GOLD" */
export function amountText(
    digits: string | null,
    ticket: Pick<Ticket, "tokenId" | "token">,
): string {
    const precision = ticket.token?.precision ?? 0;
    return `${formatUnits(digits ?? "0", precision)} ${tokenLabel(ticket.tokenId, ticket.token)}`;
}

export type State =
    /** The named agent of a ticket that is not disputed: told no more. */
    | "agent-waiting"
    | "open"
    | "disputed"
    | "proposal"
    /** Nothing is held; what was released to the seller waits to be collected. */
    | "paid"
    | "over";

export const STATE_WORDS: Record<State, string> = {
    "agent-waiting": "Not disputed",
    open: "Open",
    disputed: "Disputed",
    proposal: "Settlement proposed",
    paid: "Paid, waiting to be collected",
    over: "Over",
};

/** The ticket's states, the one that matters most first. */
export function statesOf(t: Ticket): State[] {
    if (!t.full) return ["agent-waiting"];
    if (!t.open) return ["over"];
    const states: State[] = [];
    if (units(t.held) === 0n && units(t.releasedToSeller) > 0n)
        states.push("paid");
    if (t.disputed) states.push("disputed");
    if (t.proposer) states.push("proposal");
    return states.length ? states : ["open"];
}

export type Step =
    | "release"
    | "refund"
    | "dispute"
    | "propose"
    | "accept"
    | "withdraw"
    | "claim"
    | "reclaim"
    | "resolve"
    | "collect"
    | "finish"
    | "abandon";

/**
 * EXACTLY THE STEPS `me` MAY TAKE ON THE TICKET AT `now` (seconds), as the
 * escrow's rules have them (escrow-core): the service is the judge, this
 * only keeps a page from offering what would be refused.
 */
export function stepsOf(t: Ticket, me: string, now: number): Step[] {
    if (!t.full) return [];
    const held = units(t.held);
    const toSeller = units(t.releasedToSeller);
    const toBuyer = units(t.releasedToBuyer);
    const buyer = me === t.buyer;
    const seller = me === t.seller;
    const steps: Step[] = [];
    const mine = buyer ? toBuyer : seller ? toSeller : 0n;
    if (!t.open) return mine > 0n ? ["collect"] : [];

    if (t.token?.cancelled) {
        // Nothing moves any more: the ticket can only be closed.
        return buyer || seller || me === t.agent ? ["abandon"] : [];
    }
    if (buyer || seller) {
        if (held > 0n) steps.push(buyer ? "release" : "refund");
        // The buyer's dispute is what stops the seller's claim: it comes
        // before the expiry. The seller disputes at any time.
        if (!t.disputed && (seller || now < t.expires)) steps.push("dispute");
        if (held > 0n) steps.push("propose");
        if (t.proposer === me) steps.push("withdraw");
        else if (
            t.proposer &&
            held > 0n &&
            units(t.proposalToSeller) + units(t.proposalToBuyer) === held
        )
            steps.push("accept");
        if (seller && held > 0n && !t.disputed && now >= t.expires)
            steps.push("claim");
        if (
            buyer &&
            toSeller > 0n &&
            (t.releasedAt ?? 0) > 0 &&
            now >= (t.releasedAt ?? 0) + (t.window ?? 0)
        )
            steps.push("reclaim");
        if (mine > 0n) steps.push("collect");
        if (held === 0n && toSeller === 0n) steps.push("finish");
    }
    if (me === t.agent && t.disputed && held > 0n) steps.push("resolve");
    return steps;
}

/** A length of time in words: 90 is "1 minute 30 seconds". */
export function durationText(seconds: number): string {
    if (seconds <= 0) return "0 seconds";
    const parts: string[] = [];
    const take = (size: number, name: string) => {
        const n = Math.floor(seconds / size);
        seconds -= n * size;
        if (n > 0) parts.push(`${n} ${name}${n === 1 ? "" : "s"}`);
    };
    take(86400, "day");
    take(3600, "hour");
    take(60, "minute");
    take(1, "second");
    return parts.slice(0, 2).join(" ");
}

/** The seconds of a term a form gave as a number and a unit. */
export function termSeconds(count: string, unit: string): number | null {
    if (!/^\d{1,6}$/.test(count.trim())) return null;
    const each = { seconds: 1, minutes: 60, hours: 3600, days: 86400 }[unit];
    if (!each) return null;
    const seconds = Number(count.trim()) * each;
    return seconds >= 1 && seconds <= 365 * 86400 ? seconds : null;
}

/** The bytes of a text as the service counts a memo: UTF-8. */
export const memoBytes = (text: string): number =>
    new TextEncoder().encode(text).length;

/** The wallet's page for a token's rows (what is held for the account). */
export function walletRowsUrl(root: string, tokenId: number): string {
    return `${root}/token/${tokenId}/addresses`;
}

/**
 * A NEW DEAL'S SEED: 32 random bits, not 0. THE ONE PLACE a deal's seed is
 * made. It tags the row the amount is set aside in, and the escrow keeps
 * it in the ticket: the ticket's NUMBER is the escrow's own, made when the
 * transaction runs, and the page finds its new ticket by the buyer and
 * this seed. (Drawn by the page and handed to the plugin: the host
 * runs a plugin call again after asking the key vault, and a plugin that
 * drew a new number each run would never build the transaction that was
 * signed.)
 */
export function newSeed(random: () => number = () => crypto.getRandomValues(new Uint32Array(1))[0]!): number {
    for (;;) {
        const seed = random() >>> 0;
        if (seed !== 0) return seed;
    }
}

const MAX_NUMBER = (1n << 64n) - 1n;

/**
 * A TICKET'S NUMBER from the text that names it (in an address, in a
 * query's answer): decimal digits and nothing else, no leading zero, not 0,
 * at most 64 bits. Null for anything else: a ticket is never named by hex
 * digits. The number is what the plugin takes.
 */
export function ticketNumber(text: string): bigint | null {
    if (!/^[1-9][0-9]{0,19}$/.test(text)) return null;
    const number = BigInt(text);
    return number <= MAX_NUMBER ? number : null;
}

/** A ticket as a page names it: "#12". */
export function ticketName(id: string): string {
    return `#${id}`;
}

/** The newest of the tickets a buyer opened under a seed (the query `opened`): the one it just opened. */
export function newestOpened<T extends { id: string; buyer: string; seed: number | null }>(
    tickets: T[],
    buyer: string,
    seed: number,
): T | null {
    let newest: T | null = null;
    for (const t of tickets) {
        const number = ticketNumber(t.id);
        if (number === null || t.buyer !== buyer || t.seed !== seed) continue;
        if (newest === null || number > ticketNumber(newest.id)!) newest = t;
    }
    return newest;
}
