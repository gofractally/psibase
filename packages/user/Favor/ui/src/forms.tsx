// The page's forms: each ends in ONE call of the plugin (a command), says
// the plugin's own sentence when it is done, and leaves the figures to be
// read again from the chain (model.ts).
import { type FormEvent, type ReactNode, useEffect, useRef, useState } from "react";
import QRCode from "qrcode";

import { steps } from "./goodwill.mjs";
import { requestLink } from "./links";
import type { Model, Once, Snapshot } from "./model";
import { decimal, percent, ppm, typed, unitTyped } from "./money.mjs";
import type { Quote, Unit } from "./plugin";
import type { Tie } from "./record";
import { NotASecret, blank, secretOf, secretWritten } from "./secret";
import { Field, Sheet, Switch } from "./ui";
import { ACCOUNT, DEFAULT_UNIT, NOT_READY, accountTyped, amountOf, isZero, whenOf, why } from "./words";
import { FOR_WHOM_WORDS, WHO_WORDS, quietProps } from "./quiet";

type FormProps = { model: Model; snapshot: Snapshot; onClose: () => void; onDone: (text: string) => void };

/** One command at a time: whether it is being sent, and the plugin's words when it was refused. */
const useCommand = () => {
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState("");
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
    return { busy, failure, setFailure, run };
};

const Problem = ({ text }: { text: string }) =>
    text ? (
        <p className="problem" role="alert" data-testid="problem">
            {text}
        </p>
    ) : null;

/**
 * What was typed, read into what the plugin takes (a unit by its code, an amount in whole steps): `read` gives it,
 * or throws the first thing wrong, in words, which is then `wrong`.
 */
const reading = <T,>(read: () => T): { said: T; wrong: "" } | { said: null; wrong: string } => {
    try {
        return { said: read(), wrong: "" };
    } catch (error) {
        return { said: null, wrong: (error as Error).message };
    }
};
const anAccount = (name: string, me: string | undefined) => {
    if (!ACCOUNT.test(name)) throw new Error("Enter the person's account name, such as alice.");
    if (name === me) throw new Error("Choose somebody other than yourself.");
};

// WHAT EACH FORM SENDS FOR WHAT A PERSON TYPED, apart from the screen so that it is tested alone (forms.test.tsx).
// `units`: the plugin's. `me`: the account. `name`: the other account, as typed (accountTyped). Each throws the
// first thing wrong, in words.

/** "Extend good will": the unit by its code, the amount in whole steps of it (0 ends it), the part kept in millionths. */
export const extendTyped = (units: readonly Unit[], me: string | undefined, name: string, denomination: string, amount: string, kept: string) => {
    anAccount(name, me);
    const unit = unitTyped(units, denomination);
    return { unit: unit.code, amount: typed(amount, unit), kept: ppm(kept) };
};

/**
 * "Record a favor": the unit's code, the amount in whole steps, and the request's secret as the 64 hex digits the
 * plugin takes, or null where none was given. A person types or pastes a secret in its written form (secret.ts),
 * never as hex.
 */
export const recordTyped = (units: readonly Unit[], me: string | undefined, name: string, denomination: string, amount: string, memo: string, secret: string) => {
    // THE SECRET IS READ FIRST, before anything else that may be wrong is said: a private key pasted in its box is
    // named, and taken out of the box, whatever else the form holds. (Throws `NotASecret`.)
    const given = blank(secret) ? null : secretOf(secret);
    anAccount(name, me);
    const unit = unitTyped(units, denomination);
    const asked = typed(amount, unit);
    if (asked <= 0n) throw new Error("Enter an amount greater than zero.");
    if (new TextEncoder().encode(memo).length > 256) throw new Error("A note is at most 256 bytes.");
    return { unit: unit.code, amount: asked, secret: given };
};

