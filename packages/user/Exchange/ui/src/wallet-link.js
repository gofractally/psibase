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
