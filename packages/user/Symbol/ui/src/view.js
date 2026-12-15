// What the page draws, as text: every function here is pure, so the unit
// tests hold the page to what a person reads. The words about a name, a
// price, a token and a purchase are the PLUGIN's (the terminal shows the
// same); this file adds the page's own few (labels, buttons, the tips).

export const esc = text => String(text ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

/** An (i) with a short explainer. */
export const info = (tip, label = 'More about this') => `<button class="info" type="button" aria-label="${esc(label)}" data-tip="${esc(tip)}">i</button>`;

/** THE ONE PLACE an account's name is drawn: `@name`, whole, in one style. */
export const accountName = name => `<span class="account-name" data-account="${esc(name)}">@${esc(name)}</span>`;

/**
 * A token as the wallet calls it (the plugin's `TokenLabel`): its symbol
 * with an (i) that says its creator's name for it, or that name itself.
 * Never a bare number.
 */
export function tokenName(token) {
  const note = token.note ? ' ' + info(`${token.note}: the name its creator gave it.`, 'About this token') : '';
  return `<span class="token-name" data-token="${esc(token.id)}">${esc(token.label)}</span>${note}`;
}

export const TIPS = {
  price: 'The price moves with demand: it rises when symbols of this length sell quickly and falls when they do not. You never pay more than the price shown here.',
  token: 'Only the account that created a token can give it a symbol. A token that is not in your list can be given by its number, shown on its page in your wallet.',
  see: 'Your wallet will ask whether Symbols may see the tokens you created. Without it, you can still give a token by its number.',
  later: 'The symbol is yours right away. It stays here under "Your symbols" until you put it on a token.',
};

/** The line under the name field: the plugin's sentence about it. */
export function offerHtml(offer) {
  if (!offer) return '';
  const tip = offer.state === 'for-sale' ? ' ' + info(TIPS.price, 'About the price') : '';
  return `<span data-offer="${esc(offer.state)}">${esc(offer.says)}</span>${tip}`;
}

/** The picker's value for "a token that is not in the list": its number is typed. */
export const ANOTHER = 'another';

/**
 * One plain line where the chosen token has no name of its own yet, with
 * the wallet's page where a token is named. `walletToken(id)`: that page's
 * address (host.js). Nothing where the token has a name.
 */
export function unnamedHtml(choice, walletToken) {
  if (!choice || !choice.unnamed || choice.problem) return '';
  return `<p class="soft unnamed" data-unnamed="${esc(choice.token.id)}">This token has no name of its own yet. <a href="${esc(walletToken(choice.token.id))}" target="_blank" rel="noopener">Name it in your wallet</a> ${info('A name is how your token is shown where it has no symbol. You choose it once, in your wallet; it cannot be changed later.', 'About naming a token')}</p>`;
}

/**
 * The person's own tokens to choose from (the plugin's `MyTokens`, which is
 * the wallet's list), or the way to them. `picked`: the chosen token's
 * number as text, or `ANOTHER`.
 */
export function pickerHtml(mine, picked) {
  if (!mine) return '';
  if (mine.state === 'ask') return `<button type="button" class="quiet" data-act="see-tokens">Choose from my tokens</button> ${info(TIPS.see, 'About choosing from your tokens')}`;
  if (mine.state !== 'shown') return '';
  if (!mine.tokens.length) return '<span class="soft" data-no-tokens>You have not created a token yet. You can create one in your wallet.</span>';
  const option = t => `<option value="${esc(t.token.id)}"${String(t.token.id) === String(picked) ? ' selected' : ''}${t.problem ? ' disabled' : ''}>${esc(t.token.label)}${t.problem ? ` (has a symbol)` : ''}</option>`;
  return `<select id="pick" aria-label="One of your tokens"><option value=""${picked ? '' : ' selected'} disabled>Choose a token…</option>${mine.tokens.map(option).join('')}<option value="${ANOTHER}"${picked === ANOTHER ? ' selected' : ''}>Another token…</option></select>`;
}

/**
 * Where the symbol goes, and the one button. `mine`: the person's own
 * tokens (null: not read yet); `picked`: what the picker holds; `choice`:
 * what the plugin said of the token chosen or typed (null: none yet);
 * `where`: "token" or "later". The number is typed only for "another
 * token", or where the list is not shown.
 */
export function purchaseHtml(offer, { where, tokenText, choice, busy, signedIn, mine = null, picked = '', walletToken = () => '#' }) {
  if (!offer || offer.state !== 'for-sale') return '';
  if (!signedIn) return `<p class="soft">Sign in to buy ${esc(offer.symbol)}.</p><button class="buy" type="button" data-act="sign-in">Sign in</button>`;
  const said = !choice ? '' : choice.problem ? `<span class="problem" data-token-problem>${esc(choice.problem)}</span>` : tokenName(choice.token);
  const ready = where === 'later' || (choice && !choice.problem);
  const listed = mine?.state === 'shown' && mine.tokens.length > 0;
  const typed = !listed || picked === ANOTHER;
  return `<div class="choose" role="radiogroup" aria-label="Where the symbol goes">
  <label class="choice"><input type="radio" name="where" value="token"${where === 'token' ? ' checked' : ''}> <span>Put it on one of my tokens ${info(TIPS.token, 'About choosing a token')}</span></label>
  <div class="token-line"${where === 'token' ? '' : ' hidden'}>${pickerHtml(mine, picked)}<input id="token" inputmode="numeric" maxlength="10" placeholder="Token number" aria-label="Token number" value="${esc(tokenText)}"${typed ? '' : ' hidden'}> <span id="token-said">${said}</span></div>
  ${where === 'token' ? unnamedHtml(choice, walletToken) : ''}
  <label class="choice"><input type="radio" name="where" value="later"${where === 'later' ? ' checked' : ''}> <span>Keep it for later ${info(TIPS.later, 'About keeping a symbol')}</span></label>
</div>
<button class="buy" type="button" data-act="buy"${ready && !busy ? '' : ' disabled'}>${busy ? 'Buying…' : `Buy ${esc(offer.symbol)} for ${esc(offer.price)} ${esc(offer.paid_in.label)}`}</button>`;
}

/**
 * The person must decide in another app's page first (on a host of its
 * own only): that app's sentence, as it said it, and ONE button.
 */
export function needHtml(need) {
  const app = need.app === 'tokens' ? 'your wallet' : `@${need.app}`;
  return `<div class="need" data-need="${esc(need.app)}"><p>${esc(need.sentence)}</p><button type="button" data-act="proceed">Continue in ${esc(app)}</button></div>`;
}

/** The person's symbols that are on no token. */
export function yoursHtml({ signedIn, rows, more, failed, putting }) {
  if (!signedIn) return '<p class="soft">Sign in to see your symbols.</p>';
  if (failed) return `<p class="problem">Your symbols could not be shown: ${esc(failed)}</p>`;
  if (!rows.length) return '<p class="soft">You have no symbols waiting. One you buy "for later" appears here.</p>';
  const row = s => `<li data-symbol="${esc(s.symbol)}"><span class="sym">${esc(s.symbol.toUpperCase())}</span>${putting === s.symbol
    ? `<form class="put" data-put="${esc(s.symbol)}"><input name="token" inputmode="numeric" maxlength="10" placeholder="Token number" aria-label="Token number for ${esc(s.symbol.toUpperCase())}" required><button type="submit">Put on</button><button type="button" class="quiet" data-act="cancel-put">Cancel</button></form>`
    : `<button type="button" class="quiet" data-act="put" data-name="${esc(s.symbol)}">Put on a token</button>`}</li>`;
  return `<ul class="yours">${rows.map(row).join('')}</ul>${more ? '<p><button type="button" class="quiet" data-act="more">Show more</button></p>' : ''}`;
}

/** A token's number as typed: digits only, 1 to 4294967295; null otherwise. */
export function tokenNumber(text) {
  const t = String(text ?? '').trim();
  if (!/^\d{1,10}$/.test(t)) return null;
  const n = Number(t);
  return n > 0 && n <= 0xffffffff ? n : null;
}

/** A failure as a person reads it: the sentence, without the kind in front. */
export function failureText(error) {
  const message = String(error?.message ?? error ?? '');
  const cut = /^(declined|chain|plugin|host|not-signed-in|unknown-outcome): ([\s\S]+)$/.exec(message);
  return cut ? cut[2] : message;
}

// ---- the draft kept across a visit to the wallet (own host only)
const DRAFT = 'symbol-draft';
/** How long a draft kept for a visit to the wallet may be bought by itself on the return. */
export const KEPT_FOR_MS = 10 * 60 * 1000;
/** What the person had chosen, kept for the account that chose it, with when. */
export function keepDraft(storage, draft, now) { storage.setItem(DRAFT, JSON.stringify({ ...draft, at: now })); }
/**
 * The draft kept for this account, ONCE: it is removed as it is read. `fresh`: it was kept within `KEPT_FOR_MS`
 * (the purchase may be asked again by itself); otherwise it only fills the form and the person presses Buy.
 */
export function takeDraft(storage, user, now) {
  let draft = null;
  try { draft = JSON.parse(storage.getItem(DRAFT) ?? 'null'); } catch { /* not ours */ }
  storage.removeItem(DRAFT);
  const fine = draft && draft.user === user && typeof draft.name === 'string' && /^[a-z]{3,7}$/.test(draft.name)
    && /^\d{1,20}$/.test(String(draft.most)) && (draft.where === 'later' || tokenNumber(draft.token) !== null);
  return fine ? { ...draft, fresh: typeof draft.at === 'number' && draft.at <= now && now - draft.at <= KEPT_FOR_MS } : null;
}
/** Where the wallet sends the person back: this page, asking to go on. */
export const BACK = '/?resume=1';
/** What the address asks of the page: go on with the kept draft; a token to start with (the wallet's link). */
export function asked(search) {
  const q = new URLSearchParams(search);
  return { resume: q.get('resume') === '1', token: tokenNumber(q.get('token')), name: /^[A-Za-z]{3,7}$/.test(q.get('name') ?? '') ? q.get('name').toLowerCase() : '' };
}