/** "Record a favor returned": the amount in whole steps of the tie's unit; more than nothing, and no more than the favors shown. */
export const returnTyped = (tie: Tie, amount: string): bigint => {
    const returned = typed(amount, tie);
    if (returned <= 0n) throw new Error("Enter an amount greater than zero.");
    if (returned > tie.shown_by_you) throw new Error(`That is more than the favors you have shown @${tie.peer} (${amountOf(tie.shown_by_you, tie)}).`);
    return returned;
};

/** "New request": the unit's code and the amount in whole steps (left empty: any amount, which the plugin takes as 0); `name` empty: for whoever holds the secret. */
export const requestTyped = (units: readonly Unit[], me: string | undefined, name: string, denomination: string, amount: string) => {
    const unit = unitTyped(units, denomination);
    const asked = amount ? typed(amount, unit) : 0n;
    if (name) anAccount(name, me);
    return { unit: unit.code, amount: asked };
};

/**
 * What a form's denomination opens on for the unit `code`: the unit's letters, as a person would type them. Not
 * given: the unit an invite's favor is in. null: left for the person to type. Empty too where Favor has no unit of
 * that code.
 */
const lettersFor = (units: readonly Unit[], code: number | null | undefined): string => (code === null ? "" : (units.find((unit) => unit.code === (code ?? DEFAULT_UNIT))?.letters ?? ""));

/** A UNIT IS TYPED BY ITS LETTERS and looked up among the plugin's own (money.mjs, `unitTyped`): what goes to the plugin is its code. */
const SymbolField = ({ value, onChange }: { value: string; onChange: (value: string) => void }) => (
    <Field label="Denomination" hint="One of Favor's units, by its letters, such as PSI, USD or HOUR.">
        <input value={value} onChange={(event) => onChange(event.target.value.toUpperCase())} maxLength={4} autoCapitalize="characters" autoComplete="off" spellCheck={false} data-testid="field-symbol" />
    </Field>
);

const AccountField = ({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => void }) => (
    <Field label={label}>
        <input value={value} onChange={(event) => onChange(event.target.value)} data-testid="field-account" {...quietProps(WHO_WORDS)} />
    </Field>
);

const AmountField = ({ label, hint, value, onChange, placeholder = "0" }: { label: string; hint?: string; value: string; onChange: (value: string) => void; placeholder?: string }) => (
    <Field label={label} hint={hint}>
        <input value={value} onChange={(event) => onChange(event.target.value.trim())} inputMode="decimal" placeholder={placeholder} autoComplete="off" data-testid="field-amount" />
    </Field>
);

/**
 * EXTEND, CHANGE OR END GOOD WILL. `peer`: the person (absent: typed here, by account name: "to anyone").
 * `unit`: the unit it opens on, by its code (null: left for the person to type). The good will is SET to the
 * amount: "0" ends it. A newcomer needs nothing set up first: this is one transaction of their own.
 */
