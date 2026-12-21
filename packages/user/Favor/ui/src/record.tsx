// Recording a favor, and a favor returned, with one person in one unit: two sheets that DRAW what the record would
// do. Every favor moves what stands along the tie's lane, one way or the other; the sheet shows the lane as it
// would be while the amount is typed, before anything is asked of the chain.
//
// Like the drawn screens (screens.tsx), nothing here asks anything of the plugin: what a person asked for leaves
// through the callbacks, and the page's part hands those to the plugin's `quote`, `record_favor` and
// `record_return`. The reference a record is made under is the page's part too, and so is the secret a request's
// link gave: the sheet holds neither. A secret typed or pasted by hand is read here (picture.ts `secretTyped`) and
// leaves through the same callbacks, as its 32 bytes.
import { type FormEvent, type ReactNode, useState } from "react";

import { typed, written } from "./draw";
import { type Tie, type Unit, amountOf, secretTyped } from "./picture";
import { WHO_WORDS, quietProps } from "./quiet";
import { type Names, MAX_AMOUNT, nameOf } from "./screens";
import { TieMove } from "./tie-drawn";
import { Field, Sheet } from "./ui";
import { NO_UNIT, OPENS_ON, UnitPicker } from "./units";
import { named, whoTyped } from "./who";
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

/** What is said where what was typed as a request's secret is not one (the terminal view's sentence). */
export const NOT_A_SECRET = "That is not a request's secret (64 hex digits).";

/**
 * What a way is asked for: who showed the favor (their account, no "@"), the unit's code, the amount in the
 * unit's smallest steps, and the secret of a request of theirs where one was typed in the sheet: its 32 bytes.
 */
export type Asked = { payee: string; unit: number; amount: bigint; secret: Uint8Array | null };

/**
 * What was typed in the sheet, as a way is asked for with it; or the first thing wrong with it, in words: said
 * BEFORE ANYTHING IS ASKED of the plugin. `payee`: the account of the person on the screen, or what was typed as
 * somebody's account. A secret is the 64 hex digits of a request's, in either case, with spaces around it dropped;
 * nothing typed there: none.
 */
export function askedTyped(sheet: { payee: { account: string } | { typed: string }; unit: Unit | null; amount: string; memo: string; secret: string }, you?: string): Asked | { wrong: string } {
    const from = "account" in sheet.payee ? sheet.payee : whoTyped(sheet.payee.typed, you);
    if ("wrong" in from) return from;
    if (!sheet.unit) return { wrong: NO_UNIT };
    const read = amountTyped(sheet.amount, sheet.unit);
    if ("wrong" in read) return read;
    if (new TextEncoder().encode(sheet.memo).length > MAX_MEMO) return { wrong: `A note is at most ${MAX_MEMO} bytes.` };
    const secret = secretTyped(sheet.secret);
    if (secret === "wrong") return { wrong: NOT_A_SECRET };
    return { payee: from.account, unit: sheet.unit.code, amount: read.amount, secret };
}

/** The person is on the screen: the sheet is about them, in one unit. */
type OnScreen = {
    /** The person who showed you the favor, as they are named on the screen, and their account. */
    who: string;
    peer: string;
    unit: Unit;
    /** Your tie with them in this unit, as it is now; null: there is none. */
    tie: Tie | null;
};
/** The person is NOT on the screen: their account is typed in the sheet, and the unit picked there. */
type Somebody = {
    peer?: undefined;
    /** The built-in units, by code: the plugin's `units`. */
    units: ReadonlyMap<number, Unit>;
    /** Your ties: their units are offered first, and a tie the typed account has in the unit is drawn. */
    ties?: Tie[];
    names?: Names;
    /** The account that is signed in: refused as the other person before anything is asked. */
    you?: string;
    /** The code of the unit the sheet opens on. */
    opensOn?: number;
};
export type RecordProps<Q extends Quoted> = (OnScreen | Somebody) & {
    /** The network can record favors (the plugin's `settings.routingReady`). */
    ready?: boolean;
    /** The amount a request's link asked for: what the sheet opens on. */
    asked?: bigint;
    face?: ReactNode;
    me?: ReactNode;
    /** Finds a way and seals it (the plugin's `quote`). It fails with the plugin's own sentence. */
    onQuote: (asked: Asked) => Promise<Q>;
    /** Records the favor as quoted (the plugin's `record_favor`). `secret`: the one the way was asked for with. */
    onRecord: (quote: Q, memo: string, secret: Uint8Array | null) => Promise<unknown>;
    onClose: () => void;
};

/** What the secret's field says to a browser: an example of what is typed. */
const SECRET_WORDS = { example: "3f9a…" };

/**
 * RECORD A FAVOR SOMEBODY SHOWED YOU. First how much and a note: while it is typed, the lane shows where things
 * would stand if it is recorded on the tie between the two. Then the plugin finds a way and seals it, and what
 * will go on record is shown (the favor, what those who pass it on keep, what is put on your side); one press
 * records it as quoted. A quote that was refused is not offered again.
 *
 * FOR SOMEBODY WHO IS NOT ON THE SCREEN (no `peer`): their account is typed and the unit picked in the sheet.
 * Where you have no tie with them in the unit there is no lane to draw, and the favor is said in words only.
 *
 * AGAINST A REQUEST: the secret of a request of theirs may be typed or pasted (64 hex digits); what is not one is
 * said before anything is asked. A secret a request's LINK gave is the page's part, and is never in this sheet.
 */
