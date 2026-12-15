// What the page draws, as text: every function here is pure, so the unit
// tests hold the page to what a person reads. The words about a name, a
// price and a purchase are the PLUGIN's (the terminal shows the same); this
// file adds the page's own few (labels, buttons, the tips).

export const esc = text => String(text ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

/** An (i) with a short explainer. */
export const info = (tip, label = 'More about this') => `<button class="info" type="button" aria-label="${esc(label)}" data-tip="${esc(tip)}">i</button>`;

/** THE ONE PLACE an account's name is drawn: `@name`, whole, in one style. */
export const accountName = name => `<span class="account-name" data-account="${esc(name)}">@${esc(name)}</span>`;

export const TIPS = {
  price: 'The price moves with demand: it rises when names of this length sell quickly and falls when they do not. You never pay more than the price shown here.',
  owned: 'The name becomes an account right away, and your account owns it: you decide who uses it.',
};

/**
 * Under the name field: the name as the account it is or would be, and the
 * plugin's sentence about it. Text that cannot be a name is not drawn as an
 * account's.
 */
export function offerHtml(offer) {
  if (!offer) return '';
  const name = offer.state === 'not-a-name' ? '' : accountName(offer.name);
  const tip = offer.state === 'for-sale' ? ' ' + info(TIPS.price, 'About the price') : '';
  return `${name}<span data-offer="${esc(offer.state)}">${esc(offer.says)}</span>${tip}`;
}

/** The one button, for a name that is for sale. The name that matters is on it. */
export function purchaseHtml(offer, { busy, signedIn }) {
  if (!offer || offer.state !== 'for-sale') return '';
  if (!signedIn) return `<p class="soft">Sign in to buy this name.</p><button class="buy" type="button" data-act="sign-in">Sign in</button>`;
  return `<button class="buy" type="button" data-act="buy"${busy ? ' disabled' : ''}>${busy ? 'Buying…' : `Buy ${accountName(offer.name)} for ${esc(offer.price)} ${esc(offer.paid_in.label)}`}</button> ${info(TIPS.owned, 'About owning a name')}`;
}

/** What a purchase answered: the account, and the plugin's sentence. */
export const doneHtml = done => `${accountName(done.name)}<span data-done>${esc(done.text)}</span>`;

/**
 * The person must decide in another app's page first (on a host of its
 * own only): that app's sentence, as it said it, and ONE button.
 */
export function needHtml(need) {
  const app = need.app === 'tokens' ? 'your wallet' : accountName(need.app);
  return `<div class="need" data-need="${esc(need.app)}"><p>${esc(need.sentence)}</p><button type="button" data-act="proceed">Continue in ${app}</button></div>`;
}

/** A failure as a person reads it: the sentence, without the kind in front. */
export function failureText(error) {
  const message = String(error?.message ?? error ?? '');
  const cut = /^(declined|chain|plugin|host|not-signed-in|unknown-outcome): ([\s\S]+)$/.exec(message);
  return cut ? cut[2] : message;
}

/** A name as an account has it: what a draft or an address may carry. */
const NAME = /^[a-z][a-z0-9-]{0,23}$/;
/** An amount as the plugin gave it: a count, or its digits where it is too large for one. */
const isAmount = most => (typeof most === 'number' && Number.isSafeInteger(most) && most >= 0) || (typeof most === 'string' && /^\d{1,20}$/.test(most));

// ---- the draft kept across a visit to the wallet (own host only)
const DRAFT = 'namemarket-draft';
/** What the person had chosen, kept for the account that chose it. */
export function keepDraft(storage, draft) { storage.setItem(DRAFT, JSON.stringify(draft)); }
export function takeDraft(storage, user) {
  let draft = null;
  try { draft = JSON.parse(storage.getItem(DRAFT) ?? 'null'); } catch { /* not ours */ }
  storage.removeItem(DRAFT);
  const fine = draft && draft.user === user && typeof draft.name === 'string' && NAME.test(draft.name) && isAmount(draft.most);
  return fine ? draft : null;
}
/** Where the wallet sends the person back: this page, asking to go on. */
export const BACK = '/?resume=1';
/** What the address asks of the page: go on with the kept draft; a name to start with. */
export function asked(search) {
  const q = new URLSearchParams(search);
  const name = (q.get('name') ?? '').toLowerCase();
  return { resume: q.get('resume') === '1', name: NAME.test(name) ? name : '' };
}