export const ExtendForm = ({ model, snapshot, onClose, onDone, peer, unit }: FormProps & { peer?: string; unit?: number | null }) => {
    const [account, setAccount] = useState(peer ?? "");
    const [denomination, setDenomination] = useState(() => lettersFor(snapshot.units, unit));
    const name = accountTyped(account);
    /** What is there already between the two in this denomination, as last read. */
    const existing = snapshot.ties?.find((tie) => tie.peer === name && tie.letters === denomination.trim());
    const extended = existing && !isZero(existing.you_extend) ? existing : undefined;
    const [amount, setAmount] = useState<string | null>(null);
    const [kept, setKept] = useState<string | null>(null);
    const [passing, setPassing] = useState<boolean | null>(null);
    // (What was not touched follows what is on record; a new tie passes favors on and keeps nothing.)
    const amountNow = amount ?? (extended ? decimal(extended.you_extend, extended.places) : "");
    const keptNow = kept ?? (existing ? percent(existing.your_fee_ppm) : "0");
    const passingNow = passing ?? existing?.your_forwarding ?? true;
    const { busy, failure, setFailure, run } = useCommand();
    const ends = amountNow !== "" && /^0*(\.0*)?$/.test(amountNow);
    const verb = ends ? "End good will" : extended ? "Change good will" : "Extend good will";

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const { said, wrong } = reading(() => extendTyped(snapshot.units, snapshot.user, name, denomination, amountNow, keptNow));
        if (said === null) return setFailure(wrong);
        const done = await run(() => model.extend(name, said.unit, said.amount, said.kept, passingNow));
        if (done) onDone(done.text);
    };

    return (
        <Sheet title={peer ? `${extended ? "Good will to" : "Extend good will to"} @${peer}` : "Extend good will"} onClose={onClose} busy={busy} testid="sheet-extend">
            <form onSubmit={submit}>
                <p className="lead">Good will is how much favor you are willing to show someone before any comes back. Nothing leaves your account, and you can change or end it at any time.</p>
                {!peer && <AccountField label="To whom" value={account} onChange={setAccount} />}
                <AmountField label="Good will you extend" hint={extended ? `Now ${amountOf(extended.you_extend, extended)}. Enter 0 to end it; what is on record between you stays.` : undefined} value={amountNow} onChange={setAmount} placeholder="200" />
                <SymbolField value={denomination} onChange={setDenomination} />
                <Switch
                    on={passingNow}
                    onChange={setPassing}
                    label="Let favors pass through"
                    hint={`Favors between other people may go by way of you toward ${name ? `@${name}` : "this person"}, within this good will.`}
                    testid="field-passing"
                />
                {passingNow && (
                    <Field label="What you keep of a favor you pass on (%)" hint="0 keeps nothing. Up to 4 decimal places, such as 1 or 0.25.">
                        <input value={keptNow} onChange={(event) => setKept(event.target.value.trim())} inputMode="decimal" autoComplete="off" data-testid="field-kept" />
                    </Field>
                )}
                <Problem text={failure} />
                <button type="submit" className="btn primary wide" disabled={busy} data-testid="extend-submit">
                    {busy ? "Sending…" : verb}
                </button>
            </form>
        </Sheet>
    );
};

/** "End your good will to @x?": one press that sets it to 0, with what the tie says of passing favors on left as it is. */
export const EndForm = ({ model, onClose, onDone, tie }: FormProps & { tie: Tie }) => {
    const { busy, failure, run } = useCommand();
    return (
        <Sheet title={`End good will to @${tie.peer}`} onClose={onClose} busy={busy} testid="sheet-end">
            <p className="lead">
                You extend @{tie.peer} {amountOf(tie.you_extend, tie)} of good will. Ending it leaves no room for more favors from you to them. What is on record between you stays, and you can extend good will again at any time.
            </p>
            <Problem text={failure} />
            <button
                type="button"
                className="btn danger wide"
                disabled={busy}
                data-testid="end-submit"
                onClick={async () => {
                    const done = await run(() => model.extend(tie.peer, tie.unit, 0n, tie.your_fee_ppm, tie.your_forwarding));
                    if (done) onDone(done.text);
                }}
            >
                {busy ? "Sending…" : "End good will"}
            </button>
            <button type="button" className="btn plain wide" onClick={onClose} disabled={busy}>
                Keep it
            </button>
        </Sheet>
    );
};

const Rows = ({ rows }: { rows: [string, ReactNode, string?][] }) => (
    <dl className="rows">
        {rows.map(([label, value, key]) => (
            <div key={label}>
                <dt>{label}</dt>
                <dd data-row={key}>{value}</dd>
            </div>
        ))}
    </dl>
);

/**
 * RECORD A FAVOR SOMEBODY SHOWED YOU. First what and from whom; the plugin then finds a way (directly where the
 * tie has room, otherwise by way of people who pass favors on) and seals it as a quote; the quote is shown (the
 * favor, what those who pass it on keep, what goes on record on your side) and one press records it as quoted.
 * `unit` and `amount`: what it opens on (a request's link gives them: the unit's code, whole steps of it). The
 * quote's reference is the plugin's own; the page gives none.
 */
