// The figures of a drawn tie: where the parts of the bar sit in its lane, how far round the ring a side goes,
// and what a pulled knob stands at. Nothing here touches the page, the plugin or the chain, so that it is
// tested alone (draw.test.ts).
//
// A tie is you and one other person in one unit. Zero is where the two are even. What they have shown you is
// drawn on their side of zero (left on the bar, anticlockwise on the ring), what you have shown them on yours
// (right, clockwise). The good will each extends is how far that side's track goes; what is filled of it is
// what stands; what is blank is the room left.
//
// Amounts are whole numbers of the unit's smallest step, as the plugin gives them (UInt64): bigint here. Only
// a share of a lane or a turn of a ring is a floating-point number, and only to place something on a screen.

/** A tie's four figures. Of `shownToYou` and `shownByYou` at most one is not zero. */
export type Drawn = { shownToYou: bigint; shownByYou: bigint; youExtend: bigint; theyExtend: bigint };

/** Whose favors stand: theirs to you, yours to them, or neither. */
export type Side = "them" | "you" | "even";

/** How far a tie goes each way from zero. */
export type Reach = { theirs: bigint; yours: bigint };

const most = (a: bigint, b: bigint) => (a > b ? a : b);
const past = (a: bigint, b: bigint) => (a > b ? a - b : 0n);
/** One whole number as a share of another: for a screen only. */
const share = (a: bigint, of: bigint) => (of === 0n ? 0 : Number(a) / Number(of));

export const sideOf = (t: Drawn): Side => (t.shownToYou > 0n ? "them" : t.shownByYou > 0n ? "you" : "even");

/**
 * How far the tie reaches each way from zero. Lowering good will never changes what stands, so what stands can
 * reach past the good will on its side. `yours`: the good will you extend AS IT IS DRAWN (while the knob is
 * pulled, and while a change waits to be set, that is not what is recorded).
 */
export const reach = (t: Drawn, yours: bigint = t.youExtend): Reach => ({ theirs: most(t.theyExtend, t.shownToYou), yours: most(yours, t.shownByYou) });

/** What stands beyond the good will now extended, on each side: no room for more there until it comes back. */
export const beyond = (t: Drawn, yours: bigint = t.youExtend): Reach => ({ theirs: past(t.shownToYou, t.theyExtend), yours: past(t.shownByYou, yours) });

/** The room left on each side: how much more they can show you, and you them. */
export const room = (t: Drawn, yours: bigint = t.youExtend): Reach => ({ theirs: past(t.theyExtend, t.shownToYou), yours: past(yours, t.shownByYou) });

// ---- the bar ------------------------------------------------------------------------------------------------

/** Of the lane, what is left free past your end: the room the knob is pulled out into. */
export const HEAD = 0.16;

/**
 * A lane's scale. `left`: how many smallest steps lie left of zero. `span`: how many the lane holds from its
 * left end to the end of the longest side on the right (never 0). The lane's last `HEAD` is past that.
 */
export type Frame = { left: bigint; span: bigint };

/**
 * The frame of what is drawn to one scale: one tie alone, or every tie of one unit ("same scale"). A tie fills
 * its lane however small it is. `empty`: what the lane holds where nothing reaches either way (no good will,
 * nothing standing), so that there is a lane to pull the knob into; it is used for nothing else.
 */
export function frameOf(reaches: Reach[], empty: bigint = 1n): Frame {
    let left = 0n;
    let right = 0n;
    for (const r of reaches) {
        left = most(left, r.theirs);
        right = most(right, r.yours);
    }
    return { left, span: left + right > 0n ? left + right : most(empty, 1n) };
}

/** Where an amount from zero sits in the lane, as a share of it (0 its left end, 1 its right end). Below zero: their side. */
export const along = (f: Frame, x: bigint): number => share(f.left + x, f.span) * (1 - HEAD);

/** A stretch of something, as shares of it. */
export type Stretch = { left: number; width: number };

export type Bar = {
    side: Side;
    /** The whole tie, in the lane: from the end of their side to the end of yours. */
    track: Stretch;
    /** What stands within the good will on its side: IN THE TRACK (shares of the track, not of the lane). */
    fill: Stretch;
    /** What stands beyond the good will on its side, in the track; width 0: nothing does. */
    over: Stretch;
    /** In the lane: where the two are even, where the good will they extend ends, and the knob (your end). */
    zero: number;
    theirEnd: number;
    knob: number;
};

/** The bar of one tie in a frame. `yours`: the good will you extend as it is drawn. */
export function bar(t: Drawn, f: Frame, yours: bigint = t.youExtend): Bar {
    const r = reach(t, yours);
    const whole = r.theirs + r.yours;
    const side = sideOf(t);
    const b = beyond(t, yours);
    // In the track: 0 is the end of their side. What stands starts at zero and goes toward its side.
    const within = side === "them" ? t.shownToYou - b.theirs : side === "you" ? t.shownByYou - b.yours : 0n;
    const fill = side === "them" ? { left: share(r.theirs - within, whole), width: share(within, whole) } : { left: share(r.theirs, whole), width: share(within, whole) };
    const over = side === "them" ? { left: 0, width: share(b.theirs, whole) } : { left: share(r.theirs + yours, whole), width: share(b.yours, whole) };
    return {
        side,
        track: { left: along(f, -r.theirs), width: share(whole, f.span) * (1 - HEAD) },
        fill,
        over,
        zero: along(f, 0n),
        theirEnd: along(f, -t.theyExtend),
        knob: along(f, yours),
    };
}

