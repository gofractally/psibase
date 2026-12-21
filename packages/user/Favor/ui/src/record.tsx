// Recording a favor, and a favor returned, with one person in one unit: two sheets that DRAW what the record would
// do. Every favor moves what stands along the tie's lane, one way or the other; the sheet shows the lane as it
// would be while the amount is typed, before anything is asked of the chain.
//
// Like the drawn screens (screens.tsx), nothing here asks anything of the plugin: what a person asked for leaves
// through the callbacks, and the page's part hands those to the plugin's `quote`, `record_favor` and
// `record_return`. A request's secret and the reference a record is made under are the page's part too: the sheet
// never holds either.
import { type FormEvent, type ReactNode, useState } from "react";

import { typed, written } from "./draw";
import { type Tie, type Unit, amountOf } from "./picture";
import { MAX_AMOUNT } from "./screens";
import { TieMove } from "./tie-drawn";
import { Field, Sheet } from "./ui";
import { NOT_READY, why } from "./words";

/** The most a note may be: the plugin's limit, in bytes. */
export const MAX_MEMO = 256;

const Problem = ({ text }: { text: string }) =>
    text ? (
        <p className="problem" role="alert" data-testid="problem">
            {text}
        </p>
    ) : null;

const Rows = ({ rows }: { rows: [string, ReactNode, string][] }) => (
    <dl className="rows">
        {rows.map(([label, value, key]) => (
            <div key={key}>
                <dt>{label}</dt>
                <dd data-row={key}>{value}</dd>
            </div>
        ))}
    </dl>
);

/** What was typed as an amount to record: more than nothing, of this unit, within what can be recorded; or what is wrong, in words. */
export function amountTyped(text: string, unit: Pick<Unit, "letters" | "places">): { amount: bigint } | { wrong: string } {
    const steps = typed(text, unit.places);
    if (steps === null)
        return {
            wrong:
                unit.places === 0
                    ? `Enter a whole amount in ${unit.letters}, such as 150. Use no commas.`
                    : `Enter an amount in ${unit.letters} with at most ${unit.places} decimal ${unit.places === 1 ? "place" : "places"}, such as ${written(150n * 10n ** BigInt(unit.places), unit.places)}. Use no commas.`,
        };
    if (steps === 0n) return { wrong: "Enter an amount greater than zero." };
    if (steps > MAX_AMOUNT) return { wrong: `The most that can be recorded at once is ${amountOf(MAX_AMOUNT, unit)}.` };
    return { amount: steps };
}

// ---- a favor somebody showed you -------------------------------------------------------------------------------------

/** What the plugin's quote says of a way it found: the favor, what those who pass it on keep, and what is put on your side. */
export type Quoted = { amount: bigint; fee: bigint; total: bigint };

/**
 * Whether a favor of `amount` from the person of `tie` is recorded DIRECTLY on that tie. The service takes the way
 * that puts the least on your side and, among equals, the shortest (service/src/routing.rs): your own tie costs
 * nothing and is one step, so wherever it has room for the favor it is the way. `canFlowToYou` is that room.
 */
export const direct = (tie: Tie | null, amount: bigint): boolean => !!tie && amount > 0n && amount <= tie.canFlowToYou;

export type RecordProps<Q extends Quoted> = {
    /** The person who showed you the favor, as they are named on the screen, and their account. */
    who: string;
    peer: string;
    unit: Unit;
    /** Your tie with them in this unit, as it is now; null: there is none. */
    tie: Tie | null;
    /** The network can record favors (the plugin's `settings.routingReady`). */
    ready?: boolean;
    /** The amount a request's link asked for: what the sheet opens on. */
    asked?: bigint;
    face?: ReactNode;
    me?: ReactNode;
    /** Finds a way and seals it (the plugin's `quote`). It fails with the plugin's own sentence. */
    onQuote: (asked: { payee: string; unit: number; amount: bigint }) => Promise<Q>;
    /** Records the favor as quoted (the plugin's `record_favor`). */
    onRecord: (quote: Q, memo: string) => Promise<unknown>;
    onClose: () => void;
};