export const RecordForm = ({ model, snapshot, onClose, onDone, peer, unit, amount: amountAsked, secret: secretGiven }: FormProps & { peer?: string; unit?: number; amount?: bigint; secret?: string }) => {
    const [account, setAccount] = useState(peer ?? "");
    const [denomination, setDenomination] = useState(() => lettersFor(snapshot.units, unit));
    // (An amount asked for is filled in only where Favor has the unit it is of: its places say how it is written.)
    const [amount, setAmount] = useState(() => {
        const asked = snapshot.units.find((known) => known.code === unit);
        return asked && amountAsked ? decimal(amountAsked, asked.places) : "";
    });
    const [memo, setMemo] = useState("");
    const [secret, setSecret] = useState(secretGiven ?? "");
    const [quote, setQuote] = useState<Quote | null>(null);
    const { busy, failure, setFailure, run } = useCommand();
    const name = accountTyped(account);
    const ready = snapshot.settings?.routing_ready !== false;

    const ask = async (event: FormEvent) => {
        event.preventDefault();
        let said: ReturnType<typeof recordTyped>;
        try {
            said = recordTyped(snapshot.units, snapshot.user, name, denomination, amount, memo, secret);
        } catch (error) {
            // A private key in the secret's box: the sentence says it was sent nowhere, and the page keeps nothing
            // of it either. (THIS LINE IS HELD BY NO TEST OF THIS FOLDER: they draw a form once and cannot press
            // it. forms.test.tsx holds `recordTyped` to saying which refusal is a key's; a key left in its box is
            // seen only in a browser.)
            if (error instanceof NotASecret && error.privateKey) setSecret("");
            return setFailure((error as Error).message);
        }
        const quoted = await run(() => model.quote(name, said.unit, said.amount, said.secret));
        if (quoted) setQuote(quoted);
    };
    const record = async () => {
        if (!quote) return;
        const done = await run(() => model.recordFavor(quote, memo));
        if (done) onDone(done.text);
        // (A quote that was refused is not offered again: something between the people changed, or it ran out.)
        else setQuote(null);
    };

    const title = peer ? `Record a favor @${peer} showed you` : "Record a favor someone showed you";
    if (quote) {
        // The quote's figures are the plugin's, in whole steps of its unit; the quote itself goes back as it was given.
        const counted = model.unit(quote.unit);
        return (
            <Sheet title={title} onClose={onClose} busy={busy} testid="sheet-record">
                <p className="lead">This is what will go on record. It is good for about a minute.</p>
                <Rows
                    rows={[
                        [`Favor @${quote.payee} showed you`, amountOf(steps(quote.amount), counted), "amount"],
                        ["Kept by those who pass it on", amountOf(steps(quote.fee), counted), "kept"],
                        ["Goes on record on your side", amountOf(steps(quote.total), counted), "total"],
                        ...(memo ? ([["Note", memo, "memo"]] as [string, ReactNode, string][]) : []),
                    ]}
                />
                <Problem text={failure} />
                <button type="button" className="btn primary wide" disabled={busy} onClick={record} data-testid="record-confirm">
                    {busy ? "Recording…" : "Record this favor"}
                </button>
                <button type="button" className="btn plain wide" disabled={busy} onClick={() => setQuote(null)}>
                    Back
                </button>
            </Sheet>
        );
    }
    return (
        <Sheet title={title} onClose={onClose} busy={busy} testid="sheet-record">
            <form onSubmit={ask}>
                <p className="lead">A favor is a non-binding record of good will between people. It goes on record directly where there is good will between the two of you, and otherwise by way of people who pass favors on.</p>
                {!ready && (
                    <p className="quiet" data-testid="not-ready">
                        {NOT_READY}.
                    </p>
                )}
                {!peer && <AccountField label="Who showed you the favor" value={account} onChange={setAccount} />}
                <AmountField label="How much" value={amount} onChange={setAmount} />
                <SymbolField value={denomination} onChange={setDenomination} />
                <Field label="Note" hint="For the two of you. Optional.">
                    <input value={memo} onChange={(event) => setMemo(event.target.value)} placeholder="Helped me move" autoComplete="off" data-testid="field-memo" />
                </Field>
                <details>
                    <summary>More options</summary>
                    <Field label="Request secret" hint="If they gave you the secret of a request of theirs: 51 letters and digits that begin with 3.">
                        <input value={secret} onChange={(event) => setSecret(event.target.value)} autoCapitalize="none" autoComplete="off" spellCheck={false} data-testid="field-secret" />
                    </Field>
                </details>
                <Problem text={failure} />
                <button type="submit" className="btn primary wide" disabled={busy || !ready} data-testid="record-quote">
                    {busy ? "Finding a way…" : "Continue"}
                </button>
            </form>
        </Sheet>
    );
};

