// The addresses the page reads and writes: its own (`?market=<number>`), and
// the wallet's pages, where funds are moved.
//
// ---- this page's own address
// Deep links: `?market=<number>` opens that market.
const marketId = value => {
  if(typeof value!=='string'||!/^\d+$/.test(value))return null;
  const n=BigInt(value);return n>0n&&n<=(1n<<64n)-1n?String(n):null;
};
// A draft kept across a visit to the sign-in page or the wallet names the
// market it was written for: an old address-bar query cannot override it.
export function initialMarket(search,draft){
  return marketId(draft?.market)||marketId(new URLSearchParams(search).get('market'));
}
export function marketUrl(current,id){
  const normalized=marketId(String(id));if(!normalized)throw new Error('Invalid market ID.');
  const url=new URL(current);url.searchParams.set('market',normalized);return url.href;
}

// ---- the wallet's pages
// Moving funds between the user's wallet and what the exchange holds for
// them (the trading balance) is the WALLET's transfer. In a browser a
// transaction that crosses apps cannot be approved yet, and a plugin no
// page has opened is not loaded for another app's page, so today this is a
// LINK to the wallet's own page, carrying what was asked:
//
//   https://tokens2.<root>/deposit?custodian=exchange&kind=16&token=<id>&amount=<decimal>&return=<address>
//   https://tokens2.<root>/withdraw?...      (the same parts; amount and return optional)
//
// (the wallet's pages of head: Tokens2 ui/src/pages/custody.tsx; what they
// read of the address is ui/src/lib/request-link.ts `parseCustody`: these
// five parts and nothing else. `amount` must be plain decimal digits, no
// separators, or the wallet drops it; `return` must be https on this app's
// own host, or the wallet does not follow it.)
//
// The wallet shows it filled in and the user confirms THERE. It follows
// `return` only to a page of the custodian's own site, and appends
// status=deposited / withdrawn / cancelled, which proves nothing: back here
// the page reads the trading balance again through the plugin.
//
// THE ONE PLACE that decides it. When the browser can ask the user about a
// transaction of two apps, `moveFunds` becomes
//   exchange.call('place', { draft: { kind, token, amount, ... } })
// (the plugin's `deposit` / `withdraw`, one transaction, the offer made in
// it) and nothing else in the page changes.
//
// Never a link to the wallet's /send: a plain transfer to the account
// `exchange` is not a deposit.
const walletOrigin = (location) => `${location.protocol}//tokens2.${location.host.split('.').slice(1).join('.')}`;
/** The escrow type of a trading balance (`exchange.<user>.16`). */
export const KIND_FUNDS = 16;
/**
 * `kind`: "deposit" or "withdraw"; `amount`: plain decimal text ("" for
 * none); `back`: the address of this page to come back to ("" for none).
 * `needsOffer`: before a deposit the exchange must have offered the token
 * (the wallet's page refuses otherwise): the caller asks the plugin's
 * `offered(token)` and has `offer(token)` made first.
 */
export function moveFunds(kind, token, amount, back = '', location = globalThis.location) {
  if (kind !== 'deposit' && kind !== 'withdraw') throw new Error('deposit or withdraw');
  const params = new URLSearchParams({ custodian: location.hostname.split('.')[0], kind: String(KIND_FUNDS), token: String(token) });
  if (amount) params.set('amount', amount);
  if (back) params.set('return', back);
  return { how: 'link', needsOffer: kind === 'deposit', url: `${walletOrigin(location)}/${kind}?${params}` };
}
/** The wallet's own pages: a token's, its history, its settings (standing permissions). */
export const walletPage = (path = '/', location = globalThis.location) => walletOrigin(location) + path;
