// A tie, drawn: as a bar (a lane between the two faces) and as a ring (the same bar wrapped round, a square a
// person). Both draw the same four figures the same way (draw.ts):
//
//     their side          zero          your side
//     [ room |== what stands ==|            room    ]o      o: the knob, the good will YOU extend
//
// Zero is where the two are even. What stands is filled from zero toward the side of whoever was shown more;
// what is blank is the room left on each side. Their end is theirs alone to set and has no knob. Yours has one:
// pulled, it shows what you would extend; NOTHING IS SET BY LETTING GO. Set and Cancel come after, since a
// change is a transaction. Pressed without being pulled, it asks for the exact amount (`onExact`).
//
// Nothing here asks anything of the plugin: what is drawn is what it is handed, and what a person asks for
// leaves through `onSet` and `onExact`. The sheet (the exact amount, forwarding, what you keep) is the page's.
import { type KeyboardEvent, type PointerEvent, type ReactNode, useEffect, useRef, useState } from "react";

import { type Did, type Knob, atRest, did, drawnAt, wanted } from "./knob";
import {
    type Drawn,
    type Frame,
    type Reach,
    type Span,
    HEAD,
    RADIUS,
    arc,
    bar,
    beyond,
    frameOf,
    halfOf,
    keyed,
    moveOf,
    moved,
    point,
    pulledAlong,
    pulledRound,
    reach,
    ring,
    room,
    sideOf,
    standsAt,
    stepOf,
    turn,
    turnOf,
    written,
} from "./draw";

/** A unit as it is written after an amount (`USD`, `XAU`, `HOUR`), and how many decimal places its smallest step is. */
export type UnitShown = { letters: string; places: number };

export type TieProps = {
    /** The other person, as they are named on the screen. */
    who: string;
    unit: UnitShown;
    tie: Drawn;
    /** A change of yours to this tie has not been said by the chain yet: the knob rests until it has. */
    pending?: boolean;
    /** Set was pressed: extend them this much good will. */
    onSet: (amount: bigint) => void;
    /** The knob was pressed, not pulled: ask for the exact amount. */
    onExact: () => void;
    /**
     * Say it in a few words (a square among many, under a heading that names the unit): what stands, and no more.
     * The person's own screen says the rest.
     */
    brief?: boolean;
};

const pct = (share: number) => `${(share * 100).toFixed(3)}%`;
const amount = (n: bigint, unit: UnitShown) => `${written(n, unit.places)} ${unit.letters}`;
/** For a screen reader's slider: a number near the amount. What is read out is `aria-valuetext`, which is exact. */
const roughly = (n: bigint, unit: UnitShown) => Number(n) / 10 ** unit.places;

/** How things stand, in words: the line under a bar and under a ring. */
export function Stands({ who, unit, tie }: { who: string; unit: UnitShown; tie: Drawn }) {
    const left = room(tie);
    const out = beyond(tie);
    const n = (x: bigint) => written(x, unit.places);
    if (tie.shownToYou > 0n)
        return (
            <>
                <b>{who}</b> has shown you <b>{amount(tie.shownToYou, unit)}</b> ·{" "}
                {out.theirs > 0n ? (
                    <>
                        <b>{n(out.theirs)}</b> stands beyond what {who} now extends; no room for more until some goes back
                    </>
                ) : (
                    <>room for {n(left.theirs)} more</>
                )}
            </>
        );
    if (tie.shownByYou > 0n)
        return (
            <>
                you have shown <b>{who}</b> <b>{amount(tie.shownByYou, unit)}</b> ·{" "}
                {out.yours > 0n ? (
                    <>
                        <b>{n(out.yours)}</b> stands beyond what you now extend; no room for more until it comes back
                    </>
                ) : (
                    <>room for {n(left.yours)} more</>
                )}
            </>
        );
    return (
        <>
            evened out · room for {amount(tie.theyExtend, unit)} from {who} and {n(tie.youExtend)} from you
        </>
    );
}

