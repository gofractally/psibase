// A payment request is a link to the payer's own wallet with the transfer
// filled in: /send?to=<account>&token=<id>&amount=<decimal>&memo=<text>.
// A link this app makes names the token by number, which never changes;
// one written by hand may name it by symbol (token=cfe).
// Nothing about it is on chain, and it is the only place this app puts
// anything in an address.
import { MAX_MEMO_BYTES, byteLength } from "./decimal";

export type PaymentRequest = {
    to?: string;
    token?: number;
    /** The token by symbol, where the link gave no number. */
    symbol?: string;
    amount?: string;
    memo?: string;
};

const ACCOUNT = /^[a-z0-9][a-z0-9-]{0,17}$/;
const DECIMAL = /^\d{1,20}(\.\d{1,18})?$/;
const SYMBOL = /^[A-Za-z]{3,7}$/;

export function buildRequestLink(origin: string, request: PaymentRequest) {
    const params = new URLSearchParams();
    if (request.to) params.set("to", request.to);
    if (request.token) params.set("token", String(request.token));
    if (request.amount) params.set("amount", request.amount);
    if (request.memo) params.set("memo", request.memo);
    return `${origin}/send?${params}`;
}

/**
 * What a link asks for. A link is written by somebody else, so each part
 * is kept only if it has the form it should; the rest is dropped and the
 * payer fills it in.
 */
export function parseRequest(params: URLSearchParams): PaymentRequest {
    const request: PaymentRequest = {};
    const to = params.get("to");
    if (to && ACCOUNT.test(to)) request.to = to;
    const token = params.get("token");
    if (token && /^[1-9]\d{0,9}$/.test(token) && Number(token) <= 0xffffffff) {
        request.token = Number(token);
    } else if (token && SYMBOL.test(token)) {
        request.symbol = token.toLowerCase();
    }
    const amount = params.get("amount");
    if (amount && DECIMAL.test(amount)) request.amount = amount;
    const memo = params.get("memo");
    if (memo && byteLength(memo) <= MAX_MEMO_BYTES) request.memo = memo;
    return request;
}

// An invoice is another app's request to be paid, opened in the payer's
// own wallet: /invoice?to=<account>&token=<id or symbol>&amount=<decimal>
// &memo=<text>&return=<address>. The wallet shows who is to be paid, how
// much and what for; the user pays or declines there, on the wallet's own
// page, and is then sent back to the app.
//
// The address to go back to is somebody else's choice, so it is followed
// only if it is the site of the account that is paid: `to`'s own host on
// this network. Otherwise an app could use the wallet to send a visitor
// anywhere with "paid" attached.
//
// What the wallet adds to that address (`status=paid` or
// `status=declined`) proves nothing to the app: anybody can open that
// address. The app learns that it was paid from the chain.
export type Invoice = {
    to: string;
    token?: number;
    /** The token by symbol, where the address gave no number. */
    symbol?: string;
    amount: string;
    memo: string;
    /** Where to go afterwards, if the address is one the wallet follows. */
    returnTo?: string;
    /** A return address that was given and is not followed. */
    refusedReturn?: string;
};

/**
 * What the address asks for, or why it is not an invoice. `root` is the
 * network's host, with its port ("psibase.io", "psibase.localhost:8080").
 */
export function parseInvoice(
    params: URLSearchParams,
    root: string,
): { invoice: Invoice } | { problem: string } {
    const asked = parseRequest(params);
    if (!asked.to) return { problem: "It does not say who is to be paid." };
    if (asked.token === undefined && asked.symbol === undefined)
        return { problem: "It does not say which token." };
    if (!asked.amount || !/[1-9]/.test(asked.amount))
        return { problem: "It does not say how much." };
    const invoice: Invoice = {
        to: asked.to,
        token: asked.token,
        symbol: asked.symbol,
        amount: asked.amount,
        memo: asked.memo ?? "",
    };
    Object.assign(invoice, returnOf(params, asked.to, root));
    return { invoice };
}

/**
 * The address the link asks to go back to, if it is one the wallet
 * follows: a page of `account`'s own site on this network.
 */
function returnOf(
    params: URLSearchParams,
    account: string,
    root: string,
): { returnTo?: string; refusedReturn?: string } {
    const given = params.get("return");
    if (!given) return {};
    let url: URL | undefined;
    try {
        url = new URL(given);
    } catch {
        url = undefined;
    }
    return url && url.protocol === "https:" && url.host === `${account}.${root}`
        ? { returnTo: url.href }
        : { refusedReturn: given.slice(0, 200) };
}

/** The address to go back to, saying what the user did. */
export function invoiceReturn(
    returnTo: string,
    status: "paid" | "declined" | "allowed",
) {
    const url = new URL(returnTo);
    url.searchParams.set("status", status);
    return url.href;
}

// A permission request is an app asking to take payments from the user's
// balance without the wallet's page each time, opened in the user's own
// wallet: /permission-request?app=<account>&token=<id or symbol>
// &each=<decimal>&total=<decimal>&days=<1 to 366>&user=<account>
// &return=<address>. The wallet shows what is asked; the user allows or
// declines on the wallet's own page, and is then sent back to the app,
// under the same rule as for an invoice.
//
// Unlike a payment link, nothing here is dropped and filled in by the
// user: a request that does not say everything is not shown as one.
export type PermissionRequest = {
    app: string;
    token?: number;
    /** The token by symbol, where the address gave no number. */
    symbol?: string;
    /** The most one payment may be, and the most in any `days` days. */
    each: string;
    total: string;
    days: number;
    /** Who the app showed as signed in, if it said. */
    user?: string;
    returnTo?: string;
    refusedReturn?: string;
};

export const MAX_PERMISSION_DAYS = 366;

export function parsePermissionRequest(
    params: URLSearchParams,
    root: string,
): { request: PermissionRequest } | { problem: string } {
    const app = params.get("app");
    if (!app || !ACCOUNT.test(app))
        return { problem: "It does not say which app asks." };
    const named = parseRequest(
        new URLSearchParams({ token: params.get("token") ?? "" }),
    );
    const symbol = params.get("symbol");
    const bySymbol =
        named.symbol ??
        (symbol && SYMBOL.test(symbol) ? symbol.toLowerCase() : undefined);
    if (named.token === undefined && bySymbol === undefined)
        return { problem: "It does not say which token." };
    const amount = (name: string) => {
        const text = params.get(name);
        return text && DECIMAL.test(text) && /[1-9]/.test(text)
            ? text
            : undefined;
    };
    const each = amount("each");
    const total = amount("total");
    if (!each)
        return { problem: "It does not say how much one payment may be." };
    if (!total)
        return { problem: "It does not say how much may be taken in all." };
    const days = params.get("days") ?? "";
    if (!/^[1-9]\d{0,2}$/.test(days) || Number(days) > MAX_PERMISSION_DAYS)
        return {
            problem: `It does not say over how many days, from 1 to ${MAX_PERMISSION_DAYS}.`,
        };
    const user = params.get("user");
    if (user && !ACCOUNT.test(user))
        return { problem: "It does not say whose account it asks about." };
    return {
        request: {
            app,
            token: named.token,
            symbol: named.token === undefined ? bySymbol : undefined,
            each,
            total,
            days: Number(days),
            user: user ?? undefined,
            ...returnOf(params, app, root),
        },
    };
}

/** "30 days", "1 day". */
export const daysText = (days: number) =>
    days === 1 ? "1 day" : `${days} days`;
