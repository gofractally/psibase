// The name market's page: a VIEW of its client plugin. It draws what the
// plugin answers and tells it what the person did. It holds no credential,
// makes no request of its own, and never builds another app's address or
// action: a payment is the wallet's, asked for by the plugin, and where the
// person must decide, the wallet asks in its own page.
import { account, needsUser, plugin, proceed } from './host.js';
import { BACK, accountName, asked, doneHtml, failureText, keepDraft, needHtml, offerHtml, purchaseHtml, takeDraft } from './view.js';

const $ = id => document.getElementById(id);
const state = { user: null, offer: null, busy: false, need: null };
let asking = 0;

function say(text, kind = '') { $('result').textContent = text; $('result').className = `result ${kind}`; }

function draw() {
  $('who').innerHTML = state.user ? accountName(state.user) : '';
  $('sign-in').hidden = !!state.user; $('sign-out').hidden = !state.user;
  $('offer').innerHTML = offerHtml(state.offer); $('offer').className = `offer ${state.offer?.state ?? ''}`;
  $('purchase').hidden = !state.offer || state.offer.state !== 'for-sale';
  $('purchase').innerHTML = state.need ? needHtml(state.need) : purchaseHtml(state.offer, { busy: state.busy, signedIn: !!state.user });
}

// ---- reads
async function check(name) {
  const mine = ++asking;
  state.need = null; say('');
  try {
    const offer = await plugin.call('offer', { name });
    if (mine !== asking) return;
    state.offer = offer;
  } catch (error) { if (mine === asking) { state.offer = null; say(failureText(error), 'bad'); } }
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
    const done = await plugin.call('buy', { name: draft.name, max_price: draft.most, back: BACK });
    state.offer = null; $('name').value = '';
    $('result').innerHTML = doneHtml(done); $('result').className = 'result ok';
  } catch (error) {
    const need = needsUser(error);
    if (need) { keepDraft(sessionStorage, draft); state.need = need; }
    else say(failureText(error), 'bad');
  } finally { state.busy = false; draw(); }
}
const draftNow = () => ({ user: state.user, name: state.offer.name, most: state.offer.price_units });

// ---- what the person does
$('find').addEventListener('submit', event => { event.preventDefault(); check($('name').value); });
$('name').addEventListener('input', () => { if (state.offer) { state.offer = null; state.need = null; draw(); } });
document.addEventListener('click', event => {
  const act = event.target.closest('[data-act]')?.dataset;
  if (!act) return;
  if (act.act === 'buy' && state.offer?.state === 'for-sale') buy(draftNow());
  else if (act.act === 'proceed' && state.need) proceed(state.need);
  else if (act.act === 'sign-in') account.signIn();
});
$('sign-in').addEventListener('click', () => account.signIn());
$('sign-out').addEventListener('click', () => account.signOut());

// ---- start
const came = asked(location.search);
if (came.resume || came.name) history.replaceState(null, '', location.pathname);
account.on('change', user => { if ((user ?? null) !== state.user) { state.user = user ?? null; state.offer = null; state.need = null; draw(); } });
state.user = (await account.ready) ?? null;
draw();
// Back from the wallet: the same purchase, asked again, once. The outcome
// is whatever the plugin answers now; nothing in the address is believed.
const kept = takeDraft(sessionStorage, state.user);
if (came.resume && kept) {
  $('name').value = kept.name;
  await check(kept.name);
  if (state.offer?.state === 'for-sale') buy({ ...kept, user: state.user });
} else if (came.name) { $('name').value = came.name; check(came.name); }
