import { displayAmount, humanToRaw } from "@/lib/amount";
import type { ActivityEvent } from "@/lib/graphql";

export type ActivityFilter =
    | "all"
    | "payments"
    | "claims"
    | "books"
    | "requests"
    | "lines";

const PAYMENT_KINDS = new Set([
    "path_draw",
    "path_pay",
    "deposit",
    "net",
    "forgive",
    "disown",
    "convert",
    "cash_out",
    "cash_in",
    "relay",
    "take",
    "fulfill",
]);
const CLAIM_KINDS = new Set(["sell_claim", "buy_claim"]);
const BOOK_KINDS = new Set(["book", "book_auth", "rm_book_auth"]);
const REQUEST_KINDS = new Set([
    "invoice",
    "please_book",
    "fulfill",
    "req_cancel",
]);
const LINE_KINDS = new Set(["credit_line", "rm_credit_line"]);

/** FX rows name a second asset. A zero `otherAssetId` is unset. */
export function eventTouchesAsset(
    event: ActivityEvent,
    assetId: number,
): boolean {
    return (
        event.assetId === assetId ||
        (event.otherAssetId !== 0 && event.otherAssetId === assetId)
    );
}

export function activityMatches(
    kind: string,
    filter: ActivityFilter,
): boolean {
    if (filter === "all") return true;
    if (filter === "payments") return PAYMENT_KINDS.has(kind);
    if (filter === "claims") return CLAIM_KINDS.has(kind);
    if (filter === "books") return BOOK_KINDS.has(kind);
    if (filter === "requests") return REQUEST_KINDS.has(kind);
    return LINE_KINDS.has(kind);
}

export function kindLabel(kind: string): string {
    switch (kind) {
        case "path_draw":
            return "Path hop";
        case "path_pay":
            return "Payment";
        case "deposit":
            return "Deposit";
        case "net":
            return "Net";
        case "forgive":
            return "Write-off";
        case "disown":
            return "Disowned";
        case "convert":
            return "Convert";
        case "take":
            return "Trade";
        case "cash_out":
            return "Cash out";
        case "cash_in":
            return "Cash in";
        case "relay":
            return "Pool";
        case "credit_line":
            return "Credit line";
        case "book":
            return "Booked";
        case "book_auth":
            return "Book-auth";
        case "rm_book_auth":
            return "Revoke book-auth";
        case "rm_credit_line":
            return "Remove line";
        case "buy_claim":
            return "Buy claim";
        case "sell_claim":
            return "Sell claim";
        case "invoice":
            return "Invoice";
        case "please_book":
            return "Deposit request";
        case "fulfill":
            return "Invoice paid";
        case "req_cancel":
            return "Cancel request";
        default:
            return kind;
    }
}

/** Hop debtor on a path_draw row. Empty on older rows and other kinds. */
export function pathHopDebtor(e: ActivityEvent): string | undefined {
    if (e.kind !== "path_draw") return undefined;
    return namedAccount(e.memo);
}

/**
 * The viewer drew this hop.
 *
 * A memo names the hop debtor. Without one (rows written before that), the
 * actor was treated as the debtor, which is what those feeds already showed.
 */
export function viewerDrewHop(e: ActivityEvent, viewer: string): boolean {
    if (e.actor !== viewer) return false;
    const debtor = pathHopDebtor(e);
    return !debtor || debtor === viewer;
}

/**
 * A new row worth a toast. path_draw toasts unless the viewer drew that hop.
 * A return that credits the payer is not a draw they made, so it still toasts.
 * Every other kind toasts when someone else is the actor.
 */
export function isIncomingActivity(e: ActivityEvent, viewer: string): boolean {
    if (e.kind === "path_draw") return !viewerDrewHop(e, viewer);
    return e.actor !== viewer;
}

function namedAccount(s: string | undefined): string | undefined {
    const t = s?.trim();
    if (!t || t === "0") return undefined;
    return t;
}

function qty(amount: string, symbol: string): string {
    return `${displayAmount(amount)} ${symbol}`;
}