/** The same line while a change waits for Set: what you would extend, and what would stand beyond it. */
export function Asked({ who, unit, tie, want }: { who: string; unit: UnitShown; tie: Drawn; want: bigint }) {
    const out = beyond(tie, want).yours;
    return (
        <>
            {want === 0n ? (
                <>
                    you would end the good will you extend <b>{who}</b>
                </>
            ) : (
                <>
                    you would extend <b>{who}</b> <b>{amount(want, unit)}</b> of good will
                </>
            )}{" "}
            (now {written(tie.youExtend, unit.places)})
            {out > 0n && (
                <>
                    {" "}
                    · <b>{written(out, unit.places)}</b> would stand beyond it; no room for more until it comes back
                </>
            )}
        </>
    );
}

/** How things stand, in a few words: the amount alone, under a heading that names its unit. */
export function StandsBrief({ unit, tie }: { unit: UnitShown; tie: Drawn }) {
    const out = beyond(tie);
    if (tie.shownToYou > 0n)
        return (
            <>
                shown you <b>{written(tie.shownToYou, unit.places)}</b>
                {out.theirs > 0n && <> · no room for more</>}
            </>
        );
    if (tie.shownByYou > 0n)
        return (
            <>
                you showed <b>{written(tie.shownByYou, unit.places)}</b>
                {out.yours > 0n && <> · no room for more</>}
            </>
        );
    return <>even</>;
}

/** The same while a change waits for Set. */
export function AskedBrief({ unit, want }: { unit: UnitShown; want: bigint }) {
    return want === 0n ? (
        <>end your good will?</>
    ) : (
        <>
            extend <b>{written(want, unit.places)}</b>?
        </>
    );
}

/**
 * The knob, the same for the bar and the ring: its state is knob.ts's, fed from here. `S` is the scale a pull is
 * measured in (the bar's frame, what half the ring stands for); `fit` gives the scale that fits the tie with the
 * good will drawn at `yours`.
 */
function useKnob<S>(props: TieProps, fit: (yours: bigint) => S) {
    const { tie, pending, onSet, onExact } = props;
    const [state, setState] = useState<Knob<S>>(atRest);
    // WHAT THE LAST EVENT LEFT, drawn yet or not. Two events can reach the page with nothing drawn between them (a
    // move and the letting go after it, two steps of a held key, on a busy device): each acts on what the one
    // before left, never on what was last drawn. Otherwise letting go takes the amount of an earlier move, and
    // what is asked for is not where the knob was let go.
    const latest = useRef(state);
    const [note, setNote] = useState("");
    const from = useRef<{ x: number; y: number; dx: number; last: number } | null>(null);
    const recorded = tie.youExtend;
    const want = wanted(state, recorded);
    const yours = drawnAt(state, recorded);
    const scale = state.held ?? fit(yours);
    const pulled = !!state.pull?.moved;
    /** The knob, its amount and its scale as the last event left them. */
    const now = () => {
        const knob = latest.current;
        const yours = drawnAt(knob, recorded);
        return { knob, yours, scale: knob.held ?? fit(yours) };
    };
    const tell = (e: Did<S>) => {
        const { knob, then } = did(latest.current, e);
        latest.current = knob;
        setState(knob);
        if (then && "exact" in then) onExact();
        else if (then) onSet(then.set);
    };
    return {
        want,
        yours,
        scale,
        note,
        /** The amount rides on the knob: it is being pulled, or stepped with the keys. */
        live: pulled || state.stepping,
        /** The words say what you would extend. */
        waits: pulled || want !== null,
        /** Set and Cancel are offered. */
        asking: want !== null && !state.pull,
        /** `last`: where the knob stands at that amount, for the ring (a turn). */
        down(e: PointerEvent<Element>, last: (yours: bigint) => number) {
            const { knob, yours, scale } = now();
            if (pending || e.button > 0 || knob.pull) return;
            e.preventDefault();
            (e.currentTarget as HTMLElement | SVGElement).focus({ preventScroll: true });
            const box = e.currentTarget.getBoundingClientRect();
            // `dx`: how far from the knob's middle it was taken hold of.
            from.current = { x: e.clientX, y: e.clientY, dx: e.clientX - (box.left + box.width / 2), last: last(yours) };
            e.currentTarget.setPointerCapture?.(e.pointerId);
            tell({ on: "down", yours, scale });
        },
        /** `at`: what the pointer's place means, given where the pull began, the held scale and the amount the knob is at. */
        move(e: PointerEvent<Element>, at: (start: { dx: number; last: number }, scale: S, yours: bigint) => { value: bigint; last?: number }) {
            const start = from.current;
            const { knob, yours, scale } = now();
            if (!knob.pull || !start) return;
            if (!knob.pull.moved && Math.hypot(e.clientX - start.x, e.clientY - start.y) < 4) return; // a press, so far
            const to = at(start, scale, yours);
            if (to.last !== undefined) start.last = to.last;
            setNote("");
            tell({ on: "moved", value: to.value });
        },
        up(e: PointerEvent<Element>) {
            from.current = null;
            tell(e.type === "pointercancel" ? { on: "lost" } : { on: "up", recorded });
        },
        /** `fits`: whether the knob at that amount is still inside what the scale draws. */
        key(e: KeyboardEvent<Element>, step: bigint, fits: (to: bigint, scale: S) => boolean) {
            if (pending) return;
            if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                return onExact();
            }
            const { yours, scale } = now();
            const to = keyed(e.key, yours, step);
            if (to === null) return;
            e.preventDefault();
            setNote("");
            tell({ on: "key", to, recorded, scale, fits: fits(to, scale) });
        },
        blur: () => tell({ on: "blur" }),
        set: () => tell({ on: "set" }),
        cancel: () => tell({ on: "cancel" }),
        theirEnd() {
            setNote(`Only ${props.who} sets the good will ${props.who} extends you: ${amount(tie.theyExtend, props.unit)}.`);
        },
    };
}

