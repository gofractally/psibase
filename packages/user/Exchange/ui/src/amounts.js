// What only DRAWS. Every amount and price the page shows is the client
// plugin's text, and every figure of a transaction is the plugin's
// (`estimate` / `place`): nothing here parses what a person typed.
// These helpers write integers the plugin gave as decimals, for the chart's
// axes and tooltips and for the defaults a ticket is opened with (which the
// plugin reads again as text, like anything typed).
//
// What a person typed in a field goes to the plugin AS TYPED, less the
// spaces around it: ".1", "1." and "1,000" are the plugin's to read or to
// refuse in its words (client-plugin/src/ticket.rs `atoms`; the cases are
// client-plugin/tests/amount-cases.json, which test/amounts.test.mjs holds
// this to). No field of the page has a type, a pattern or a step by which
// the browser would judge a figure first.
export const typed = value => String(value ?? '').trim();
export function decimal(value, precision, maxFraction = precision, group = true) {
  let n;
  try { n = BigInt(value ?? 0); } catch { return '—'; }
  const negative = n < 0n;
  if (negative) n = -n;
  const scale = 10n ** BigInt(precision);
  let whole = String(n / scale);
  if (group) whole = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  const fraction = String(n % scale).padStart(precision, '0').slice(0, maxFraction).replace(/0+$/, '');
  return `${negative ? '−' : ''}${whole}${fraction ? `.${fraction}` : ''}`;
}
// `ticks` price steps as a price, from the plugin's text of ONE step
// (`Market.price_step`, e.g. "0.01"): an exact product, written without
// grouping so that it can stand in a field.
export function timesStep(ticks, stepText) {
  const text = String(stepText).replace(/,/g, '');
  if (!/^\d+(\.\d+)?$/.test(text)) return '';
  const [whole, fraction = ''] = text.split('.');
  return decimal(BigInt(ticks) * BigInt(whole + fraction), fraction.length, fraction.length, false);
}
// A plugin's 64-bit integer for a call's arguments: a number where it is
// one exactly, else its digits.
export function u64(value) {
  const n = BigInt(value ?? 0);
  return n <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(n) : String(n);
}
export function safeText(value) {
  return String(value ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}
