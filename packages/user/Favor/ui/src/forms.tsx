// The page's forms: each ends in ONE call of the plugin (a command), says
// the plugin's own sentence when it is done, and leaves the figures to be
// read again from the chain (model.ts).
import { type FormEvent, type ReactNode, useEffect, useState } from "react";
import QRCode from "qrcode";

import { requestLink } from "./links";
import type { Model, Snapshot } from "./model";
import { percent, ppm, symbol as checkSymbol, units } from "./money.mjs";
import type { Quote, Request, Tie } from "./plugin";
import { Field, Sheet, Switch } from "./ui";
import { ACCOUNT, DEFAULT_SYMBOL, NOT_READY, accountTyped, amountOf, isZero, whenOf, why } from "./words";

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

/** What was typed, checked as the plugin will check it; the first thing wrong, in words, or "". */
const check = (...tests: (() => unknown)[]): string => {
    for (const test of tests) {
        try {
            test();
        } catch (error) {
            return (error as Error).message;
        }
    }
    return "";
};
const anAccount = (name: string, me: string | undefined) => () => {
    if (!ACCOUNT.test(name)) throw new Error("Enter the person's account name, such as alice.");
    if (name === me) throw new Error("Choose somebody other than yourself.");
};

const SymbolField = ({ value, onChange }: { value: string; onChange: (value: string) => void }) => (
    <Field label="Denomination" hint="A word the two of you agree on: 2 to 12 letters, such as PSI or HOURS.">
        <input value={value} onChange={(event) => onChange(event.target.value.toUpperCase())} maxLength={12} autoCapitalize="characters" autoComplete="off" spellCheck={false} data-testid="field-symbol" />
    </Field>
);

const AccountField = ({ label, value, onChange }: { label: string; value: string; onChange: (value: string) => void }) => (
    <Field label={label}>
        <input value={value} onChange={(event) => onChange(event.target.value)} placeholder="account name" autoCapitalize="none" autoComplete="off" autoCorrect="off" spellCheck={false} data-testid="field-account" />
    </Field>
);

const AmountField = ({ label, hint, value, onChange, placeholder = "0" }: { label: string; hint?: string; value: string; onChange: (value: string) => void; placeholder?: string }) => (
    <Field label={label} hint={hint}>
        <input value={value} onChange={(event) => onChange(event.target.value.trim())} inputMode="decimal" placeholder={placeholder} autoComplete="off" data-testid="field-amount" />
    </Field>
);

/**
 * EXTEND, CHANGE OR END GOOD WILL. `peer`: the person (absent: typed here, by account name: "to anyone").
 * `symbol`: the denomination it opens on. The good will is SET to the amount: "0" ends it. A newcomer needs
 * nothing set up first: this is one transaction of their own.
 */
