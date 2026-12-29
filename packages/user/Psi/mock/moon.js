// The auction calendar: one closing every full moon.
//
// The rule the mock assumes (to be decided, see README): closings are a fixed
// PERIOD apart, counted from one real full moon (ANCHOR). The period is the
// mean length of a month of the moon, so the closings stay on the full moon
// on average; any one real full moon is up to about 14 hours either side.

/** Seconds between two closings: 29.53059 days, the mean synodic month. */
export const PERIOD = 2551443;
/** A real full moon, in seconds of Unix time: 24 December 2026, 01:28 UTC. */
export const ANCHOR = Date.UTC(2026, 11, 24, 1, 28, 0) / 1000;
/** The seven markets, by how many moons after its closing a bond matures. */
export const TERMS = [1, 3, 6, 12, 24, 60, 120];

/** When closing number `index` happens (index 0 is ANCHOR), in seconds. */
export const closingAt = (index) => ANCHOR + index * PERIOD;
/** The number of the first closing at or after `now` (seconds). */
export const nextClosing = (now) => Math.ceil((now - ANCHOR) / PERIOD);
/** How far through the month `now` is: 0 just after a full moon, 1 at the next. */
export const monthFraction = (now) => {
    const f = ((now - ANCHOR) / PERIOD) % 1;
    return f < 0 ? f + 1 : f;
};
/** Days from a closing to the maturity of a bond of `term` moons. */
export const termDays = (term) => (term * PERIOD) / 86400;

/** The name of the bond token that matures at `seconds`: bYYMMDD (UTC): "b", then the day.
 *  Seven characters, a small letter and six digits: a name the token service
 *  takes. Its issuer is `psi`, so it is written psi.bYYMMDD. */
export const bondName = (seconds) => {
    const d = new Date(seconds * 1000);
    const two = (n) => String(n).padStart(2, "0");
    return `b${two(d.getUTCFullYear() % 100)}${two(d.getUTCMonth() + 1)}${two(d.getUTCDate())}`;
};

/** What a term is called. */
export const termLabel = (term) => (term === 1 ? "1 moon" : `${term} moons`);
/** The same, as people say it: the years where it is whole years. */
export const termNote = (term) =>
    ({ 1: "about 30 days", 3: "about 89 days", 6: "about 177 days", 12: "about 354 days", 24: "about 2 years", 60: "about 5 years", 120: "about 10 years" })[term];
