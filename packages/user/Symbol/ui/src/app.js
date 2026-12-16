// The symbol app's page: a VIEW of its client plugin. It draws what the
// plugin answers and tells it what the person did. It holds no credential,
// makes no request of its own, and never builds another app's address or
// action: a payment is the wallet's, asked for by the plugin, and where the
// person must decide, the wallet asks in its own page.
import { account, needsUser, plugin, proceed, walletToken } from './host.js';
import { ANOTHER, BACK, accountName, asked, failureText, keepDraft, needHtml, offerHtml, purchaseHtml, takeDraft, tokenNumber, yoursHtml } from './view.js';

const $ = id => document.getElementById(id);
const PAGE = 20;
const state = {
  user: null, offer: null, name: '', where: 'token', tokenText: '', choice: null, busy: false, need: null,
  rows: [], more: null, failed: '', putting: null,
  // The person's own tokens (the wallet's list, through the plugin), and what the picker holds.
  mine: null, picked: '',
};
let asking = 0, looking = 0;

function say(text, kind = '') { $('result').textContent = text; $('result').className = `result ${kind}`; }

function draw() {
  $('who').innerHTML = state.user ? accountName(state.user) : '';
  $('sign-in').hidden = !!state.user; $('sign-out').hidden = !state.user;
  $('offer').innerHTML = offerHtml(state.offer); $('offer').className = `offer ${state.offer?.state ?? ''}`;
  const focused = document.activeElement?.id === 'token', at = focused ? document.activeElement.selectionStart : 0;
  $('purchase').hidden = !state.offer || state.offer.state !== 'for-sale';
  $('purchase').innerHTML = state.need ? needHtml(state.need) : purchaseHtml(state.offer, { ...state, signedIn: !!state.user, walletToken });
  if (focused && $('token')) { $('token').focus(); $('token').setSelectionRange(at, at); }
  $('yours').innerHTML = yoursHtml({ signedIn: !!state.user, rows: state.rows, more: !!state.more, failed: state.failed, putting: state.putting });
}

// ---- reads
async function check(name) {
  const mine = ++asking;
  state.need = null; say('');
  try {
    const offer = await plugin.call('offer', { name });
    if (mine !== asking) return;
    state.offer = offer; state.name = name.trim().toLowerCase();
  } catch (error) { if (mine === asking) { state.offer = null; say(failureText(error), 'bad'); } }
  draw();
}
async function lookUpToken() {
  const id = tokenNumber(state.tokenText), mine = ++looking;
  state.choice = null;
  if (id !== null) {
    try { const choice = await plugin.call('token', { token: id }); if (mine === looking) state.choice = choice; }
    catch (error) { if (mine === looking) state.choice = { token: { id, label: '', note: '' }, problem: failureText(error) }; }
  }
  draw();
}
async function readYours(after = null) {
  if (!state.user) { state.rows = []; state.more = null; return draw(); }
  try {
    const page = await plugin.call('free_symbols', { page: { first: PAGE, after, last: null, before: null } });
    const rows = page.edges.map(edge => edge.node);
    state.rows = after ? [...state.rows, ...rows] : rows;
    // (A connection reaches a page as the library writes one: `pageInfo`, `hasNextPage`, `endCursor`.)
    state.more = page.pageInfo.hasNextPage ? page.pageInfo.endCursor : null; state.failed = '';
  } catch (error) { state.failed = failureText(error); state.rows = []; state.more = null; }
  draw();
}

// The person's own tokens to choose from. `ask` false: a look, and nobody is
// asked anything (without the person's grant the plugin answers "ask", and
// the page offers a button). `ask` true: the person pressed; the wallet
// asks them (in the dock, in its own frame on top; on a host of its own the
// wallet's sentence and one button are shown, as for a payment).
async function readMine(ask = false) {
  if (!state.user) { state.mine = null; return; }
  try { state.mine = await plugin.call('my_tokens', { ask }); state.need = null; }
  catch (error) {
    const need = ask ? needsUser(error) : null;
    if (need) state.need = need; else if (ask) say(failureText(error), 'bad');
    if (!state.mine) state.mine = { state: 'ask', tokens: [], more: false };
  }
  // A token that came with the address, or was typed, that is in the list: chosen there.
  if (state.mine?.state === 'shown' && state.tokenText && !state.picked) state.picked = state.mine.tokens.some(t => String(t.token.id) === state.tokenText.trim()) ? state.tokenText.trim() : ANOTHER;
  draw();
}