/**
 * What a knob pulled along the lane stands at. `at`: where the pointer is, as a share of the lane. A whole
 * number of `step`s, never below zero, never past the lane's right end.
 */
export function pulledAlong(at: number, f: Frame, step: bigint): bigint {
    const s = Number(step);
    const per = Number(f.span) / (1 - HEAD); // what the whole lane holds
    const steps = Math.round((at * per - Number(f.left)) / s);
    const last = Math.floor((per - Number(f.left)) / s + 1e-9);
    return BigInt(Math.max(0, Math.min(last, steps))) * step;
}

// ---- the ring: the same bar wrapped round ---------------------------------------------------------------------

/** The ring is drawn in a square of `BOX`, with this radius. */
export const BOX = 120;
export const RADIUS = 46;
/** The least gap, in degrees, a pulled side keeps from the end of the other side. */
export const GAP = 12;

/**
 * What half the ring stands for among the ties of ONE unit: the largest side of any of them, so that two
 * largest sides would close the ring exactly and every smaller side is a shorter arc. (Units are never drawn
 * to one scale: the app knows no prices.) `empty`: what it is where no tie of the unit reaches either way,
 * and used for nothing else. Never 0.
 */
export function halfOf(reaches: Reach[], empty: bigint = 1n): bigint {
    let half = 0n;
    for (const r of reaches) half = most(half, most(r.theirs, r.yours));
    return half > 0n ? half : most(empty, 1n);
}

/** An amount as a turn: degrees from the zero mark at the top. */
export const turn = (x: bigint, half: bigint): number => 180 * share(x, half);

/** The point of the ring at a turn: clockwise from the top; a turn below zero is on their side. */
export function point(deg: number, r: number = RADIUS): [number, number] {
    const a = (deg * Math.PI) / 180;
    return [Number((BOX / 2 + r * Math.sin(a)).toFixed(2)), Number((BOX / 2 - r * Math.cos(a)).toFixed(2))];
}

/** The path of the arc from one turn to another. */
export function arc(from: number, to: number, r: number = RADIUS): string {
    const [x0, y0] = point(from, r);
    if (Math.abs(to - from) < 0.01) return `M${x0} ${y0}`;
    const [x1, y1] = point(to, r);
    return `M${x0} ${y0} A${r} ${r} 0 ${Math.abs(to - from) > 180 ? 1 : 0} ${to > from ? 1 : 0} ${x1} ${y1}`;
}

export type Ring = {
    side: Side;
    /** The turns: their side's end (below zero), your side's end, and how far what stands goes (signed). */
    theirs: number;
    yours: number;
    stands: number;
    /** Where what stands beyond the good will on its side ends; equal to that side's end where nothing does. */
    over: number;
    /** The furthest your side can be pulled before it would meet the end of theirs. */
    farthest: number;
};

/** The ring of one tie, `half` being what half the ring stands for. `yours`: the good will you extend as it is drawn. */
export function ring(t: Drawn, half: bigint, yours: bigint = t.youExtend): Ring {
    const side = sideOf(t);
    const b = beyond(t, yours);
    const theirs = -turn(t.theyExtend, half);
    const mine = turn(yours, half);
    return {
        side,
        theirs,
        yours: mine,
        stands: side === "them" ? -turn(t.shownToYou - b.theirs, half) : side === "you" ? turn(t.shownByYou - b.yours, half) : 0,
        over: side === "them" && b.theirs > 0n ? -turn(t.shownToYou, half) : side === "you" && b.yours > 0n ? turn(t.shownByYou, half) : side === "them" ? theirs : mine,
        farthest: 360 - turn(reach(t, yours).theirs, half) - GAP,
    };
}

/** The turn of a pointer about the ring's middle: `dx` to the right of it, `dy` below it. 0 to 360, clockwise from the top. */
export function turnOf(dx: number, dy: number): number {
    const deg = (Math.atan2(dx, -dy) * 180) / Math.PI;
    return deg < 0 ? deg + 360 : deg;
}

/**
 * What a knob pulled round the ring stands at. `deg`: the pointer's turn. `last`: the turn the knob stood at
 * before this move. Over their side it stays at the end it came from (a pull does not jump across). A whole
 * number of `step`s, never below zero, never past `farthest`.
 */
export function pulledRound(deg: number, last: number, farthest: number, half: bigint, step: bigint): { value: bigint; turn: number } {
    const at = deg > farthest ? (last < farthest / 2 ? 0 : farthest) : deg;
    const per = Number(half) / 180 / Number(step); // steps a degree
    const steps = Math.round(at * per);
    const top = Math.floor(farthest * per + 1e-9);
    return { value: BigInt(Math.max(0, Math.min(top, steps))) * step, turn: at };
}

