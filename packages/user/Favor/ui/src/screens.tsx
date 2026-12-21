// The drawn screens: the people you have a tie with as rings, one person's ties as bars, what was recorded as a
// list, and the sheet a press of the knob asks for. Each is handed the picture (picture.ts) and says what a
// person asked for through its callbacks. Nothing here asks anything of the plugin, so all of it is drawn and
// tested without one; the page's part is to hand them the plugin's live answers and its commands.
//
// SHORT ON PURPOSE. A square says the amount that stands and no more; the person's own screen says the sentence;
// what the drawing means is behind an "i".
import { type FormEvent, type ReactNode, useId, useState } from "react";

import { typed, written } from "./draw";
import { type Entry, type Mark, type Tie, type Unit, MARK_WORDS, amountOf, groupsOf, noTie, passingOf, percentOf, ppmTyped, tiesWith, told, unitOf } from "./picture";
import { TieBar, TieRing } from "./tie-drawn";
import { Field, Sheet, Switch } from "./ui";
import { whenOf, why } from "./words";

/** The most an amount may be, in a unit's smallest steps: the plugin's `MAX_AMOUNT`, the same for every unit. */
export const MAX_AMOUNT = 9_000_000_000_000_000n;

/** What a person asks of a tie: the plugin's `extend`. The good will is SET to the amount; 0 ends it. */
export type Extend = {
    peer: string;
    unit: number;
    amount: bigint;
    feePpm: number;
    forwarding: boolean;
};
/** Hands it to the plugin. It settles when the plugin has answered, and fails with the plugin's own sentence. */
export type OnExtend = (asked: Extend) => Promise<unknown>;

/** The names Profiles gave, by account; an account without one is `@account`. */
export type Names = ReadonlyMap<string, string>;
export const nameOf = (names: Names | undefined, account: string) => names?.get(account) || `@${account}`;

/**
 * An "i": what a drawing means, for whoever asks. Pressed, the words stand under it; pressed again, they go.
 * (A press, not a hover: there is no hover under a finger.)
 */
export function Info({ label, children }: { label: string; children: ReactNode }) {
    const [open, setOpen] = useState(false);
    const id = useId();
    return (
        <>
            <button type="button" className="fs-i" aria-label={label} aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)} data-testid="info">
                i
            </button>
            <span className="fs-i-text" id={id} hidden={!open} data-testid="info-text">
                {children}
            </span>
        </>
    );
}

/**
 * What both screens do with a knob: Set hands the amount over with what the tie already says of passing favors
 * on; a press opens the sheet for the exact amount; a refusal is said in the plugin's words, above the drawings.
 */
function useAsking(ties: Tie[], onExtend: OnExtend) {
    const [failure, setFailure] = useState("");
    const [exact, setExact] = useState<{ peer: string; unit: number } | null>(null);
    return {
        failure,
        set: (tie: Tie) => (amount: bigint) => {
            setFailure("");
            onExtend({
                peer: tie.peer,
                unit: tie.unit,
                amount,
                feePpm: tie.yourFeePpm,
                forwarding: tie.yourForwarding,
            }).catch((error) => setFailure(why(error)));
        },
        ask: (tie: Tie) => () => {
            setFailure("");
            setExact({ peer: tie.peer, unit: tie.unit });
        },
        /** The tie the sheet is about AS IT IS NOW: it may have changed under the open sheet. */
        sheetOf: exact ? (ties.find((tie) => tie.peer === exact.peer && tie.unit === exact.unit) ?? noTie(exact.peer, exact.unit)) : null,
        close: () => setExact(null),
    };
}

/** What the plugin refused, in its words, above what is drawn. */
export const Refused = ({ text }: { text: string }) =>
    text ? (
        <p className="problem" role="alert" data-testid="drawn-problem">
            {text}
        </p>
    ) : null;

/** A unit's letters and name over what is drawn in it, and what stands beside them (the scale; an "i", whose words stand under the line). */
const UnitHead = ({ unit, children }: { unit: Unit; children: ReactNode }) => (
    <div className="fs-head">
        <h2 className="fs-unit">
            <b>{unit.letters}</b>
            <span className="dim">{unit.name}</span>
        </h2>
        {children}
    </div>
);

// ---- the people: a square a person, a ring in each ---------------------------------------------------------------------

