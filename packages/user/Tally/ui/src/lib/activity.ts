import { displayAmount, humanToRaw, rawToFixed } from "@/lib/amount";
import type { ActivityEvent } from "@/lib/graphql";
import { tokenLabel } from "@/lib/token";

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
    "cycle_net",
    "forgive",
    "disown",
    "forwarded",
    "convert",
    "cash_out",
    "cash_in",
    // `relay` is older history, from before pool swaps were split by direction.
    "relay",
    "relay_out",
    "relay_in",
    "take",
    "fulfill",
]);
const CLAIM_KINDS = new Set(["sell_claim", "buy_claim"]);
const BOOK_KINDS = new Set(["deposit", "book", "book_auth", "rm_book_auth"]);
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

/**
 * The viewer's own token buy routed through the network. The row names no
 * pool, so its counterparty is the viewer: show "Network", not their name.
 */
export function isNetworkBuy(e: ActivityEvent, viewer: string): boolean {
    return e.kind === "relay_out" && e.counterparty === viewer;
}

export function kindLabel(kind: string): string {
    switch (kind) {
        case "forwarded":
            return "Forwarded";
        case "path_draw":
            return "Credit used";
        case "path_pay":
            return "Payment";
        case "deposit":
            return "Recorded payment";
        case "net":
            return "Cancelled out";
        case "cycle_net":
            return "Circular settlement";
        case "forgive":
            return "Write-off";
        case "disown":
            return "Disowned";
        case "convert":
            return "Currency switch";
        case "take":
            return "Trade";
        case "cash_out":
        case "cash_in":
            return "Token swap";
        case "relay":
        case "relay_out":
        case "relay_in":
            return "Swap";
        case "credit_line":
            return "Credit line";
        case "book":
            return "Charge";
        case "book_auth":
            return "Permission";
        case "rm_book_auth":
            return "Permission removed";
        case "rm_credit_line":
            return "Line removed";
        case "buy_claim":
            return "Debt bought";
        case "sell_claim":
            return "Debt sold";
        case "invoice":
            return "Invoice";
        case "please_book":
            return "Confirmation request";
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
            const youPaid = viewerDrewHop(e, viewer);
            const title = youPaid
                ? `You paid ${other} ${qty(e.amount, sym)}`
                : debtor === viewer
                  ? `You forwarded ${actor}'s payment of ${qty(e.amount, sym)} to ${other}`
                  : debtor
                    ? `${nameOf(debtor)} paid you ${qty(e.amount, sym)}`
                    : `${qty(e.amount, sym)} moved between you and ${other}`;
            const cancelled = qty(e.netted, sym);
            const detail =
                nettedRaw > 0n
                    ? youPaid
                        ? `${cancelled} of what ${other} owed you was cancelled out`
                        : `${cancelled} of what you owed was cancelled out`
                    : "";
            return { title, detail };
        }
        case "forwarded": {
            // Two hops of one payment, merged. The fee is the point, so it leads.
            const f = e.forwarded;
            if (!f) {
                return {
                    title: `You forwarded ${actor}'s payment`,
                    detail: "",
                };
            }
            const inQ = qty(f.inAmount, symbolOf(f.inAssetId));
            const outQ = qty(f.outAmount, symbolOf(f.outAssetId));
            const next = nameOf(f.next);
            const flow = `${inQ} in, ${outQ} forwarded to ${next}`;
            if (f.fee === undefined) {
                return {
                    title: `You forwarded ${actor}'s payment`,
                    detail: `${flow}. The currency changed, so the fee isn't shown.`,
                };
            }
            if (Number(f.fee) === 0) {
                return {
                    title: `You forwarded ${actor}'s payment`,
                    detail: `No fee · ${flow}`,
                };
            }
            return {
                title: `You earned ${qty(f.fee, sym)} forwarding ${actor}'s payment`,
                detail: flow,
            };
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
                    "Returned from your payment",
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
                ? `You recorded receiving ${qty(e.amount, sym)} from ${other}`
                : `${actor} recorded receiving ${qty(e.amount, sym)} from you`;
            const detail =
                nettedRaw > 0n
                    ? you
                        ? `${qty(e.netted, sym)} of what ${other} owed you was cancelled out`
                        : `${qty(e.netted, sym)} of what you owed ${actor} was cancelled out`
                    : you
                      ? `You owe ${other} ${qty(e.amount, sym)}`
                      : `${actor} owes you ${qty(e.amount, sym)}`;
            return { title, detail };
        }
        case "net":
            return {
                title: `${qty(e.amount, sym)} cancelled out`,
                detail: `You and ${other} owed each other`,
            };
        case "cycle_net":
            // Here the actor is this pair's debtor, not necessarily the signer.
            return {
                title: you
                    ? `You owe ${other} ${qty(e.amount, sym)} less`
                    : `${other} owes you ${qty(e.amount, sym)} less`,
                detail: "All debts in the circle fell by the same amount. No money moved.",
            };
        case "forgive": {
            const title = you
                ? `You wrote off ${qty(e.amount, sym)} that ${other} owed you`
                : `${actor} wrote off ${qty(e.amount, sym)} you owed them`;
            return { title, detail: "Debt cleared" };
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
                ? `You now owe ${other} ${qty(e.netted, otherSym)}`
                : `${other} now owes you ${qty(e.netted, otherSym)}`;
            const detail = you
                ? `Switched from ${qty(e.amount, sym)} you owed`
                : `Switched from ${qty(e.amount, sym)} they owed you`;
            return { title, detail };
        }
        case "take": {
            // amount is from-asset the taker owes the poster. netted is
            // to-asset the poster owes the taker. actor is the taker.
            const title = you
                ? `You traded with ${other}`
                : `${other} took your offer`;
            const detail = you
                ? `You owe them ${qty(e.amount, sym)}. They owe you ${qty(e.netted, otherSym)}.`
                : `They owe you ${qty(e.amount, sym)}. You owe them ${qty(e.netted, otherSym)}.`;
            return { title, detail };
        }
        case "cash_out":
            return {
                title: you
                    ? `You swapped ${qty(e.amount, sym)} for tokens`
                    : `${actor} swapped ${qty(e.amount, sym)} for your tokens`,
                detail: you
                    ? `Tokens from ${other}, and you owe them ${qty(e.amount, sym)}`
                    : `Paid from your tokens. They owe you ${qty(e.amount, sym)}`,
            };
        case "cash_in":
            return {
                title: you
                    ? `You swapped tokens for ${qty(e.amount, sym)}`
                    : `${actor} swapped tokens for ${qty(e.amount, sym)}`,
                detail: you
                    ? `Tokens sent to ${other}, who now owes you ${qty(e.amount, sym)}`
                    : `Tokens added to yours. You owe them ${qty(e.amount, sym)}`,
            };
        case "relay":
        case "relay_out":
        case "relay_in": {
            // A buy routed through the network. Memo: `{tokens} of token
            // {id} to {recipient}`, the tokens as a decimal. A direct swap
            // has no memo.
            const bought =
                e.kind === "relay_out"
                    ? memo?.match(/^(\S+) of token (\d+) to (\S+)$/)
                    : null;
            if (bought) {
                const tokens = `${bought[1]} ${tokenLabel(Number(bought[2]))}`;
                const recipient = bought[3];
                const paid = qty(e.amount, sym);
                if (isNetworkBuy(e, viewer)) {
                    // The buyer's row names no pool.
                    return recipient === viewer
                        ? {
                              title: `You bought ${tokens} for ${paid}`,
                              detail: "Through the network",
                          }
                        : {
                              title: `You bought ${tokens} for ${nameOf(recipient)}`,
                              detail: `Paid ${paid} through the network`,
                          };
                }
                return {
                    title: `${actor} bought ${tokens} from your pool`,
                    detail:
                        recipient === e.actor
                            ? `${paid} reached your pool`
                            : `${paid} reached your pool · Tokens paid to ${nameOf(recipient)}`,
                };
            }
            const title = you
                ? `You swapped ${qty(e.amount, sym)} with ${other}`
                : `${actor} swapped ${qty(e.amount, sym)} with you`;
            const detail =
                nettedRaw > 0n
                    ? `${qty(e.netted, sym)} of what was owed was cancelled out`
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
                ? `You asked ${other} to confirm ${qty(e.amount, sym)} you paid outside Tally`
                : `${actor} asked you to confirm ${qty(e.amount, sym)} paid outside Tally`;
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
                ? `You gave ${other} a ${qty(e.amount, sym)} credit line`
                : `${actor} gave you a ${qty(e.amount, sym)} credit line`;
            return {
                title,
                detail: you
                    ? `${other} can owe you up to that much`
                    : `You can owe ${actor} up to that much`,
            };
        }
        case "rm_credit_line": {
            const title = you
                ? `You removed ${other}'s credit line`
                : `${actor} removed your credit line`;
            return {
                title,
                detail: you
                    ? `${other} can't owe you more`
                    : `You can't owe ${actor} more`,
            };
        }
        case "book": {
            const title = you
                ? `You charged ${other} ${qty(e.amount, sym)}`
                : `${actor} charged you ${qty(e.amount, sym)}`;
            const detail =
                nettedRaw > 0n
                    ? `${qty(e.netted, sym)} of what was owed was cancelled out`
                    : you
                      ? "Using the permission they gave you"
                      : "Using the permission you gave";
            return {
                title,
                detail: memo ? `${detail} · ${memo}` : detail,
            };
        }
        case "book_auth": {
            const title = you
                ? `You let ${other} charge expenses to you, up to ${qty(e.amount, sym)}`
                : `${actor} let you charge expenses to them, up to ${qty(e.amount, sym)}`;
            return {
                title,
                detail: "Lasts until it's used up or removed",
            };
        }
        case "rm_book_auth": {
            const title = you
                ? `You removed ${other}'s permission to charge you`
                : `${actor} removed your permission to charge them`;
            return { title, detail: "" };
        }
        case "sell_claim":
        case "buy_claim": {
            const on = debtor ? `${nameOf(debtor)}'s debt` : "a debt";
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

/** The hop where the viewer drew on the next account, on someone else's payment. */
const isForwardedOut = (e: ActivityEvent, viewer: string) =>
    e.kind === "path_draw" &&
    e.actor !== viewer &&
    pathHopDebtor(e) === viewer;

/** The hop where someone else's payment drew on the viewer. */
const isForwardedIn = (e: ActivityEvent, viewer: string) => {
    const debtor = pathHopDebtor(e);
    return (
        e.kind === "path_draw" &&
        e.actor !== viewer &&
        debtor !== undefined &&
        debtor !== viewer &&
        e.counterparty === debtor
    );
};

/**
 * A payment you forwarded is two rows in your history: the hop where someone
 * drew on you, then the hop where you drew on the next account. They are
 * written back to back in one transaction, so they sit side by side with the
 * same time and the same payer. Fold each such pair into one row.
 *
 * `events` is newest first. Rows have no transaction id, so only an adjacent
 * pair that matches counts. This only sees your whole history. A feed filtered
 * to one person holds just one of the two rows, and is left alone.
 */
export function mergeForwarded(
    events: ActivityEvent[],
    viewer: string,
    precisionOf: (assetId: number) => number,
): ActivityEvent[] {
    const merged: ActivityEvent[] = [];
    for (let i = 0; i < events.length; i++) {
        const sent = events[i];
        const got = events[i + 1];
        const pair =
            got !== undefined &&
            sent.blockTime !== undefined &&
            sent.blockTime === got.blockTime &&
            sent.actor === got.actor &&
            isForwardedOut(sent, viewer) &&
            isForwardedIn(got, viewer);
        if (!pair) {
            merged.push(sent);
            continue;
        }
        // Same currency: what came in less what went out is what you kept.
        let fee: string | undefined;
        if (got.assetId === sent.assetId) {
            const prec = precisionOf(got.assetId);
            const inRaw = humanToRaw(got.amount || "0", prec);
            const outRaw = humanToRaw(sent.amount || "0", prec);
            fee = rawToFixed(inRaw > outRaw ? inRaw - outRaw : 0n, prec);
        }
        merged.push({
            id: sent.id,
            account: sent.account,
            counterparty: sent.actor,
            assetId: got.assetId,
            kind: "forwarded",
            amount: fee ?? got.amount,
            netted: "0",
            otherAssetId: sent.assetId,
            actor: sent.actor,
            requestId: 0,
            memo: "",
            blockTime: sent.blockTime,
            forwarded: {
                inAmount: got.amount,
                inAssetId: got.assetId,
                outAmount: sent.amount,
                outAssetId: sent.assetId,
                next: sent.counterparty,
                fee,
            },
        });
        i++;
    }
    return merged;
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