/**
 * RECORD A FAVOR RETURNED: for the one in whose favor the balance stands. It says the other person returned a
 * favor outside this app, and takes that much away from the favors you have shown them.
 */
export const ReturnForm = ({ model, onClose, onDone, tie }: FormProps & { tie: Tie }) => {
    const [amount, setAmount] = useState("");
    // THIS ONE THING, for as long as the form is open: the plugin's reference for it is asked for with the first
    // try and handed back with every try (model.ts, `Once`), so that pressing again records once.
    const once = useRef<Once>({});
    const { busy, failure, setFailure, run } = useCommand();
    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const { said, wrong } = reading(() => returnTyped(tie, amount));
        if (said === null) return setFailure(wrong);
        const done = await run(() => model.recordReturn(tie.peer, tie.unit, said, once.current));
        if (done) onDone(done.text);
    };
    return (
        <Sheet title={`Record a favor @${tie.peer} returned`} onClose={onClose} busy={busy} testid="sheet-return">
            <form onSubmit={submit}>
                <p className="lead">
                    Use this when @{tie.peer} returned a favor outside Favor. It takes that much away from the favors you have shown them, now {amountOf(tie.shown_by_you, tie)}.
                </p>
                <AmountField label={`How much (${tie.letters})`} value={amount} onChange={setAmount} />
                <button type="button" className="btn plain" onClick={() => setAmount(decimal(tie.shown_by_you, tie.places))} data-testid="return-all">
                    All of it: {amountOf(tie.shown_by_you, tie)}
                </button>
                <Problem text={failure} />
                <button type="submit" className="btn primary wide" disabled={busy} data-testid="return-submit">
                    {busy ? "Recording…" : "Record favor returned"}
                </button>
            </form>
        </Sheet>
    );
};

const PERIODS: [string, number][] = [
    ["1 hour", 3600],
    ["1 day", 86400],
    ["7 days", 7 * 86400],
    ["30 days", 30 * 86400],
];

/** Copies `text`; false where the browser lets this page copy nothing (the field is there to be copied by hand). */
const copy = async (text: string): Promise<boolean> => {
    try {
        await navigator.clipboard.writeText(text);
        return true;
    } catch {
        return false;
    }
};

const Copyable = ({ label, value, testid }: { label: string; value: string; testid: string }) => {
    const [said, setSaid] = useState("");
    return (
        <div className="copyable">
            <Field label={label}>
                <input readOnly value={value} onFocus={(event) => event.target.select()} data-testid={testid} />
            </Field>
            <button type="button" className="btn" onClick={async () => setSaid((await copy(value)) ? "Copied" : "Select it and copy")} aria-live="polite">
                {said || "Copy"}
            </button>
        </div>
    );
};