export type PeopleProps = {
    units: ReadonlyMap<number, Unit>;
    /** Your ties, as the plugin's `ties` gives them. */
    ties: Tie[];
    names?: Names;
    /** A person's name was pressed: their own screen. */
    onOpen: (peer: string) => void;
    onExtend: OnExtend;
};

/**
 * Everybody you have a tie with. A group for each unit (units are never drawn to one scale: the app knows no
 * prices), and in it a ring for each person: half a ring is the longest side among the group's, so that how far
 * round a side goes says how much good will it is beside the others, and how much of it is filled how much is used.
 */
export function PeopleDrawn({ units, ties, names, onOpen, onExtend }: PeopleProps) {
    const asking = useAsking(ties, onExtend);
    const sheet = asking.sheetOf;
    const groups = groupsOf(ties, units);
    return (
        <div className="fs-people" data-testid="people-drawn">
            {groups.length > 0 && (
                <div className="fs-head fs-how">
                    <span className="dim">How to read the rings</span>
                    <Info label="How to read the rings">
                        A ring is a bar wrapped round. Even is the mark at the top: what a person has shown you is filled to its left, what you have shown them to its right. A side is as long as the
                        good will extended on it. The half ring beside a unit's name says how much half a ring is there: the longest side among its people. Pull the dot to change the good will you
                        extend, or press it for the exact amount.
                    </Info>
                </div>
            )}
            <Refused text={asking.failure} />
            <div className="fs-groups">
                {groups.map(({ unit, half, ties: of }) => (
                    <section className="fs-group" key={unit.code} data-testid={`group-${unit.code}`}>
                        <UnitHead unit={unit}>
                            <HalfRing half={half} unit={unit} />
                        </UnitHead>
                        <div className="fd-rings">
                            {of.map((tie) => (
                                <div key={tie.peer} data-testid={`square-${tie.peer}-${unit.code}`}>
                                    <TieRing
                                        brief
                                        who={nameOf(names, tie.peer)}
                                        letter={tie.peer.slice(0, 1).toUpperCase()}
                                        unit={unit}
                                        tie={tie}
                                        pending={tie.pending}
                                        half={half}
                                        onOpen={() => onOpen(tie.peer)}
                                        onSet={asking.set(tie)}
                                        onExact={asking.ask(tie)}
                                    />
                                </div>
                            ))}
                        </div>
                    </section>
                ))}
            </div>
            {sheet && <GoodWillSheet who={nameOf(names, sheet.peer)} unit={unitOf(units, sheet.unit)} tie={sheet} onClose={asking.close} onExtend={onExtend} />}
        </div>
    );
}

/** A group's scale, as a figure: a half ring and what it stands for there. (The unit is named beside it.) */
const HalfRing = ({ half, unit }: { half: bigint; unit: Unit }) => (
    <span className="fs-scale" data-testid="scale" title={`Half a ring is ${amountOf(half, unit)}`}>
        <svg viewBox="0 0 14 14" width="14" height="14" aria-hidden>
            <circle cx="7" cy="7" r="5" />
            <path d="M7 2A5 5 0 0 1 7 12" />
        </svg>
        <span className="fs-sr">half a ring is </span>
        {written(half, unit.places)}
    </span>
);

// ---- one person: a bar for each unit -----------------------------------------------------------------------------------

export type PersonProps = {
    account: string;
    units: ReadonlyMap<number, Unit>;
    /** ALL your ties: the others of a unit say how long an empty lane is. */
    ties: Tie[];
    names?: Names;
    /** The two faces at a lane's ends: theirs, and yours. */
    face?: ReactNode;
    me?: ReactNode;
    /** The network can record favors (the plugin's `settings.routingReady`). */
    ready?: boolean;
    onExtend: OnExtend;
    /** "Record a favor they showed you" and "Record a favor they returned" were pressed: the page's two forms. */
    onRecord: (tie: Tie) => void;
    onReturn: (tie: Tie) => void;
};

