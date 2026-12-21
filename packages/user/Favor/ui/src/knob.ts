// The knob at your end of a drawn tie: what a pull, a press, a key and the two buttons after make of it.
// Nothing here touches the page: it is the knob's state and what follows from each thing done to it, so that
// it is tested alone (knob.test.ts). The bar and the ring (tie-drawn.tsx) feed it and draw it.
//
// THE RULE: nothing is set by letting go. A pull (or a key) leaves an amount ASKED FOR; Set hands it over,
// Cancel forgets it. A press without a pull asks for the exact amount instead.

/**
 * `S` is the scale a pull is measured in (the bar's frame; what half the ring stands for). It is HELD as it was
 * when a pull, or a run of keys, began, so that nothing jumps under the finger; it fits again when that ends.
 */
export type Knob<S> = {
    /** What a pull or a key left asked for and not yet set; null: nothing. */
    asked: bigint | null;
    /** The knob is held down. `moved`: it has been pulled (until then it is a press, so far). */
    pull: { value: bigint; moved: boolean } | null;
    held: S | null;
    /** A run of keys is going on: the amount is shown on the knob as during a pull. */
    stepping: boolean;
};

export const atRest = <S>(): Knob<S> => ({ asked: null, pull: null, held: null, stepping: false });

export type Did<S> =
    /** Taken hold of: `yours` is the good will as it is drawn now, `scale` the scale it is drawn in. */
    | { on: "down"; yours: bigint; scale: S }
    /** Pulled to `value`. */
    | { on: "moved"; value: bigint }
    /** Let go. `recorded`: the good will as it is recorded. */
    | { on: "up"; recorded: bigint }
    /** The pointer was taken away (the system's doing): as if never taken hold of. */
    | { on: "lost" }
    /** A key moved it to `to`. `fits`: the knob there is still inside what the held scale draws. */
    | { on: "key"; to: bigint; recorded: bigint; scale: S; fits: boolean }
    | { on: "blur" }
    | { on: "set" }
    | { on: "cancel" };

/** What the page is to do about it: ask for the exact amount, or hand over what was asked for. */
export type Then = { exact: true } | { set: bigint } | null;

/** What is asked for, given what is recorded: asking for what is already so is asking for nothing. */
export const wanted = <S>(k: Knob<S>, recorded: bigint): bigint | null => (k.asked !== null && k.asked !== recorded ? k.asked : null);

/** The good will you extend AS IT IS DRAWN: being pulled, waiting for Set, or as it is recorded. */
export const drawnAt = <S>(k: Knob<S>, recorded: bigint): bigint => (k.pull ? k.pull.value : (wanted(k, recorded) ?? recorded));

export function did<S>(k: Knob<S>, e: Did<S>): { knob: Knob<S>; then: Then } {
    const calm = { held: null, stepping: false };
    switch (e.on) {
        case "down":
            if (k.pull) return { knob: k, then: null };
            return { knob: { ...k, pull: { value: e.yours, moved: false }, held: k.held ?? e.scale }, then: null };
        case "moved":
            if (!k.pull) return { knob: k, then: null };
            return { knob: { ...k, pull: { value: e.value, moved: true } }, then: null };
        case "up": {
            if (!k.pull) return { knob: k, then: null };
            // Pressed, not pulled: the exact amount. What was asked for before stays asked for.
            if (!k.pull.moved) return { knob: { ...k, ...calm, pull: null }, then: { exact: true } };
            return { knob: { ...calm, pull: null, asked: k.pull.value === e.recorded ? null : k.pull.value }, then: null };
        }
        case "lost":
            return { knob: { ...k, ...calm, pull: null }, then: null };
        case "key":
            if (k.pull) return { knob: k, then: null };
            // Past the end of the lane or the ring: the scale fits again, at once.
            return { knob: { pull: null, stepping: true, held: e.fits ? (k.held ?? e.scale) : null, asked: e.to === e.recorded ? null : e.to }, then: null };
        case "blur":
            return k.pull ? { knob: k, then: null } : { knob: { ...k, ...calm }, then: null };
        case "set":
            if (k.asked === null || k.pull) return { knob: k, then: null };
            return { knob: atRest(), then: { set: k.asked } };
        case "cancel":
            return { knob: atRest(), then: null };
    }
}