export const ExtendForm = ({ model, snapshot, onClose, onDone, peer, symbol }: FormProps & { peer?: string; symbol?: string }) => {
    const [account, setAccount] = useState(peer ?? "");
    const [denomination, setDenomination] = useState(symbol ?? DEFAULT_SYMBOL);
    const name = accountTyped(account);
    /** What is there already between the two in this denomination, as last read. */
    const existing = snapshot.ties?.find((tie) => tie.peer === name && tie.symbol === denomination);
    const extended = existing && !isZero(existing.you_extend) ? existing : undefined;
    const [amount, setAmount] = useState<string | null>(null);
    const [kept, setKept] = useState<string | null>(null);
    const [passing, setPassing] = useState<boolean | null>(null);
    // (What was not touched follows what is on record; a new tie passes favors on and keeps nothing.)
    const amountNow = amount ?? (extended ? extended.you_extend : "");
    const keptNow = kept ?? (existing ? percent(existing.your_fee_ppm) : "0");
    const passingNow = passing ?? existing?.your_forwarding ?? true;
    const { busy, failure, setFailure, run } = useCommand();
    const ends = amountNow !== "" && /^0*(\.0*)?$/.test(amountNow);
    const verb = ends ? "End good will" : extended ? "Change good will" : "Extend good will";

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const wrong = check(
            anAccount(name, snapshot.user),
            () => checkSymbol(denomination),
            () => units(amountNow),
            () => ppm(keptNow),
        );
        if (wrong) return setFailure(wrong);
        const done = await run(() => model.extend(name, denomination, amountNow, ppm(keptNow), passingNow));
        if (done) onDone(done.text);
    };

    return (
        <Sheet title={peer ? `${extended ? "Good will to" : "Extend good will to"} @${peer}` : "Extend good will"} onClose={onClose} busy={busy} testid="sheet-extend">
            <form onSubmit={submit}>
                <p className="lead">Good will is how much favor you are willing to show someone before any comes back. Nothing leaves your account, and you can change or end it at any time.</p>
                {!peer && <AccountField label="To whom" value={account} onChange={setAccount} />}
                <AmountField label="Good will you extend" hint={extended ? `Now ${amountOf(extended.you_extend, denomination)}. Enter 0 to end it; what is on record between you stays.` : undefined} value={amountNow} onChange={setAmount} placeholder="200" />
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
                You extend @{tie.peer} {amountOf(tie.you_extend, tie.symbol)} of good will. Ending it leaves no room for more favors from you to them. What is on record between you stays, and you can extend good will again at any time.
            </p>
            <Problem text={failure} />
            <button
                type="button"
                className="btn danger wide"
                disabled={busy}
                data-testid="end-submit"
                onClick={async () => {
                    const done = await run(() => model.extend(tie.peer, tie.symbol, "0", tie.your_fee_ppm, tie.your_forwarding));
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
 */
export const RecordForm = ({ model, snapshot, onClose, onDone, peer, symbol, amount: amountAsked, secret: secretGiven }: FormProps & { peer?: string; symbol?: string; amount?: string; secret?: string }) => {
    const [account, setAccount] = useState(peer ?? "");
    const [denomination, setDenomination] = useState(symbol ?? DEFAULT_SYMBOL);
    const [amount, setAmount] = useState(amountAsked ?? "");
    const [memo, setMemo] = useState("");
    const [secret, setSecret] = useState(secretGiven ?? "");
    const [reference, setReference] = useState("");
    const [quote, setQuote] = useState<Quote | null>(null);
    const { busy, failure, setFailure, run } = useCommand();
    const name = accountTyped(account);
    const ready = snapshot.settings?.routing_ready !== false;

    const ask = async (event: FormEvent) => {
        event.preventDefault();
        const wrong = check(
            anAccount(name, snapshot.user),
            () => checkSymbol(denomination),
            () => {
                if (units(amount) <= 0n) throw new Error("Enter an amount greater than zero.");
            },
            () => {
                if (new TextEncoder().encode(memo).length > 256) throw new Error("A note is at most 256 bytes.");
            },
        );
        if (wrong) return setFailure(wrong);
        const quoted = await run(() => model.quote(name, denomination, amount, reference.trim(), secret.trim()));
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
    if (quote)
        return (
            <Sheet title={title} onClose={onClose} busy={busy} testid="sheet-record">
                <p className="lead">This is what will go on record. It is good for about a minute.</p>
                <Rows
                    rows={[
                        [`Favor @${quote.payee} showed you`, amountOf(quote.amount, quote.symbol), "amount"],
                        ["Kept by those who pass it on", amountOf(quote.fee, quote.symbol), "kept"],
                        ["Goes on record on your side", amountOf(quote.total, quote.symbol), "total"],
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
                    <Field label="Request secret" hint="If they gave you the secret of a request of theirs.">
                        <input value={secret} onChange={(event) => setSecret(event.target.value)} autoCapitalize="none" autoComplete="off" spellCheck={false} data-testid="field-secret" />
                    </Field>
                    <Field label="Reference" hint="8 to 64 letters, digits and hyphens. The same reference records once. Left empty, one is made.">
                        <input value={reference} onChange={(event) => setReference(event.target.value)} autoCapitalize="none" autoComplete="off" spellCheck={false} data-testid="field-reference" />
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
    const [reference, setReference] = useState("");
    const { busy, failure, setFailure, run } = useCommand();
    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const wrong = check(() => {
            if (units(amount) <= 0n) throw new Error("Enter an amount greater than zero.");
            if (units(amount) > units(tie.shown_by_you)) throw new Error(`That is more than the favors you have shown @${tie.peer} (${amountOf(tie.shown_by_you, tie.symbol)}).`);
        });
        if (wrong) return setFailure(wrong);
        const done = await run(() => model.recordReturn(tie.peer, tie.symbol, amount, reference.trim()));
        if (done) onDone(done.text);
    };
    return (
        <Sheet title={`Record a favor @${tie.peer} returned`} onClose={onClose} busy={busy} testid="sheet-return">
            <form onSubmit={submit}>
                <p className="lead">
                    Use this when @{tie.peer} returned a favor outside Favor. It takes that much away from the favors you have shown them, now {amountOf(tie.shown_by_you, tie.symbol)}.
                </p>
                <AmountField label={`How much (${tie.symbol})`} value={amount} onChange={setAmount} />
                <button type="button" className="btn plain" onClick={() => setAmount(tie.shown_by_you)} data-testid="return-all">
                    All of it: {amountOf(tie.shown_by_you, tie.symbol)}
                </button>
                <details>
                    <summary>More options</summary>
                    <Field label="Reference" hint="8 to 64 letters, digits and hyphens. The same reference records once. Left empty, one is made.">
                        <input value={reference} onChange={(event) => setReference(event.target.value)} autoCapitalize="none" autoComplete="off" spellCheck={false} data-testid="field-reference" />
                    </Field>
                </details>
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

/** A request to hand over: its link (as text and as a code to scan) and its secret. */
export const Share = ({ user, request }: { user: string; request: Pick<Request, "symbol" | "amount" | "secret" | "expires_at"> }) => {
    const link = requestLink(window.location.origin, { from: user, symbol: request.symbol, amount: request.amount, secret: request.secret });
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
            <Copyable label="Secret" value={request.secret} testid="share-secret" />
        </div>
    );
};

/** A NEW REQUEST: ask someone to record a favor you showed them. The plugin makes the secret and keeps it on this device. */
export const RequestForm = ({ model, snapshot, onClose }: Omit<FormProps, "onDone">) => {
    const [amount, setAmount] = useState("");
    const [denomination, setDenomination] = useState(DEFAULT_SYMBOL);
    const [from, setFrom] = useState("");
    const [seconds, setSeconds] = useState(86400);
    const [made, setMade] = useState<Pick<Request, "symbol" | "amount" | "secret" | "expires_at"> | null>(null);
    const { busy, failure, setFailure, run } = useCommand();
    const name = accountTyped(from);
    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const wrong = check(
            () => checkSymbol(denomination),
            () => amount && units(amount),
            () => name && anAccount(name, snapshot.user)(),
        );
        if (wrong) return setFailure(wrong);
        const answer = await run(() => model.createRequest(denomination, amount || "0", seconds, name));
        if (answer) setMade({ symbol: denomination, amount: amount || "0", secret: answer.secret, expires_at: answer.expires_at });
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
                    <input value={from} onChange={(event) => setFrom(event.target.value)} placeholder="account name" autoCapitalize="none" autoComplete="off" spellCheck={false} data-testid="field-from" />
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