type KnobOf = ReturnType<typeof useKnob>;

/** Under the drawing: the words, Set and Cancel while a change waits, and what a press of their end said. */
function Under({ props, knob }: { props: TieProps; knob: KnobOf }) {
    return (
        <>
            <div className="fd-words" data-testid="tie-words">
                {props.brief ? (
                    knob.waits ? (
                        <AskedBrief unit={props.unit} want={knob.yours} />
                    ) : (
                        <StandsBrief unit={props.unit} tie={props.tie} />
                    )
                ) : knob.waits ? (
                    <Asked who={props.who} unit={props.unit} tie={props.tie} want={knob.yours} />
                ) : (
                    <Stands who={props.who} unit={props.unit} tie={props.tie} />
                )}
                {props.pending && <span className="fd-pending"> · waiting for the chain</span>}
            </div>
            {knob.asking && (
                <div className="fd-ask">
                    <button type="button" className="btn primary" data-testid="tie-set" onClick={knob.set}>
                        Set
                    </button>
                    <button type="button" className="btn" data-testid="tie-cancel" onClick={knob.cancel}>
                        Cancel
                    </button>
                </div>
            )}
            {knob.note && (
                <div className="fd-note" data-testid="tie-note" role="status">
                    {knob.note}
                </div>
            )}
        </>
    );
}

/** What an empty lane or ring holds where the screen does not say: a hundred of the unit. */
const hundred = (unit: UnitShown) => 100n * 10n ** BigInt(unit.places);

/**
 * The bar. `face` and `me`: the two faces at the lane's ends (theirs at the left). `others`: the ties drawn to
 * the same scale as this one, where the screen draws a unit's ties to one scale; without it the bar fills its
 * own lane, however small the tie. `empty`: what the lane holds where the tie reaches neither way (no good will
 * yet, nothing standing): the screen gives what its other ties of the unit suggest; a hundred of the unit if not.
 */