/**
 * RECORD A FAVOR SOMEBODY SHOWED YOU. First how much and a note: while it is typed, the lane shows where things
 * would stand if it is recorded on the tie between the two. Then the plugin finds a way and seals it, and what
 * will go on record is shown (the favor, what those who pass it on keep, what is put on your side); one press
 * records it as quoted. A quote that was refused is not offered again.
 */
export function RecordSheet<Q extends Quoted>({ who, peer, unit, tie, ready = true, asked, face, me, onQuote, onRecord, onClose }: RecordProps<Q>) {
    const [text, setText] = useState(asked ? written(asked, unit.places) : "");
    const [memo, setMemo] = useState("");
    const [quote, setQuote] = useState<Q | null>(null);
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState("");
    const steps = typed(text, unit.places) ?? 0n;
    const title = `Record a favor ${who} showed you`;
    const run = async <T,>(command: () => Promise<T>): Promise<T | undefined> => {
        setBusy(true);
        setFailure("");
        try {
            return await command();
        } catch (error) {
            setFailure(why(error));
            return undefined;
        } finally {
            setBusy(false);
        }
    };
    const ask = async (event: FormEvent) => {
        event.preventDefault();
        const read = amountTyped(text, unit);
        if ("wrong" in read) return setFailure(read.wrong);
        if (new TextEncoder().encode(memo).length > MAX_MEMO) return setFailure(`A note is at most ${MAX_MEMO} bytes.`);
        const quoted = await run(() => onQuote({ payee: peer, unit: unit.code, amount: read.amount }));
        if (quoted) setQuote(quoted);
    };
    const record = async () => {
        if (!quote) return;
        const done = await run(async () => {
            await onRecord(quote, memo);
            return true;
        });
        if (done) onClose();
        // (Something between the people changed, or the quote ran out: it is asked for again, not sent again.)
        else setQuote(null);
    };

    if (quote) {
        const onTie = quote.fee === 0n && direct(tie, quote.amount) ? tie : null;
        return (
            <Sheet title={title} onClose={onClose} busy={busy} testid="sheet-record">
                {onTie ? <TieMove who={who} unit={unit} tie={onTie} by={-quote.amount} face={face} me={me} /> : <p className="fs-way">{byOthers(quote, unit)}</p>}
                <Rows
                    rows={[
                        [`Favor ${who} showed you`, amountOf(quote.amount, unit), "amount"],
                        ...(quote.fee > 0n
                            ? ([
                                  ["Kept by those who pass it on", amountOf(quote.fee, unit), "kept"],
                                  ["Put on your side", amountOf(quote.total, unit), "total"],
                              ] as [string, ReactNode, string][])
                            : []),
                        ...(memo ? ([["Note", memo, "memo"]] as [string, ReactNode, string][]) : []),
                    ]}
                />
                <p className="quiet">Good for about a minute.</p>
                <Problem text={failure} />
                <button type="button" className="btn primary wide" disabled={busy} onClick={record} data-testid="record-confirm">
                    {busy ? "Recording…" : "Record this favor"}
                </button>
                <button type="button" className="btn plain wide" disabled={busy} onClick={() => setQuote(null)} data-testid="record-back">
                    Back
                </button>
            </Sheet>
        );
    }
    return (
        <Sheet title={title} onClose={onClose} busy={busy} testid="sheet-record">
            <form onSubmit={ask}>
                {!ready && (
                    <p className="quiet" data-testid="not-ready">
                        {NOT_READY}.
                    </p>
                )}
                <Field label={`How much, in ${unit.letters}`}>
                    <input
                        value={text}
                        onChange={(event) => {
                            setFailure("");
                            setText(event.target.value.trim());
                        }}
                        inputMode={unit.places ? "decimal" : "numeric"}
                        autoComplete="off"
                        placeholder={written(0n, unit.places)}
                        data-testid="field-amount"
                    />
                </Field>
                {/* The lane as it would be: only where the favor has room on the tie between the two, which is then the way. */}
                {tie && direct(tie, steps) ? (
                    <TieMove who={who} unit={unit} tie={tie} by={-steps} face={face} me={me} />
                ) : steps > 0n ? (
                    <p className="fs-way" data-testid="way">
                        {tie && tie.canFlowToYou > 0n ? `More than there is room for with ${who} directly (${amountOf(tie.canFlowToYou, unit)}).` : `There is no room for it with ${who} directly.`} A
                        way by people who pass favors on will be looked for; they may keep a part.
                    </p>
                ) : (
                    tie && <TieMove who={who} unit={unit} tie={tie} by={0n} face={face} me={me} />
                )}
                <Field label="Note" hint="For the two of you. Optional.">
                    <input
                        value={memo}
                        onChange={(event) => {
                            setFailure("");
                            setMemo(event.target.value);
                        }}
                        placeholder="Helped me move"
                        autoComplete="off"
                        data-testid="field-memo"
                    />
                </Field>
                <Problem text={failure} />
                <button type="submit" className="btn primary wide" disabled={busy || !ready} data-testid="record-quote">
                    {busy ? "Finding a way…" : "Continue"}
                </button>
            </form>
        </Sheet>
    );
}