// ---- commands
// One purchase is one call: the plugin asks the wallet for the payment and
// adds its own action to the same transaction. In the dock the call is
// answered after the person decided in the wallet's frame. On a host of
// its own the wallet's refusal names where they decide: its sentence and
// one button are shown, the draft is kept, and on the way back the page
// asks again by itself, the same.
async function buy(draft) {
  if (state.busy) return;
  state.busy = true; state.need = null; say(''); draw();
  try {
    const done = await plugin.call('buy', { token: draft.where === 'later' ? 0 : tokenNumber(draft.token), name: draft.name, max_price: String(draft.most), back: BACK });
    say(done.text, 'ok');
    state.offer = null; state.choice = null; state.tokenText = ''; state.picked = ''; $('symbol').value = '';
    readYours(); readMine(false);
  } catch (error) {
    const need = needsUser(error);
    if (need) { keepDraft(sessionStorage, draft, Date.now()); state.need = need; }
    else say(failureText(error), 'bad');
  } finally { state.busy = false; draw(); }
}
const draftNow = () => ({ user: state.user, name: state.name, most: state.offer.price_units, where: state.where, token: state.tokenText });

async function putOn(name, tokenText) {
  const token = tokenNumber(tokenText);
  if (token === null) return say('Type the number of one of your tokens.', 'bad');
  // (The token has a symbol now: the list of the person's tokens is read again, so that it says so.)
  try { const done = await plugin.call('put_on', { token, name }); say(done.text, 'ok'); state.putting = null; state.choice = null; state.picked = ''; state.tokenText = ''; readYours(); readMine(false); }
  catch (error) { say(failureText(error), 'bad'); }
}

// ---- what the person does
$('find').addEventListener('submit', event => { event.preventDefault(); check($('symbol').value); });
$('symbol').addEventListener('input', () => { if (state.offer) { state.offer = null; state.need = null; draw(); } });
$('purchase').addEventListener('change', event => {
  if (event.target.name === 'where') { state.where = event.target.value; draw(); }
  // The picker: one of the person's tokens (what the plugin said of it is at hand), or "another": its number is typed.
  if (event.target.id === 'pick') {
    state.picked = event.target.value;
    if (state.picked === ANOTHER) { state.tokenText = ''; state.choice = null; }
    else { state.tokenText = state.picked; state.choice = state.mine.tokens.find(t => String(t.token.id) === state.picked) ?? null; }
    draw();
  }
});
$('purchase').addEventListener('input', event => {
  if (event.target.id === 'token') { state.tokenText = event.target.value; lookUpToken(); }
});
document.addEventListener('click', event => {
  const act = event.target.closest('[data-act]')?.dataset;
  if (!act) return;
  if (act.act === 'buy') buy(draftNow());
  else if (act.act === 'proceed' && state.need) proceed(state.need);
  else if (act.act === 'sign-in') account.signIn();
  else if (act.act === 'see-tokens') readMine(true);
  else if (act.act === 'put') { state.putting = act.name; draw(); }
  else if (act.act === 'cancel-put') { state.putting = null; draw(); }
  else if (act.act === 'more' && state.more) readYours(state.more);
});
document.addEventListener('submit', event => {
  const form = event.target.closest('form[data-put]');
  if (!form) return;
  event.preventDefault(); putOn(form.dataset.put, new FormData(form).get('token'));
});
$('sign-in').addEventListener('click', () => account.signIn());
$('sign-out').addEventListener('click', () => account.signOut());

// ---- start
const came = asked(location.search);
if (came.resume || came.token || came.name) history.replaceState(null, '', location.pathname);
async function entered(user) {
  state.user = user ?? null; state.mine = null; state.picked = '';
  draw(); readYours(); readMine(false);
}
account.on('change', user => { if ((user ?? null) !== state.user) { state.offer = null; state.need = null; state.choice = null; entered(user); } });
const user = await account.ready;
await entered(user);
// Back from the wallet: the same purchase, asked again, once. The outcome
// is whatever the plugin answers now; nothing in the address is believed.
// (Taken out of the store here, before anything is asked: it is used once. Kept more than ten minutes ago, it only
// fills the form: the purchase is then the person's press.)
const kept = takeDraft(sessionStorage, state.user, Date.now());
if (came.resume && kept) {
  $('symbol').value = kept.name.toUpperCase(); state.where = kept.where; state.tokenText = String(kept.token ?? '');
  await check(kept.name);
  if (state.where === 'token') await lookUpToken();
  if (!kept.fresh) say('That was more than ten minutes ago. Check it and press Buy.');
  else if (state.offer?.state === 'for-sale') buy({ user: state.user, name: kept.name, most: kept.most, where: kept.where, token: kept.token });
} else {
  // From the wallet's "Get a symbol" on a token's page: that token, to start with.
  if (came.token) { state.tokenText = String(came.token); lookUpToken(); }
  if (came.name) { $('symbol').value = came.name.toUpperCase(); check(came.name); }
}