export function RecordSheet<Q extends Quoted>(props: RecordProps<Q>) {
    const { ready = true, asked, face, me, onQuote, onRecord, onClose } = props;
    const [account, setAccount] = useState("");
    const [code, setCode] = useState<number | null>(() => {
        if (props.peer !== undefined) return props.unit.code;
        const opensOn = props.opensOn ?? OPENS_ON;
        return props.units.has(opensOn) ? opensOn : null;
    });
    // Who the sheet is about, as it stands: the person on the screen, or whoever is typed so far.
    const typedPeer = named(account);
    const unit = props.peer !== undefined ? props.unit : code === null ? null : (props.units.get(code) ?? null);
    const peer = props.peer !== undefined ? props.peer : typedPeer;
    const who = props.peer !== undefined ? props.who : typedPeer === null ? "them" : nameOf(props.names, typedPeer);
    const tie = props.peer !== undefined ? props.tie : (typedPeer !== null && unit && props.ties?.find((t) => t.peer === typedPeer && t.unit === unit.code)) || null;
    const [text, setText] = useState(asked && unit ? written(asked, unit.places) : "");
    const [memo, setMemo] = useState("");
    const [secret, setSecret] = useState("");
    const [quote, setQuote] = useState<{ quoted: Q; who: string; peer: string; unit: Unit; secret: Uint8Array | null } | null>(null);
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState("");
    const steps = unit ? (typed(text, unit.places) ?? 0n) : 0n;
    const title = props.peer !== undefined ? `Record a favor ${who} showed you` : "Record a favor somebody showed you";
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
    /** What was said of what was typed before is over once something else is typed. */
    const typedIn =
        <T,>(set: (value: T) => void) =>
        (value: T) => {
            setFailure("");
            set(value);
        };
    const ask = async (event: FormEvent) => {
        event.preventDefault();
        const read = askedTyped({ payee: props.peer !== undefined ? { account: props.peer } : { typed: account }, unit, amount: text, memo, secret }, props.peer === undefined ? props.you : undefined);
        if ("wrong" in read) return setFailure(read.wrong);
        // (The unit is there: a way is asked for only with one.)
        const to = { who: props.peer !== undefined ? props.who : nameOf(props.names, read.payee), peer: read.payee, unit: unit!, secret: read.secret };
        const quoted = await run(() => onQuote(read));
        if (quoted) setQuote({ quoted, ...to });
    };
    const record = async () => {
        if (!quote) return;
        const done = await run(async () => {
            await onRecord(quote.quoted, memo, quote.secret);
            return true;
        });
        if (done) onClose();
        // (Something between the people changed, or the quote ran out: it is asked for again, not sent again.)
        else setQuote(null);
    };

    if (quote) {
        const { quoted } = quote;
        const onTie = quoted.fee === 0n && tie && tie.peer === quote.peer && tie.unit === quote.unit.code && direct(tie, quoted.amount) ? tie : null;
        return (
            <Sheet title={title} onClose={onClose} busy={busy} testid="sheet-record">
                {onTie ? <TieMove who={quote.who} unit={quote.unit} tie={onTie} by={-quoted.amount} face={face} me={me} /> : <p className="fs-way">{byOthers(quoted, quote.unit)}</p>}
                <Rows
                    rows={[
                        [`Favor ${quote.who} showed you`, amountOf(quoted.amount, quote.unit), "amount"],
                        ...(quoted.fee > 0n
                            ? ([
                                  ["Kept by those who pass it on", amountOf(quoted.fee, quote.unit), "kept"],
                                  ["Put on your side", amountOf(quoted.total, quote.unit), "total"],
                              ] as [string, ReactNode, string][])
                            : []),
                        ...(quote.secret ? ([["Against a request of theirs", "Yes", "request"]] as [string, ReactNode, string][]) : []),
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
                {props.peer === undefined && (
                    <>
                        <Field label="Who showed you the favor">
                            <input value={account} onChange={(event) => typedIn(setAccount)(event.target.value)} data-testid="field-account" {...quietProps(WHO_WORDS)} />
                        </Field>
                        <UnitPicker units={props.units} ties={props.ties} value={code} onPick={(picked) => typedIn(setCode)(picked.code)} />
                    </>
                )}
                <Field label={unit ? `How much, in ${unit.letters}` : "How much"}>
                    <input
                        value={text}
                        onChange={(event) => typedIn(setText)(event.target.value.trim())}
                        inputMode={unit && unit.places === 0 ? "numeric" : "decimal"}
                        autoComplete="off"
                        placeholder={unit ? written(0n, unit.places) : ""}
                        data-testid="field-amount"
                    />
                </Field>
                {/* The lane as it would be: only where the favor has room on the tie between the two, which is then the way. */}
                {unit && tie && direct(tie, steps) ? (
                    <TieMove who={who} unit={unit} tie={tie} by={-steps} face={face} me={me} />
                ) : unit && peer !== null && steps > 0n ? (
                    <p className="fs-way" data-testid="way">
                        {tie && tie.canFlowToYou > 0n ? `More than there is room for with ${who} directly (${amountOf(tie.canFlowToYou, unit)}).` : `There is no room for it with ${who} directly.`} A
                        way by people who pass favors on will be looked for; they may keep a part.
                    </p>
                ) : (
                    unit && tie && <TieMove who={who} unit={unit} tie={tie} by={0n} face={face} me={me} />
                )}
                <Field label="Note" hint="For the two of you. Optional.">
                    <input value={memo} onChange={(event) => typedIn(setMemo)(event.target.value)} placeholder="Helped me move" autoComplete="off" data-testid="field-memo" />
                </Field>
                <details data-testid="against-request">
                    <summary>Record it against a request</summary>
                    <Field label="Request secret" hint="64 digits and letters a to f, as they gave it to you.">
                        <input value={secret} onChange={(event) => typedIn(setSecret)(event.target.value)} data-testid="field-secret" {...quietProps(SECRET_WORDS)} />
                    </Field>
                </details>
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