export function TieBar(props: TieProps & { face?: ReactNode; me?: ReactNode; others?: Reach[]; empty?: bigint }) {
    const { who, unit, tie, pending } = props;
    const lane = useRef<HTMLDivElement>(null);
    const empty = props.empty ?? hundred(unit);
    const knob = useKnob<Frame>(props, (yours) => frameOf([reach(tie, yours), ...(props.others ?? [])], empty));
    const f = knob.scale;
    const b = bar(tie, f, knob.yours);
    const step = stepOf(f.span);
    const out = beyond(tie, knob.yours);
    return (
        <div
            className={`fd-tie${knob.live ? " fd-live" : ""}${out.yours > 0n ? " fd-past" : ""}`}
            data-testid="tie-bar"
            data-side={b.side}
            data-yours={knob.yours.toString()}
            data-span={f.span.toString()}
            data-wait={knob.want === null ? "0" : "1"}
        >
            <div className="fd-barline">
                {props.face}
                <div className="fd-lane" ref={lane}>
                    <div className="fd-track" style={{ left: pct(b.track.left), width: pct(b.track.width) }}>
                        <div className={`fd-fill fd-${b.side === "you" ? "you" : "them"}`} style={{ left: pct(b.fill.left), width: pct(b.fill.width) }} />
                        <div className={`fd-over fd-${b.side === "you" ? "you" : "them"}`} style={{ left: pct(b.over.left), width: pct(b.over.width) }} />
                    </div>
                    <div className="fd-zero" style={{ left: pct(b.zero) }} />
                    <button type="button" className="fd-end" data-testid="their-end" style={{ left: pct(b.theirEnd) }} aria-label={`the good will ${who} extends you`} onClick={knob.theirEnd} />
                    <div
                        className="fd-grab"
                        data-testid="knob"
                        tabIndex={0}
                        role="slider"
                        aria-label={`the good will you extend ${who}`}
                        aria-valuemin={0}
                        aria-valuenow={roughly(knob.yours, unit)}
                        aria-valuetext={amount(knob.yours, unit)}
                        aria-disabled={pending || undefined}
                        style={{ left: pct(b.knob) }}
                        onPointerDown={(e) => knob.down(e, () => 0)}
                        onPointerMove={(e) =>
                            knob.move(e, (start, held) => {
                                const box = lane.current!.getBoundingClientRect();
                                return { value: pulledAlong((e.clientX - start.dx - box.left) / box.width, held, stepOf(held.span)) };
                            })
                        }
                        onPointerUp={knob.up}
                        onPointerCancel={knob.up}
                        onKeyDown={(e) => knob.key(e, step, (to, held) => bar(tie, held, to).knob <= 1)}
                        onBlur={knob.blur}
                    >
                        <i />
                    </div>
                    <output className="fd-tip" style={{ left: pct(b.knob) }}>
                        {amount(knob.yours, unit)}
                    </output>
                </div>
                {props.me}
            </div>
            <Under props={props} knob={knob} />
        </div>
    );
}

/**
 * The ring: a square a person. `half`: what half the ring stands for, the largest side among your ties of this
 * unit (draw.ts `halfOf`), so that how far round a side goes says how much good will it is beside the others,
 * and how much of it is filled says how much is used. `letter`: what stands in the middle (their face's letter).
 * `onOpen`: the name under the ring is then the way to the person's own screen.
 */
