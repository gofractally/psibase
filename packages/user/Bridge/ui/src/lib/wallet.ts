// The wallet's own pages, where the person confirms what leaves and
// enters their balance (the two-step mode: `mode.ts`). As the Exchange's
// page links to them (Exchange/ui/src/links.js `moveFunds`); what they
// read of the address is Tokens/ui/src/lib/request-link.ts `parseCustody`:
//
//   https://tokens.<network>/deposit?custodian=bridge&kind=16&token=<id>&amount=<decimal>&return=<address>
//   https://tokens.<network>/withdraw?…     (the same parts)
//
// `amount` is plain decimal digits or the wallet drops it; `return` must
// be https on this app's own host or the wallet does not follow it. The
// wallet comes back to it with `status=deposited`, `withdrawn` or
// `cancelled` added, which proves nothing: back here the page reads what
// the bridge holds again through the plugin.

/** The kind of a deposit at the bridge in the token ledger (`{bridge, account, 16}`). */
export const KIND_DEPOSIT = 16;

type Where = { protocol: string; host: string; hostname: string; origin: string };

const networkOf = (where: Where) => where.host.split(".").slice(1).join(".");

/** An amount as the wallet's address takes it: digits and a point, nothing else. */
const plain = (amount: string) => amount.trim().replace(/[,\s]/g, "");

/** The wallet's page that puts `amount` of a token in at the bridge, or takes it out. */
export const walletPage = (way: "deposit" | "withdraw", token: number, amount: string, back: string, where: Where): string => {
    const params = new URLSearchParams({ custodian: where.hostname.split(".")[0], kind: String(KIND_DEPOSIT), token: String(token) });
    if (/^[0-9]+(\.[0-9]+)?$/.test(plain(amount))) params.set("amount", plain(amount));
    if (back) params.set("return", back);
    return `${where.protocol}//tokens.${networkOf(where)}/${way}?${params}`;
};

/** What the send form holds, to be put back when the person returns from the wallet. */
export type Draft = { token: string; amount: string; chain: string; receiver: string; days: string };

/** The address the wallet returns to after an amount was put in: the page, with the form's values. */
export const backToSend = (draft: Draft, where: Where): string =>
    `${where.origin}/?${new URLSearchParams({ back: "send", token: draft.token, amount: draft.amount, chain: draft.chain, receiver: draft.receiver, days: draft.days })}`;

/** The address the wallet returns to after an amount was taken out. */
export const backToReceived = (where: Where): string => `${where.origin}/?${new URLSearchParams({ back: "received" })}`;

/** What the page was returned to with, if it was: which part, what the wallet said was done, and the form's values. */
export type Returned = { to: "send" | "received"; status: string; draft: Draft };

export const returned = (search: string): Returned | null => {
    const params = new URLSearchParams(search);
    const to = params.get("back");
    if (to !== "send" && to !== "received") return null;
    const of = (name: string) => params.get(name) ?? "";
    return { to, status: of("status"), draft: { token: of("token"), amount: of("amount"), chain: of("chain"), receiver: of("receiver"), days: of("days") } };
};