/** A way that is not the tie between the two: who is on it is not said, only what they keep. */
export const byOthers = (quote: Quoted, unit: Pick<Unit, "letters" | "places">): string =>
    quote.fee > 0n ? `It goes by way of others, who keep ${amountOf(quote.fee, unit)}: ${amountOf(quote.total, unit)} is put on your side.` : "It goes by way of others, who keep nothing.";

// ---- a favor returned ------------------------------------------------------------------------------------------------

/** What was typed as a favor returned: more than nothing, and at most what you have shown them. */
export function returnTyped(text: string, who: string, tie: Tie, unit: Pick<Unit, "letters" | "places">): { amount: bigint } | { wrong: string } {
    const read = amountTyped(text, unit);
    if ("wrong" in read) return read;
    if (read.amount > tie.shownByYou) return { wrong: `That is more than the favors you have shown ${who} (${amountOf(tie.shownByYou, unit)}).` };
    return read;
}

/**
 * RECORD A FAVOR RETURNED: for the one who showed the favors that stand. It says the other person returned a favor
 * outside this app, and takes that much away from the favors you have shown them. Always on the tie between the
 * two, so the lane shows exactly where things would stand.
 */
export function ReturnSheet({
    who,
    unit,
    tie,
    face,
    me,
    onReturn,
    onClose,
}: {
    who: string;
    unit: Unit;
    tie: Tie;
    face?: ReactNode;
    me?: ReactNode;
    /** Records it (the plugin's `record_return`, under one reference for this sheet: the page's part). */
    onReturn: (asked: { peer: string; unit: number; amount: bigint }) => Promise<unknown>;
    onClose: () => void;
}) {
    const [text, setText] = useState("");
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState("");
    const steps = typed(text, unit.places) ?? 0n;
    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const read = returnTyped(text, who, tie, unit);
        if ("wrong" in read) return setFailure(read.wrong);
        setBusy(true);
        setFailure("");
        try {
            await onReturn({ peer: tie.peer, unit: tie.unit, amount: read.amount });
            onClose();
        } catch (error) {
            setFailure(why(error));
            setBusy(false);
        }
    };
    return (
        <Sheet title={`Record a favor ${who} returned`} onClose={onClose} busy={busy} testid="sheet-return">
            <form onSubmit={submit}>
                <Field label={`How much, in ${unit.letters}`} hint={`${who} returned it outside Favor. It is taken away from the favors you have shown them.`}>
                    <input
                        value={text}
                        onChange={(event) => {
                            setFailure("");
                            setText(event.target.value.trim());
                        }}
                        inputMode={unit.places ? "decimal" : "numeric"}
                        autoComplete="off"
                        placeholder={written(0n, unit.places)}
                        data-testid="field-amount"
                    />
                </Field>
                <button
                    type="button"
                    className="btn plain"
                    onClick={() => {
                        setFailure("");
                        setText(written(tie.shownByYou, unit.places));
                    }}
                    data-testid="return-all"
                >
                    All of it: {amountOf(tie.shownByYou, unit)}
                </button>
                <TieMove who={who} unit={unit} tie={tie} by={steps <= tie.shownByYou ? -steps : 0n} face={face} me={me} />
                <Problem text={failure} />
                <button type="submit" className="btn primary wide" disabled={busy} data-testid="return-submit">
                    {busy ? "Recording…" : "Record favor returned"}
                </button>
            </form>
        </Sheet>
    );
}