export function TieRing(props: TieProps & { half: bigint; letter?: string; onOpen?: () => void }) {
    const { who, unit, tie, pending } = props;
    const svg = useRef<SVGSVGElement>(null);
    const grab = useRef<SVGGElement>(null);
    // A FINGER ON THE RING'S KNOB IS A PULL, NOT A SCROLL. `touch-action: none` says so for the bar's knob (an HTML
    // element), but browsers do not take it from a part of an SVG: without this the browser pans the page after
    // the first few pixels and takes the pointer away (`pointercancel`). So the touch's default is refused, on the
    // knob alone (the rest of the ring scrolls the page as anything does). React's own touch handlers are
    // passive and cannot refuse it: hence a listener of the element's own.
    useEffect(() => {
        const knobOf = grab.current;
        if (!knobOf) return;
        const mine = (event: TouchEvent) => event.preventDefault();
        knobOf.addEventListener("touchstart", mine, { passive: false });
        return () => knobOf.removeEventListener("touchstart", mine);
    }, []);
    // A side pulled past what was the largest makes the ring's scale its own.
    const knob = useKnob<bigint>(props, (yours) => {
        const own = halfOf([reach(tie, yours)], props.half);
        return own > props.half ? own : props.half;
    });
    const half = knob.scale;
    const r = ring(tie, half, knob.yours);
    const step = stepOf(half);
    const out = beyond(tie, knob.yours);
    const side = sideOf(tie);
    const [kx, ky] = point(r.yours);
    const [ex, ey] = point(r.theirs);
    const top = BOX_TOP;
    // What stands beyond a lowered end: dashed, between two thin lines, from that end on.
    const overFrom = side === "them" ? r.theirs : r.yours;
    const isOver = (side === "you" && out.yours > 0n) || (side === "them" && out.theirs > 0n);
    return (
        <div
            className={`fd-ring${knob.live ? " fd-live" : ""}${out.yours > 0n ? " fd-past" : ""}`}
            data-testid="tie-ring"
            data-side={side}
            data-yours={knob.yours.toString()}
            data-half={half.toString()}
            data-wait={knob.want === null ? "0" : "1"}
        >
            <svg ref={svg} viewBox="0 0 120 120" role="group" aria-label={`you and ${who}, in ${unit.letters}`}>
                <circle className="fd-rim" cx="60" cy="60" r={RADIUS} />
                <path className="fd-rt" d={arc(0, r.theirs)} />
                <path className="fd-rt" d={arc(0, r.yours)} />
                <path className={`fd-rf fd-${side === "you" ? "you" : "them"}`} d={arc(0, r.stands)} data-testid="ring-fill" />
                {isOver && (
                    <g className={`fd-${side === "you" ? "you" : "them"}`}>
                        <path className="fd-ro" d={arc(overFrom, r.over)} data-testid="ring-over" />
                        <path className="fd-roe" d={arc(overFrom, r.over, RADIUS - 4.5)} />
                        <path className="fd-roe" d={arc(overFrom, r.over, RADIUS + 4.5)} />
                    </g>
                )}
                <line className="fd-zero-gap" x1="60" y1={top - 8} x2="60" y2={top + 8} />
                <line className="fd-zero-mark" x1="60" y1={top - 8} x2="60" y2={top + 8} />
                <circle className="fd-middle" cx="60" cy="60" r="25" />
                <text className="fd-rl" x="60" y="67" textAnchor="middle">
                    {props.letter ?? who.slice(0, 1).toUpperCase()}
                </text>
                <text className="fd-rv" textAnchor="middle">
                    <tspan className="fd-rv1" x="60" y="60" style={{ fontSize: `${middleSize(written(knob.yours, unit.places))}px` }}>
                        {written(knob.yours, unit.places)}
                    </tspan>
                    <tspan className="fd-rv2" x="60" y="72">
                        {unit.letters}
                    </tspan>
                </text>
                <circle
                    className="fd-rend"
                    data-testid="their-end"
                    cx={ex}
                    cy={ey}
                    r="12"
                    tabIndex={0}
                    role="button"
                    aria-label={`the good will ${who} extends you`}
                    onClick={knob.theirEnd}
                    onKeyDown={(e) => {
                        if (e.key !== "Enter" && e.key !== " ") return;
                        e.preventDefault();
                        knob.theirEnd();
                    }}
                />
                <g
                    ref={grab}
                    className="fd-rgrab"
                    data-testid="knob"
                    transform={`translate(${kx} ${ky})`}
                    tabIndex={0}
                    role="slider"
                    aria-label={`the good will you extend ${who}`}
                    aria-valuemin={0}
                    aria-valuenow={roughly(knob.yours, unit)}
                    aria-valuetext={amount(knob.yours, unit)}
                    aria-disabled={pending || undefined}
                    onPointerDown={(e) => knob.down(e, (yours) => turn(yours, half))}
                    onPointerMove={(e) =>
                        knob.move(e, (start, held, yours) => {
                            const box = svg.current!.getBoundingClientRect();
                            const deg = turnOf(e.clientX - (box.left + box.width / 2), e.clientY - (box.top + box.height / 2));
                            const to = pulledRound(deg, start.last, ring(tie, held, yours).farthest, held, stepOf(held));
                            return { value: to.value, last: to.turn };
                        })
                    }
                    onPointerUp={knob.up}
                    onPointerCancel={knob.up}
                    onKeyDown={(e) => knob.key(e, step, (to, held) => turn(to, held) <= ring(tie, held, to).farthest)}
                    onBlur={knob.blur}
                >
                    <circle r="15" fill="transparent" />
                    <circle className="fd-halo" r="10.6" />
                    <circle className="fd-knob" r="7.5" />
                </g>
            </svg>
            <div className="fd-name">
                {props.onOpen ? (
                    <button type="button" className="fd-open" data-testid="tie-open" onClick={props.onOpen}>
                        <b>{who}</b>
                        <span aria-hidden> ›</span>
                    </button>
                ) : (
                    <b>{who}</b>
                )}
                {!props.brief && <span className="fd-unit">{unit.letters}</span>}
            </div>
            <Under props={props} knob={knob} />
        </div>
    );
}

