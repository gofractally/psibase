// The addresses the page reads and writes: its own (`?market=<number>`,
// `/account[?token=<id>]`), the wallet's pages, where funds are moved, and
// every app's site by its account name. And the line that says whether news
// of the chain is arriving.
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

// ---- "your account at this app": the route every trustee app answers
//   https://<trustee>.<root>/account[?token=<id>]
// (the wallet links to it from an account it shows that this app holds).
/** What the address asks for: the account view, and of which token (null: all). */
export function accountRoute(pathname, search) {
  if (!/^\/account\/?$/.test(pathname)) return null;
  const token = new URLSearchParams(search).get('token');
  return { token: token && /^\d{1,10}$/.test(token) && Number(token) > 0 && Number(token) <= 0xffffffff ? String(Number(token)) : null };
}
/** This page's address for a view: `/account` or `/`, the market kept. */
export function viewUrl(current, view) {
  const url = new URL(current); url.pathname = view === 'account' ? '/account' : '/';
  if (view !== 'account') url.searchParams.delete('token');
  return url.href;
}
// "This account in your wallet": the wallet's route for one account it shows,
//   https://tokens2.<root>/token/<id>/<trustee>/<type>[/<tag>]
/** The wallet's page of the trading balance the exchange holds in `token`. */
export function walletAccount(token, tag = '', location = globalThis.location) {
  const trustee = location.hostname.split('.')[0];
  return `${walletOrigin(location)}/token/${encodeURIComponent(token)}/${trustee}/${KIND_FUNDS}${tag ? '/' + encodeURIComponent(tag) : ''}`;
}

// ---- account names
// THE ONE PLACE an account's name is drawn: `account(name)`. An account is
// always written `@name`, whole and exact (never shortened, re-cased or
// broken across lines), in one style (the class `account-name`, with `data-account`: the look the wallet's session fixed for every app): the `@` is the
// mark that does not depend on colour. Where there is something to open it
// is a link in the same style: an APP's name opens its site,
// https://<account>.<root> (or `href`, where the caller has a better place:
// "this account in your wallet"). A person's name is not a link (what it
// opens is not decided). Whether a name is an app's is the caller's to say:
// the page knows it of the names it writes itself (this app, the wallet)
// and never guesses it of a name it was given. It is NEVER applied to text a
// user or another app wrote: a memo is not searched for @words.
const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;
const escapeHtml = text => String(text).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
/** The site of an app: `https://<account>.<root>`; null for what is not an account name. */
export function appSite(name, location = globalThis.location) {
  if (!ACCOUNT.test(String(name))) return null;
  return `${location.protocol}//${name}.${location.host.split('.').slice(1).join('.')}`;
}
/** The account this page is the site of. */
export const thisApp = (location = globalThis.location) => location.hostname.split('.')[0];
/** An account's name where no markup can be (an option of a select, a title): `@name`. */
export const accountText = name => `@${name}`;
/** An account's name as HTML. `{ app: true }`: an app (a link to its site); `{ href }`: a link to that address. */
export function account(name, { app = false, href = null } = {}, location = globalThis.location) {
  const text = escapeHtml(accountText(name)), to = href || (app ? appSite(name, location) : null), mark = `class="account-name" data-account="${escapeHtml(name)}"`;
  return to ? `<a ${mark} href="${escapeHtml(to)}">${text}</a>` : `<span ${mark}>${text}</span>`;
}
/** Text somebody else wrote (a memo), as HTML: escaped, and nothing in it is taken for an account. */
export const foreignText = text => escapeHtml(text);

// ---- is news of the chain arriving
// What the plugin heard (`liveness()`: the head block it heard of, the
// block what it holds is as of, the thresholds) and how long ago, by this
// page's clock. Every network fact is from what the host delivered; the
// clock only counts the age up. "Heard" is when THIS DEVICE was told, not
// the block's own time (no notice carries that).
const age = ms => { const s = Math.max(0, Math.floor(ms / 1000)); return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`; };
/**
 * `l`: the plugin's answer; `quietMs`: how long since the page last heard
 * of a block (or of this answer). Gives the state and the line.
 */
export function livenessLine(l, quietMs) {
  if (!l || !l.head || l.state === 'off') return { state: 'off', text: 'Not following the chain (no market is open, or nobody is signed in)' };
  const stallMs = Number(l.stall_ms ?? l.stallMs ?? 5000), behindBy = Number(l.behind_blocks ?? l.behindBlocks ?? 3);
  const heard = l.heard ? ` (${l.heard} UTC)` : '';
  if (quietMs > stallMs) {
    return {
      state: 'stalled',
      text: `STALLED · no news from the node for ${age(quietMs)} · last block heard ${l.head}${heard} · ` +
        (l.live ? 'the stream is open and silent: the chain stopped or this connection hangs (the page cannot tell which)' : 'this connection’s stream ended and is being asked for again'),
    };
  }
  if (l.head > l.block + behindBy) return { state: 'behind', text: `BEHIND · data at block ${l.block}, head ${l.head} · heard ${age(quietMs)} ago${heard}` };
  return { state: 'fresh', text: `Head block ${l.head} · heard ${age(quietMs)} ago${heard} · data at block ${l.block}` };
}
