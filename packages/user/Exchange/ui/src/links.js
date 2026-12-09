// The addresses the page reads and writes: its own (`?market=<number>`,
// `/account[?token=<id>]`), the wallet's pages, what a request names, and
// every app's site by its account name.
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

// ---- the wallet
// Moving funds between the user's wallet and what the exchange holds for
// them (the trading balance) is the WALLET's transfer. The page never
// builds it and never links to it with the amounts: it calls its own
// plugin (`place` of a deposit or a withdrawal), the plugin asks the
// wallet's plugin, and the wallet decides whether the person must be asked.
// In the dock the wallet asks in its own frame and the call is answered
// afterwards. On a host of its own the call fails with `needs-user`, which
// names the wallet's request: the page shows the wallet's sentence and ONE
// button, and on the way back asks again by itself (app.js, "THE HOST").
const walletOrigin = (location) => `${location.protocol}//tokens.${location.host.split('.').slice(1).join('.')}`;
/** The kind of a trading balance in the token ledger (`{exchange, user, 16}`). */
export const KIND_FUNDS = 16;
/** The wallet's own pages: a token's, its history, its settings (standing permissions). */
export const walletPage = (path = '/', location = globalThis.location) => walletOrigin(location) + path;
/**
 * What a `needs-user` failure names, as the plugin passed it on
 * (`needs-user: <app> <id>: <that app's sentence>`): the app whose page
 * asks, its sentence, and its approval page (the fixed address every
 * owning app serves:
 *   https://<app>.<root>/approve.html?request=<id>&user=<account>).
 * Null for any other failure, and with nobody signed in. For a host whose
 * library does not say this itself yet (app.js, "THE HOST"): nothing else
 * reads a request's id, and no amount or token is ever put in an address.
 */
export function needFrom(message, user, location = globalThis.location) {
  const found = /^needs-user: ([a-z][a-z0-9-]{0,17}) ([A-Za-z0-9_-]{1,64}): ([\s\S]*)$/.exec(String(message ?? ''));
  if (!found || !user) return null;
  const [, app, request, sentence] = found;
  const root = location.host.split('.').slice(1).join('.');
  return { app, sentence, hop: `${location.protocol}//${app}.${root}/approve.html?${new URLSearchParams({ request, user })}` };
}
/** A failure as a person reads it: the sentence, without the kind in front. */
export function failureText(error) {
  const message = String(error?.message ?? error ?? '');
  const cut = /^(declined|chain|plugin|host|not-signed-in|unknown-outcome): ([\s\S]+)$/.exec(message);
  return cut ? cut[2] : message;
}
/** The path the wallet brings the person back to (the plugin's `BACK`), and whether the address is it. */
export const cameBackFromWallet = search => new URLSearchParams(search).get('funds') === 'back';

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
//   https://tokens.<root>/token/<id>/<trustee>/<type>[/<tag>]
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