/**
 * WHAT A FAVOR WOULD DO TO A TIE, drawn before it is recorded: the same lane, with what stands as it would be.
 * `by`: how far what stands would move (below zero: toward their side). What stays is filled; what would be added
 * is filled and set apart by a gap; what would be taken away is left hollow. The amount rides over the part that
 * moves, and the words under it say how things would stand. No knob: nothing is set or recorded from here.
 */
export function TieMove({ who, unit, tie, by, face, me }: { who: string; unit: UnitShown; tie: Drawn; by: bigint; face?: ReactNode; me?: ReactNode }) {
    const then = moved(tie, by);
    // One lane for before and after: it reaches as far as either does.
    const before = reach(tie);
    const after = reach(then);
    const left = before.theirs > after.theirs ? before.theirs : after.theirs;
    const right = before.yours > after.yours ? before.yours : after.yours;
    const f = frameOf([{ theirs: left, yours: right }], hundred(unit));
    const whole = Number(left + right);
    /** A place on the lane as a share of the track (0: the end of their side). */
    const at = (x: bigint) => (whole === 0 ? 0 : Number(x + left) / whole);
    const m = moveOf(standsAt(tie), standsAt(then));
    // A part is held at its end nearer even: one too thin to see is drawn at a least width (tie-drawn.css), and grows away from even.
    const part = (s: Span | null, kind: "stays" | "goes" | "comes") =>
        s && (
            <div
                className={`fd-seg fd-${kind} fd-${s.to > 0n ? "you" : "them"}`}
                data-testid={`move-${kind}`}
                style={s.to > 0n ? { left: pct(at(s.from)), width: pct(at(s.to) - at(s.from)) } : { right: pct(1 - at(s.to)), width: pct(at(s.to) - at(s.from)) }}
            />
        );
    const from = standsAt(tie) < standsAt(then) ? standsAt(tie) : standsAt(then);
    const to = standsAt(tie) < standsAt(then) ? standsAt(then) : standsAt(tie);
    const track = { left: 0, width: (whole === 0 ? 0 : whole / Number(f.span)) * (1 - HEAD) };
    return (
        <div className="fd-tie fd-move" data-testid="tie-move" data-now={standsAt(tie).toString()} data-then={standsAt(then).toString()}>
            <div className="fd-barline">
                {face}
                <div className="fd-lane">
                    <div className="fd-track" style={{ left: pct(track.left), width: pct(track.width) }}>
                        {part(m.stays, "stays")}
                        {part(m.goes, "goes")}
                        {part(m.comes, "comes")}
                    </div>
                    <div className="fd-zero" style={{ left: pct(at(0n) * track.width) }} />
                    {by !== 0n && (
                        <output className="fd-tip fd-moves" style={{ left: pct(((at(from) + at(to)) / 2) * track.width) }}>
                            {amount(by < 0n ? -by : by, unit)}
                        </output>
                    )}
                </div>
                {me}
            </div>
            <div className="fd-words" data-testid="tie-words">
                {by === 0n ? "as it stands: " : "after it: "}
                <Stands who={who} unit={unit} tie={then} />
            </div>
        </div>
    );
}

/** The size an amount is written at in the middle of the ring, so that a long one still fits inside the ring. */
export const middleSize = (text: string) => Number(Math.max(5.5, Math.min(10.5, 78 / (text.length * 0.6))).toFixed(1));

/** The top of the ring in its square: where the zero mark is. */
const BOX_TOP = 60 - RADIUS;