// ---- a favor moves what stands --------------------------------------------------------------------------------
//
// Every favor recorded, and every favor returned, moves what stands along the same lane: toward their side when
// a favor they showed you is recorded or when you record that they returned one, toward yours when they record
// one you showed them. The good will does not move.

/** Where a tie stands, as one place on the lane: above zero what you have shown them, below zero what they have shown you. */
export const standsAt = (t: Drawn): bigint => t.shownByYou - t.shownToYou;

/** The tie after what stands moves by `by` steps (below zero: toward their side). The good will each extends stays. */
export function moved(t: Drawn, by: bigint): Drawn {
    const at = standsAt(t) + by;
    return { ...t, shownByYou: at > 0n ? at : 0n, shownToYou: at < 0n ? -at : 0n };
}

/** A stretch of the lane between two places (below zero: their side); `from` is left of `to`. */
export type Span = { from: bigint; to: bigint };

/** What a move of what stands leaves filled, takes away and adds; `null`: nothing. */
export type Move = { stays: Span | null; goes: Span | null; comes: Span | null };

/**
 * A move of what stands from `now` to `then`, as the stretches of the lane it is drawn with. On one side of zero,
 * the part nearer zero stays and the rest is added or taken away. Across zero, all that stood goes and what stands
 * after comes on the other side.
 */
export function moveOf(now: bigint, then: bigint): Move {
    const span = (a: bigint, b: bigint): Span | null => (a === b ? null : a < b ? { from: a, to: b } : { from: b, to: a });
    const size = (x: bigint) => (x < 0n ? -x : x);
    if ((now >= 0n && then >= 0n) || (now <= 0n && then <= 0n))
        return { stays: span(0n, size(now) < size(then) ? now : then), goes: size(now) > size(then) ? span(then, now) : null, comes: size(then) > size(now) ? span(now, then) : null };
    return { stays: null, goes: span(0n, now), comes: span(0n, then) };
}

// ---- the knob's step ------------------------------------------------------------------------------------------

/**
 * What one move of the knob changes the good will by: 1, 2 or 5 times a power of ten of the smallest step, the
 * largest that still gives a side of `span` at least 20 stops. (The exact amount is behind a press of the knob.)
 */
export function stepOf(span: bigint): bigint {
    const goal = span / 20n;
    let step = 1n;
    for (let ten = 1n; ten <= goal; ten *= 10n) for (const m of [1n, 2n, 5n]) if (m * ten <= goal) step = m * ten;
    return step;
}

/** What a key moves the knob by, in steps; `null`: not one of the knob's keys. `Home` takes it to zero. */
export function keyed(key: string, now: bigint, step: bigint): bigint | null {
    const by: Record<string, bigint> = { ArrowRight: step, ArrowUp: step, ArrowLeft: -step, ArrowDown: -step, PageUp: 5n * step, PageDown: -5n * step, Home: -now };
    if (!(key in by)) return null;
    const to = now + by[key];
    return to < 0n ? 0n : to;
}

// ---- amounts as they are written ------------------------------------------------------------------------------
//
// THE SAME TWO RULES AS favor-core's `written` and `typed` (packages/user/Favor/core/src/lib.rs), which the plugin's
// sentences and the terminal view follow: an amount reads the same wherever it is read. draw.test.ts holds the
// vectors favor-core's own tests hold.

/**
 * An amount (never below zero) as it is written. Exact: no floating point, never rounded. At least two decimal
 * places where the unit has two or more (all of the unit's where it has fewer), and beyond those no trailing zeros.
 * No thousands separator: a comma or a point between thousands reads as the other thing to half the world.
 * 30.00 and 19.50 USD, 200.00 and 1.2345 PSI, 0.001 BTC, 7 JPY.
 */
export function written(amount: bigint, places: number): string {
    if (places === 0) return amount.toString();
    const digits = amount.toString().padStart(places + 1, "0");
    const fraction = digits
        .slice(digits.length - places)
        .replace(/0+$/, "")
        .padEnd(Math.min(places, 2), "0");
    return `${digits.slice(0, digits.length - places)}.${fraction}`;
}

/**
 * What a person typed as an amount, in the unit's smallest steps; `null`: not an amount of this unit. Digits, and
 * after a point at least one and at most the unit's places more (a unit of no places takes no point); nothing
 * else, so no comma and no space inside: "1,5" is refused, never taken for 15. More than a UInt64 holds is refused.
 * THIS IS THE ONE PLACE TEXT BECOMES AN AMOUNT: what the plugin is given is the number.
 */
export function typed(text: string, places: number): bigint | null {
    const m = /^(\d{1,40})(?:\.(\d+))?$/.exec(text.trim());
    if (!m || (m[2] ?? "").length > places) return null;
    const amount = BigInt(m[1]) * 10n ** BigInt(places) + BigInt((m[2] ?? "").padEnd(places, "0") || "0");
    return amount > 0xffff_ffff_ffff_ffffn ? null : amount;
}