export function describeEvent(
    e: ActivityEvent,
    viewer: string,
    symbolOf: (id: number) => string,
    precisionOf: (id: number) => number,
    label: (account: string) => string = (a) => a,
): { title: string; detail: string } {
    const sym = symbolOf(e.assetId);
    const prec = precisionOf(e.assetId);
    const amt = displayAmount(e.amount);
    const netted = displayAmount(e.netted);
    const otherSym = symbolOf(e.otherAssetId);
    const nettedRaw = humanToRaw(e.netted || "0", prec);
    const you = e.actor === viewer;
    const nameOf = (account: string) =>
        namedAccount(account) ? label(account) : account;
    const other = nameOf(e.counterparty);
    const actor = nameOf(e.actor);
    const req =
        e.requestId && e.requestId > 0 ? `invoice #${e.requestId}` : "";
    const memo = e.memo?.trim();
    const debtor = namedAccount(e.kind === "sell_claim" || e.kind === "buy_claim" ? memo : undefined);

    switch (e.kind) {
        case "path_draw": {
            // Actor is the path payer on every hop, so a middleman is not you.
            // Memo is the hop debtor. Creditor and debtor do not share a sentence.
            const debtor = pathHopDebtor(e);
            const title = viewerDrewHop(e, viewer)
                ? `You drew ${qty(e.amount, sym)} on ${other}`
                : debtor === viewer
                  ? `${actor}'s path drew ${qty(e.amount, sym)} on your line`
                  : debtor
                    ? `${nameOf(debtor)} drew ${qty(e.amount, sym)} on you`
                    : `Hop draw of ${qty(e.amount, sym)} between you and ${other}`;
            const detail =
                nettedRaw > 0n
                    ? `Path hop · auto-netted ${qty(e.netted, sym)}`
                    : "Path hop";
            return { title, detail };
        }
        case "path_pay": {
            const same = e.otherAssetId === e.assetId;
            const gotSym = same ? sym : otherSym;
            // A cross-asset return names the payer on both sides. That claim
            // is what came back, not a payment to themselves.
            if (e.account === e.counterparty) {
                const title = same
                    ? `Your ${qty(e.amount, sym)} came back to you`
                    : `Your ${qty(e.amount, sym)} came back as ${qty(e.netted, gotSym)} owed to you`;
                const bits = [
                    "Claim from the path",
                    memo?.startsWith("pay-auth ") ? "Repeating payment" : req,
                ].filter(Boolean);
                return { title, detail: bits.join(" · ") };
            }
            const title = you
                ? `You paid ${other} ${qty(e.netted, gotSym)}`
                : `${actor} paid you ${qty(e.netted, gotSym)}`;
            const repeating = memo?.startsWith("pay-auth ");
            const bits = [
                you ? `To ${other}` : `From ${actor}`,
                !same || amt !== netted ? `sent ${qty(e.amount, sym)}` : "",
                repeating ? "Repeating payment" : req,
            ].filter(Boolean);
            return { title, detail: bits.join(" · ") };
        }
        case "deposit": {
            const title = you
                ? `You booked a deposit of ${qty(e.amount, sym)}`
                : `${actor} booked a deposit of ${qty(e.amount, sym)}`;
            const detail =
                nettedRaw > 0n
                    ? `Auto-netted ${qty(e.netted, sym)} · ${other}`
                    : `Liability booked · ${other}`;
            return { title, detail };
        }
        case "net":
            return {
                title: `Netted ${qty(e.amount, sym)}`,
                detail: `Mutual claims cancelled · ${other}`,
            };
        case "forgive": {
            const title = you
                ? `You wrote off ${qty(e.amount, sym)}`
                : `${actor} wrote off ${qty(e.amount, sym)}`;
            return { title, detail: `Claim on ${other}` };
        }
        case "disown": {
            const title = you
                ? `You disowned ${qty(e.amount, sym)} of what you owed`
                : `${actor} disowned ${qty(e.amount, sym)} of what they owed you`;
            // The creditor never signed this, so say what happened to them.
            // The memo is the debtor's reason, so it comes first.
            const effect = you
                ? `Your debt to ${other} is smaller. They did not sign this.`
                : `Your claim on ${actor} is smaller. You did not sign this.`;
            return {
                title,
                detail: memo ? `“${memo}” · ${effect}` : effect,
            };
        }
        case "convert": {
            // amount is the from-asset that was rebooked. netted is the new
            // to-asset debt. actor is the debtor of that new claim.
            const title = you
                ? `You owe ${other} ${qty(e.netted, otherSym)}`
                : `${other} owes you ${qty(e.netted, otherSym)}`;
            const detail = you
                ? `Rebooked from ${qty(e.amount, sym)} you owed`
                : `Rebooked from ${qty(e.amount, sym)} they owed you`;
            return { title, detail };
        }
        case "take": {
            // amount is from-asset the taker owes the poster. netted is
            // to-asset the poster owes the taker. actor is the taker.
            const title = you
                ? `You owe ${other} ${qty(e.amount, sym)}`
                : `${other} owes you ${qty(e.amount, sym)}`;
            const detail = you
                ? `${other} owes you ${qty(e.netted, otherSym)}`
                : `You owe ${other} ${qty(e.netted, otherSym)}`;
            return { title, detail };
        }
        case "cash_out":
            return {
                title: you
                    ? `You cashed out ${qty(e.amount, sym)}`
                    : `${actor} cashed out ${qty(e.amount, sym)}`,
                detail: `Tokens from vault · ${other}`,
            };
        case "cash_in":
            return {
                title: you
                    ? `You cashed in ${qty(e.amount, sym)}`
                    : `${actor} cashed in ${qty(e.amount, sym)}`,
                detail: `Tokens into vault · ${other}`,
            };
        case "relay": {
            const title = you
                ? `You swapped ${qty(e.amount, sym)} on the pool`
                : `${actor} swapped ${qty(e.amount, sym)} on the pool`;
            const detail =
                nettedRaw > 0n
                    ? `Auto-netted ${qty(e.netted, sym)} · ${other}`
                    : `With ${other}`;
            return { title, detail };
        }
        case "invoice": {
            const who =
                other === "0" || !other
                    ? "anyone"
                    : other;
            const title = you
                ? `You invoiced ${who} ${qty(e.amount, sym)}`
                : `${actor} invoiced you ${qty(e.amount, sym)}`;
            return {
                title,
                detail: [req, memo].filter(Boolean).join(" · ") || who,
            };
        }
        case "please_book": {
            const title = you
                ? `You asked ${other} to book ${qty(e.amount, sym)}`
                : `${actor} asked you to book ${qty(e.amount, sym)}`;
            return {
                title,
                detail: [req, memo].filter(Boolean).join(" · ") || other,
            };
        }
        case "fulfill": {
            const title = you
                ? `You paid ${other}'s ${req || "invoice"} · ${qty(e.amount, sym)}`
                : `${actor} paid your ${req || "invoice"} · ${qty(e.amount, sym)}`;
            return { title, detail: memo || other };
        }
        case "req_cancel": {
            const title = you
                ? `You cancelled ${req || "a request"} for ${qty(e.amount, sym)}`
                : `${actor} cancelled ${req || "a request"}`;
            return { title, detail: memo || other };
        }
        case "credit_line": {
            const title = you
                ? `You lined ${other} for ${qty(e.amount, sym)}`
                : `${actor} lined you for ${qty(e.amount, sym)}`;
            return { title, detail: `Credit line · ${other}` };
        }
        case "rm_credit_line": {
            const title = you
                ? `You removed your line to ${other}`
                : `${actor} removed their line to you`;
            return { title, detail: `Credit line erased` };
        }
        case "book": {
            const title = you
                ? `You booked ${qty(e.amount, sym)} onto ${other}`
                : `${actor} booked ${qty(e.amount, sym)} onto you`;
            const detail =
                nettedRaw > 0n
                    ? `Auto-netted ${qty(e.netted, sym)}`
                    : "Authorized expense";
            return {
                title,
                detail: memo ? `${detail} · ${memo}` : detail,
            };
        }
        case "book_auth": {
            const title = you
                ? `You allowed ${other} to book up to ${qty(e.amount, sym)}`
                : `${actor} allowed you to book up to ${qty(e.amount, sym)}`;
            return { title, detail: "Standing book-auth" };
        }
        case "rm_book_auth": {
            const title = you
                ? `You revoked book-auth for ${other}`
                : `${actor} revoked your book-auth`;
            return { title, detail: "Standing book-auth removed" };
        }
        case "sell_claim":
        case "buy_claim": {
            const on = debtor ? `${nameOf(debtor)}'s debt` : "a claim";
            const proceeds = qty(e.netted, sym);
            if (e.kind === "sell_claim") {
                const title = you
                    ? `You sold ${qty(e.amount, sym)} of ${on} to ${other}`
                    : `${actor} sold you ${qty(e.amount, sym)} of ${on}`;
                const detail = you
                    ? `${other} owes you ${proceeds}`
                    : `You owe ${actor} ${proceeds}`;
                return { title, detail };
            }
            const title = you
                ? `You bought ${qty(e.amount, sym)} of ${on} from ${other}`
                : `${actor} bought ${qty(e.amount, sym)} of ${on} from you`;
            const detail = you
                ? `You owe ${other} ${proceeds}`
                : `${actor} owes you ${proceeds}`;
            return { title, detail };
        }
        default:
            return {
                title: `${kindLabel(e.kind)} · ${qty(e.amount, sym)}`,
                detail: other,
            };
    }
}

export function formatWhen(blockTime?: string): string {
    if (!blockTime) return "";
    const d = new Date(blockTime);
    if (Number.isNaN(d.getTime())) return blockTime;
    return d.toLocaleString(undefined, {
        dateStyle: "medium",
        timeStyle: "short",
    });
}

/**
 * A row to make noise about. A disown cuts someone's claim without their
 * signature, so it should not read like an ordinary event.
 */
export function isAlertEvent(e: ActivityEvent): boolean {
    return e.kind === "disown";
}

/**
 * Identifies one history row. The row's own id is unique. Without it, fall
 * back to its fields, which two identical events in one second would share.
 */
export function eventKey(e: ActivityEvent): string {
    if (e.id) return e.id;
    return [
        e.blockTime ?? "",
        e.kind,
        e.counterparty,
        e.assetId,
        e.amount,
        e.netted,
        e.actor,
        e.requestId ?? 0,
        e.memo ?? "",
    ].join("|");
}