/** Your ties with one person: a card for each unit, the bar in it, how favors between others pass, and what can be recorded. */
export function PersonDrawn({ account, units, ties, names, face, me, ready = true, onExtend, onRecord, onReturn }: PersonProps) {
    const asking = useAsking(ties, onExtend);
    const who = nameOf(names, account);
    const sheet = asking.sheetOf;
    return (
        <div className="fs-person" data-testid="person-drawn">
            <Refused text={asking.failure} />
            {tiesWith(ties, account, units).map(({ unit, tie, empty }) => (
                <div className="card fs-tie" key={unit.code} data-testid={`tie-card-${unit.code}`}>
                    <UnitHead unit={unit}>
                        <Info label={`How to read the bar in ${unit.letters}`}>
                            Even is the upright mark. What {who} has shown you is filled to its left, what you have shown {who} to its right. Each side is as long as the good will extended on it, and
                            what is blank is the room left. Pull the dot at your end to change the good will you extend, or press it for the exact amount. Only {who} sets the other end.
                        </Info>
                    </UnitHead>
                    <TieBar who={who} unit={unit} tie={tie} pending={tie.pending} empty={empty} face={face} me={me} onSet={asking.set(tie)} onExact={asking.ask(tie)} />
                    {passingOf(tie).map((line) => (
                        <p className="dim small" key={line} data-testid="passing">
                            {line}
                        </p>
                    ))}
                    <div className="actions">
                        <button type="button" className="btn" disabled={!ready} onClick={() => onRecord(tie)} data-testid="tie-record">
                            Record a favor {who} showed you
                        </button>
                        {tie.shownByYou > 0n && (
                            <button type="button" className="btn" onClick={() => onReturn(tie)} data-testid="tie-return">
                                Record a favor {who} returned
                            </button>
                        )}
                        <button type="button" className="btn plain" disabled={tie.pending} onClick={asking.ask(tie)} data-testid="tie-exact">
                            {tie.youExtend > 0n ? "Change good will" : "Extend good will"}
                        </button>
                    </div>
                </div>
            ))}
            {sheet && <GoodWillSheet who={who} unit={unitOf(units, sheet.unit)} tie={sheet} onClose={asking.close} onExtend={onExtend} />}
        </div>
    );
}

// ---- what was recorded -------------------------------------------------------------------------------------------------

/** What was recorded for you, as it is given (the newest first). An entry the chain has not yet said waits, and says so. */
export function HistoryDrawn({ entries, units }: { entries: Entry[]; units: ReadonlyMap<number, Unit> }) {
    return (
        <ul className="card entries" data-testid="history-drawn">
            {entries.map((entry, at) => {
                const said = told(entry, unitOf(units, entry.unit));
                return (
                    // (An entry the chain has not said has no number yet: its place is its key until it has.)
                    <li
                        className="entry"
                        key={entry.pending ? `waiting-${at}` : entry.id.toString()}
                        data-testid="history-entry"
                        data-kind={entry.kind}
                        data-id={entry.id.toString()}
                        data-wait={entry.pending ? "1" : "0"}
                    >
                        <div>
                            <span className="entry-title">
                                {said.title}
                                {said.mark && (
                                    <span className="chip" data-testid="entry-mark">
                                        {said.mark}
                                    </span>
                                )}
                            </span>
                            {said.detail && <small>{said.detail}</small>}
                            {entry.memo && said.mark === "" && <small className="memo">“{entry.memo}”</small>}
                            <small>{entry.pending ? "Waiting for the chain" : whenOf(entry.time)}</small>
                        </div>
                        <span className="amount">{said.amount}</span>
                    </li>
                );
            })}
        </ul>
    );
}

/** The mark beside a person's name: who invited you, whom you invited. */
export const MarkChip = ({ mark }: { mark: Mark }) =>
    mark ? (
        <span className="chip" data-testid="mark">
            {MARK_WORDS[mark]}
        </span>
    ) : null;

// ---- the exact amount --------------------------------------------------------------------------------------------------

/** What was typed, as the plugin's `extend` takes it; or what is wrong with it, in words. */
export function goodWillTyped(amount: string, kept: string, passing: boolean, unit: Pick<Unit, "letters" | "places">): { amount: bigint; feePpm: number } | { wrong: string } {
    const steps = typed(amount, unit.places);
    if (steps === null)
        return {
            wrong:
                unit.places === 0
                    ? `Enter a whole amount in ${unit.letters}, such as 150. Use no commas.`
                    : `Enter an amount in ${unit.letters} with at most ${unit.places} decimal ${unit.places === 1 ? "place" : "places"}, such as ${written(150n * 10n ** BigInt(unit.places), unit.places)}. Use no commas.`,
        };
    if (steps > MAX_AMOUNT) return { wrong: `The most that can be extended is ${amountOf(MAX_AMOUNT, unit)}.` };
    // (Where favors do not pass through, what would be kept of one is not asked and is left as it was typed last.)
    const feePpm = ppmTyped(kept);
    if (passing && feePpm === null)
        return {
            wrong: "Enter the part you keep as a percentage from 0 to 100 with at most 4 decimal places, such as 1 or 0.25.",
        };
    return { amount: steps, feePpm: feePpm ?? 0 };
}