/** What is handed over of a request: its unit (by code), its amount in whole steps (0: any), its secret as the plugin's hex digits, and when it runs out. */
export type Shared = { unit: number; amount: bigint; secret: string; expires_at: number };

/** A request to hand over: its link (as text and as a code to scan) and its secret, both with the secret in its written form (secret.ts), never hex. */
export const Share = ({ user, request }: { user: string; request: Shared }) => {
    const written = secretWritten(request.secret);
    const link = requestLink(window.location.origin, { from: user, unit: request.unit, amount: request.amount, secret: written });
    const [code, setCode] = useState("");
    useEffect(() => {
        let live = true;
        // (Drawn here, in the page: the link holds the secret and is given to no service.)
        QRCode.toDataURL(link, { margin: 1, width: 220, errorCorrectionLevel: "M" }).then(
            (drawn: string) => live && setCode(drawn),
            () => undefined,
        );
        return () => {
            live = false;
        };
    }, [link]);
    return (
        <div data-testid="share">
            <p className="lead">Give this to the person you showed the favor. Whoever has it can record that favor once, until {whenOf(request.expires_at)}.</p>
            {code && <img className="qr" src={code} width={220} height={220} alt="The request's link as a code to scan" data-testid="share-qr" />}
            <Copyable label="Link" value={link} testid="share-link" />
            <Copyable label="Secret" value={written} testid="share-secret" />
        </div>
    );
};

/** A NEW REQUEST: ask someone to record a favor you showed them. The plugin makes the secret and keeps it on this device. */
export const RequestForm = ({ model, snapshot, onClose }: Omit<FormProps, "onDone">) => {
    const [amount, setAmount] = useState("");
    const [denomination, setDenomination] = useState(() => lettersFor(snapshot.units, undefined));
    const [from, setFrom] = useState("");
    const [seconds, setSeconds] = useState(86400);
    const [made, setMade] = useState<Shared | null>(null);
    const { busy, failure, setFailure, run } = useCommand();
    const name = accountTyped(from);
    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const { said, wrong } = reading(() => requestTyped(snapshot.units, snapshot.user, name, denomination, amount));
        if (said === null) return setFailure(wrong);
        const answer = await run(() => model.createRequest(said.unit, said.amount, seconds, name));
        if (answer) setMade({ ...said, secret: answer.secret, expires_at: answer.expires_at });
    };
    if (made)
        return (
            <Sheet title="Request made" onClose={onClose} testid="sheet-request">
                <Share user={snapshot.user ?? ""} request={made} />
                <button type="button" className="btn primary wide" onClick={onClose} data-testid="request-done">
                    Done
                </button>
            </Sheet>
        );
    return (
        <Sheet title="Ask someone to record a favor" onClose={onClose} busy={busy} testid="sheet-request">
            <form onSubmit={submit}>
                <p className="lead">A request lets one person record, once, a favor you showed them. You give them its link or its secret.</p>
                <AmountField label="How much" hint="Leave empty for any amount." value={amount} onChange={setAmount} placeholder="Any amount" />
                <SymbolField value={denomination} onChange={setDenomination} />
                <Field label="For whom" hint="Leave empty for whoever holds the secret.">
                    <input value={from} onChange={(event) => setFrom(event.target.value)} data-testid="field-from" {...quietProps(FOR_WHOM_WORDS)} />
                </Field>
                <Field label="Good for">
                    <select value={seconds} onChange={(event) => setSeconds(Number(event.target.value))} data-testid="field-period">
                        {PERIODS.map(([label, value]) => (
                            <option key={value} value={value}>
                                {label}
                            </option>
                        ))}
                    </select>
                </Field>
                <Problem text={failure} />
                <button type="submit" className="btn primary wide" disabled={busy} data-testid="request-submit">
                    {busy ? "Sending…" : "Make request"}
                </button>
            </form>
        </Sheet>
    );
};
