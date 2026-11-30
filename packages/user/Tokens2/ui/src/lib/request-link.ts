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