/**
 * THE EXACT AMOUNT, and the two other things a tie says of your side: whether favors between others may pass
 * through you toward this person, and what you keep of one that does. The good will is SET to the amount: 0 ends
 * it, and what is on record between the two stays.
 */
export function GoodWillSheet({ who, unit, tie, onClose, onExtend }: { who: string; unit: Unit; tie: Tie; onClose: () => void; onExtend: OnExtend }) {
    // What was not touched follows the tie; a new tie passes favors on and keeps nothing.
    const [amount, setAmount] = useState<string | null>(null);
    const [kept, setKept] = useState<string | null>(null);
    const [passing, setPassing] = useState<boolean | null>(null);
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState("");
    const amountNow = amount ?? (tie.youExtend > 0n ? written(tie.youExtend, unit.places) : "");
    const keptNow = kept ?? percentOf(tie.yourFeePpm);
    const passingNow = passing ?? tie.yourForwarding;
    const ends = typed(amountNow, unit.places) === 0n;
    const verb = ends ? "End good will" : tie.youExtend > 0n ? "Change good will" : "Extend good will";
    /** What was said of what was typed before is over once something else is typed. */
    const typedIn =
        <T,>(set: (value: T) => void) =>
        (value: T) => {
            setFailure("");
            set(value);
        };
    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const read = goodWillTyped(amountNow, keptNow, passingNow, unit);
        if ("wrong" in read) return setFailure(read.wrong);
        setBusy(true);
        setFailure("");
        try {
            await onExtend({
                peer: tie.peer,
                unit: tie.unit,
                amount: read.amount,
                feePpm: passingNow ? read.feePpm : tie.yourFeePpm,
                forwarding: passingNow,
            });
            onClose();
        } catch (error) {
            setFailure(why(error));
            setBusy(false);
        }
    };
    return (
        <Sheet title={`Good will to ${who}`} onClose={onClose} busy={busy} testid="sheet-goodwill">
            <form onSubmit={submit}>
                <Field
                    label={`Good will you extend, in ${unit.letters}`}
                    hint={tie.youExtend > 0n ? `Now ${amountOf(tie.youExtend, unit)}. Enter 0 to end it; what is on record between you stays.` : undefined}
                >
                    <input
                        value={amountNow}
                        onChange={(event) => typedIn(setAmount)(event.target.value.trim())}
                        inputMode={unit.places ? "decimal" : "numeric"}
                        autoComplete="off"
                        placeholder={written(200n * 10n ** BigInt(unit.places), unit.places)}
                        data-testid="field-amount"
                    />
                </Field>
                <div className="fs-head fs-lead">
                    <span className="dim">What good will is</span>
                    <Info label="What good will is">
                        Good will is how much favor you are willing to show {who} before any comes back. Nothing leaves your account, and you can change or end it at any time.
                    </Info>
                </div>
                <Switch
                    on={passingNow}
                    onChange={typedIn(setPassing)}
                    label="Let favors pass through"
                    hint={`Favors between other people may go by way of you toward ${who}, within this good will.`}
                    testid="field-passing"
                />
                {passingNow && (
                    <Field label="What you keep of a favor you pass on (%)" hint="0 keeps nothing. Up to 4 decimal places, such as 1 or 0.25.">
                        <input value={keptNow} onChange={(event) => typedIn(setKept)(event.target.value.trim())} inputMode="decimal" autoComplete="off" data-testid="field-kept" />
                    </Field>
                )}
                {failure && (
                    <p className="problem" role="alert" data-testid="problem">
                        {failure}
                    </p>
                )}
                <button type="submit" className="btn primary wide" disabled={busy} data-testid="goodwill-submit">
                    {busy ? "Sending…" : verb}
                </button>
            </form>
        </Sheet>
    );
}
