// What the page draws of the plugin's display-ready answers, as HTML text:
// a ticket (`Form`), an estimate, a row of the user's own with its actions
// (`Shown`), the user's history, the line of news. Nothing here decides a
// word, a figure, a default or which action a row offers: those are the
// plugin's, so that the terminal says the same of the same state (the cases
// both are held to: client-plugin/tests/view-cases.json, test/draw.test.mjs).
// No DOM is touched here.

// What a person typed in a field goes to the plugin AS TYPED, less the
// spaces around it: ".1", "1." and "1,000" are the plugin's to read or to
// refuse in its words (client-plugin/src/ticket.rs `atoms`; the cases are
// client-plugin/tests/amount-cases.json, which test/amounts.test.mjs holds
// this to). No field of the page has a type, a pattern or a step by which
// the browser would judge a figure first, and nothing here formats a figure:
// every amount and price shown is the plugin's text.
export const typed = value => String(value ?? '').trim();
// A plugin's 64-bit integer for a call's arguments: a number where it is
// one exactly, else its digits.
export function u64(value) {
  const n = BigInt(value ?? 0);
  return n <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(n) : String(n);
}
export function safeText(value) {
  return String(value ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}
const esc = safeText;

/** The label of what a ticket would spend from (the terminal's words too). */
export const AVAILABLE = 'Available in your trading balance';
export const empty = (heading, message, icon = '≋') => `<div class="empty-state"><span class="empty-icon">${icon}</span><strong>${esc(heading)}</strong><span>${esc(message)}</span></div>`;

/** An estimate: the plugin's lines, or its words for why not (`quiet`: nothing while nothing is typed). */
export function estimateHtml(got, quiet = false) {
  const problem = got.ok ? got.value.problem : got.error.message;
  if (problem) return quiet ? '' : `<span class="subtext">${esc(problem)}</span>`;
  return got.value.lines.map(l => `<div class="estimate-line"><span>${esc(l.label)}</span><strong>${esc(l.text)}</strong></div>`).join('');
}

/** What a ticket shows of its estimate: the box, what is available, what its button says, and whether it can be sent. */
export function estimateParts(got, quiet = false) {
  const problem = got.ok ? got.value.problem : got.error.message;
  return { html: estimateHtml(got, quiet), available: got.ok && got.value.available ? got.value.available : '—', action: got.ok ? got.value.action : '', problem };
}

/** A market in the list of markets (`coin`: its mark, the page's own drawing). */
export const marketRowHtml = (m, coin = '') => `<tr><td><div class="asset-name">${coin}<div><strong>${esc(m.base.symbol)} / ${esc(m.quote.symbol)} · #${esc(m.id)} <span class="market-mode ${m.no_credit ? 'spot-only' : 'enabled'}">${esc(m.mode)}</span>${m.mark ? ` <span class="market-mark ${m.yours ? 'yours' : 'rejected'}">${esc(m.mark)}</span>` : ''}</strong><small>${esc(m.rules_text)}</small>${issuersHtml(m)}</div></div></td><td>${esc(m.price)}</td><td>${esc(m.base_reserve_text)}</td><td>${esc(m.quote_reserve_text)}</td><td>${esc(m.spread_text)}</td><td><button class="button small subtle" data-select-market="${esc(m.id)}">Trade →</button></td></tr>`;

/** A link the plugin answered: an address of a site is a link that says where it leads; anything else is said as it is. */
export const linkHtml = (text, address) => !address ? '' : /^https?:\/\//.test(address)
  ? `<a class="terms-link" href="${esc(address)}" target="_blank" rel="noopener">${esc(text)} ↗</a> <small class="link-address">${esc(address)}</small>`
  : `<span class="terms-link">${esc(text)}: ${esc(address)}</span>`;
/** What each of a market's tokens' issuers has a say over, and where its terms are: the plugin's words. */
export const issuersHtml = m => [m.base, m.quote].filter(t => t.say).map(t => `<small class="issuer-say">${esc(t.say)}. ${linkHtml('Terms', t.terms_url)}</small>`).join('');
/** The one line that asks to read the user's balances, where the plugin says it is to be asked; nothing otherwise. */
export const accessHtml = a => a?.text ? `<span>${esc(a.text)}</span> <button type="button" class="button small subtle" data-grant>${esc(a.button)}</button>` : '';

/**
 * A ticket as the plugin lays it out. `ids`: the element ids the page gives
 * its estimate box and its "available" figure; `kept`: what the user typed
 * so far, by field name (a field not in it opens with the plugin's default);
 * `tokens`: the known tokens, where the token is chosen from a list;
 * `known`: tokens suggested where a token's number is typed;
 * `submit`: an element in place of the submit button (the wallet's link);
 * `more`: markup after the note.
 */
export function formHtml(id, form, { ids = {}, kept = {}, tokens = null, known = [], submit = null, more = '', css = 'ticket-body' } = {}) {
  const head = `<form id="${esc(id)}" class="${css}" data-kind="${esc(form.kind)}">`;
  // Why this ticket cannot be filled in at all, in the plugin's words.
  // (Where it is ended somewhere else, the link there is its only action.)
  if (form.problem) return `${head}<div class="credit-unavailable"><span>◇</span><h3>${esc(form.title)}</h3><p class="form-problem">${esc(form.problem)}</p>${form.link ? `<p class="form-link">${linkHtml(form.link_text, form.link)}</p>` : ''}</div>${more}</form>`;
  // Something to know that holds nothing back, above the fields.
  const notice = form.notice ? `<p class="form-notice">${esc(form.notice)} ${linkHtml(form.link_text, form.link)}${form.ask ? ` <button type="button" class="button small subtle" data-grant>${esc(form.ask)}</button>` : ''}</p>` : '';
  const side = form.draft.side;
  const sides = form.sides.length === 2 ? `<div class="buy-sell-toggle">${form.sides.map((label, i) => `<button type="button" class="${(i === 0) === side ? 'active' : ''}" data-side="${i === 0 ? 'buy' : 'sell'}">${esc(label)}</button>`).join('')}</div>` : '';
  const kinds = form.kinds.length ? `<div class="order-type">${form.kinds.map(c => `<button type="button" data-type="${esc(c.kind)}" class="${c.kind === form.kind ? 'active' : ''}">${esc(c.label)}</button>`).join('')}</div>` : '';
  const fields = form.fields.map(f => {
    const value = f.name in kept ? kept[f.name] : f.value;
    if (f.name === 'token' && tokens) {
      // (Chosen from a list, a token is not a number to type: the label says "Token".)
      return `<label>Token<select name="token" id="${esc(id)}-token" data-default="${esc(f.value)}">${tokens.map(t => `<option value="${esc(t.id)}" ${String(t.id) === String(value) ? 'selected' : ''}>${esc(t.symbol)}</option>`).join('')}</select></label>`;
    }
    return `<label>${esc(f.label)}<div class="input-wrap"><input name="${esc(f.name)}" inputmode="${f.name === 'token' || f.name === 'other' ? `numeric" list="${esc(id)}-known` : 'decimal'}" value="${esc(value)}" data-default="${esc(f.value)}" placeholder="${esc(f.placeholder)}"><span>${esc(f.unit)}</span></div></label>`;
  }).join('');
  const parts = form.parts.length ? `<div class="percentage-row">${form.parts.map(n => `<button type="button" data-percent="${esc(n)}">${esc(n)}%</button>`).join('')}</div>` : '';
  const button = submit ?? `<button type="submit" class="button ${form.sides.length === 2 && form.kinds.length ? (side ? 'buy' : 'sell') : 'primary'}">${esc(form.title)}</button>`;
  return `${head}${notice}${sides}${kinds}<div class="available-row"><span>${AVAILABLE}</span><strong ${ids.available ? `id="${esc(ids.available)}"` : ''} data-available>—</strong></div>${fields}${parts}<div ${ids.estimate ? `id="${esc(ids.estimate)}"` : ''} class="estimate-box" data-estimate></div>${button}<p class="help-inline">${esc(form.note)}</p>${known.length ? `<datalist id="${esc(id)}-known">${known.map(t => `<option value="${esc(t.id)}">${esc(t.symbol)} · token #${esc(t.id)}</option>`).join('')}</datalist>` : ''}${more}</form>`;
}

/** What is in a ticket's fields, by field name, as typed (less the spaces around it). */
export function fieldValues(elements) {
  const values = {};
  for (const el of elements) if (el.name) values[el.name] = typed(el.value);
  return values;
}
/** Of `values`, what the user changed from the default the field opened with. */
export function typedValues(elements) {
  const values = {};
  for (const el of elements) if (el.name && String(el.value ?? '') !== (el.dataset?.default ?? '')) values[el.name] = el.value;
  return values;
}
/** The ticket the plugin is asked about or sent: the form's draft with what is in the fields. */
export function formDraft(form, values, typed = values) {
  const d = { ...form.draft };
  // A price that was typed is read as typed; one a row or a level gave stays in ticks.
  if ('price' in typed) d.ticks = 0;
  for (const name of ['price', 'amount', 'second', 'lot']) if (name in values) d[name] = values[name];
  // A token is named as typed: the plugin reads the number.
  if ('token' in values) { d.token = 0; d.token_text = values.token; }
  if ('other' in values) { d.other = 0; d.other_text = values.other; }
  return d;
}

/** The buttons of a row's actions: the plugin's labels; `list` and `at` say which row. */
export const actionsHtml = (shown, list, at) => shown.actions.map((a, i) => `<button class="button small ${a.primary ? 'primary' : 'subtle'}" data-row-action="${esc(a.draft.kind)}" data-list="${esc(list)}" data-at="${at}" data-action-at="${i}">${esc(a.label)}</button>`).join('');
const sideClass = row => (row.bid ?? row.long ?? !row.sell) ? 'side-buy' : 'side-sell';

/** The open market's orders and stops (one table), or its loans. */
export function ordersHtml(orders, stops) {
  if (!orders.length && !stops.length) return empty('Your orders will appear here', 'Place a limit or stop order at your chosen price.', '≋');
  const row = (list, price) => (p, at) => `<tr><td><span class="${sideClass(p)}">${esc(p.shown.what)}</span><small class="order-kind">${esc(p.shown.detail)}</small></td><td>${esc(p[price])}</td><td>${esc(p.shown.amount)}</td><td><span class="order-status">${esc(p.shown.status)}</span></td><td>${actionsHtml(p.shown, list, at)}</td></tr>`;
  return `<table class="data-table"><thead><tr><th>Order</th><th>Price / trigger</th><th>Remaining</th><th>Status</th><th></th></tr></thead><tbody>${orders.map(row('orders', 'price')).join('')}${stops.map(row('stops', 'trigger')).join('')}</tbody></table>`;
}
export function loansHtml(loans) {
  if (!loans.length) return empty('No margin positions', 'Open a position from the Margin tab.', '◇');
  return `<table class="data-table"><thead><tr><th>Position</th><th>Liquidation price</th><th>Amount</th><th>Status</th><th></th></tr></thead><tbody>${loans.map((p, at) => `<tr><td><span class="${sideClass(p)}">${esc(p.shown.what)}</span><small class="order-kind">${esc(p.shown.detail)}</small></td><td>${esc(p.price)}</td><td>${esc(p.shown.amount)}</td><td><span class="order-status">${esc(p.shown.status)}</span></td><td>${actionsHtml(p.shown, 'loans', at)}</td></tr>`).join('')}</tbody></table>`;
}
/** A lending balance or the liquidity supplied, with what can be done to it. */
export const shareHtml = (p, list, at) => `<div class="position-item"><div>${esc(p.shown.amount)}<small>${esc(p.shown.what)}</small></div>${actionsHtml(p.shown, list, at)}</div>`;
/** A row of any of the user's lists, in every market (the account dialog). */
export const positionHtml = (row, at) => `<tr><td>${esc(row.pair)}<small class="order-kind">#${esc(row.market)}</small></td><td>${esc([row.shown.what, row.shown.detail, row.price ?? row.trigger].filter(Boolean).join(' · '))}</td><td>${esc([row.shown.amount, row.shown.status].filter(Boolean).filter((text, i, all) => all.indexOf(text) === i).join(' · '))}</td><td>${actionsHtml(row.shown, 'positions', at)}<button class="button small ghost" data-select-market="${esc(row.market)}">Open market</button></td></tr>`;

/** The user's history: one row for each thing they did. */
export const historyHtml = rows => rows.map(r => `<tr${r.fresh ? ' class="fresh-row"' : ''} data-kind="${esc(r.kind)}"><td>${esc(r.when)}</td><td>${esc(r.pair)}</td><td><strong>${esc(r.title)}</strong>${r.role ? `<span class="role">${esc(r.role)}</span>` : ''}${r.note ? `<small>${esc(r.note)}</small>` : ''}</td><td>${esc(r.price) || '—'}</td><td>${esc(r.paid) || '—'}</td><td>${esc(r.received) || '—'}</td><td>${r.block ? esc(r.block) : '—'}</td></tr>`).join('');

/** What the account sent from this device (the plugin's record: `recent`). */
export const sentHtml = rows => rows.map(a => `<div class="activity-item"><span>✓</span><div>${esc(a.text)}<small>${esc(a.id)}</small></div><time>${esc(a.when)} UTC</time></div>`).join('') || empty('Nothing sent from this device yet', 'Transactions you send from this device appear here once applied.');

// ---- is news of the chain arriving
// The line is the plugin's (`liveness().text`: it says WHEN the node was last
// heard from). This page has a clock, so it adds how long ago that is: the
// one thing it counts. The state is the plugin's too (its own watch tells of
// a silence by `head_changed`): nothing is judged here.
const age = ms => { const s = Math.max(0, Math.floor(ms / 1000)); return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`; };
/** `l`: the plugin's answer (null: none yet); `quietMs`: how long ago the node was last heard from. */
export function livenessLine(l, quietMs) {
  if (!l) return { state: 'off', text: 'Not following the chain' };
  return { state: l.state, text: l.state === 'off' || !l.head ? l.text : `${l.text} · ${age(quietMs)} ago` };
}
