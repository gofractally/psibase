// The requests you made, drawn: the list, the sheet that makes one, and a request's secret shown in full.
//
// A request lets one favor you showed somebody be recorded by whoever holds its secret, once, until it runs out.
// WHETHER ONE HAS RUN OUT IS THE CHAIN'S TO SAY: "ran out" is said only where the chain's own time, as the
// plugin's answer gives it (`chainTime`), is past the request's last moment (picture.ts `ranOut`). No clock of
// the device is read anywhere here; a day is written from the seconds the picture gives, and from nothing else.
//
// Like the drawn screens (screens.tsx), nothing here asks anything of the plugin: what a person asked for leaves
// through the callbacks, which the page's part hands to the plugin's `create_request` and `revoke_request`.
import { type FormEvent, useState } from "react";

import { typed } from "./draw";
import { type Request, type Requests, type Tie, type Unit, amountOf, hexOf, ranOut, unitOf } from "./picture";
import { FOR_WHOM_WORDS, quietProps } from "./quiet";
import { amountTyped } from "./record";
import { type Names, Info, Refused, nameOf } from "./screens";
import { Field, Sheet } from "./ui";
import { NO_UNIT, OPENS_ON, UnitPicker } from "./units";
import { whoTyped } from "./who";
import { whenOf, why } from "./words";

/** What a request is, in one sentence (the terminal view's). */
export const WHAT_A_REQUEST_IS = "A request lets one favor you showed somebody be recorded by whoever holds its secret, once, until it runs out.";

// ---- the words of a row ------------------------------------------------------------------------------------------------

/** "30.00 USD", or "Any amount in USD" for a request that names none. */
export const askedOf = (request: Pick<Request, "amount">, unit: Pick<Unit, "letters" | "places">): string => (request.amount === 0n ? `Any amount in ${unit.letters}` : amountOf(request.amount, unit));

/** "for @bob", by the name Profiles gave where it gave one; "for anybody" where the request names nobody. */
export const forWhom = (request: Pick<Request, "from">, names?: Names): string => (request.from ? `for ${nameOf(names, request.from)}` : "for anybody");

/**
 * When a request runs out, as its row says it: "Ran out" ONLY where the chain's time is past it; otherwise WHEN it
 * runs out, and nothing of whether it has. The day is written from the request's own seconds.
 */
export const runsOut = (request: Pick<Request, "expiresAt">, chainTime: number): string => `${ranOut(request, chainTime) ? "Ran out" : "Runs out"} ${whenOf(request.expiresAt)}`;

/**
 * The rows in the order they are listed: those the chain's time has not passed first, the soonest to run out at
 * the top; then those that ran out, the latest first. (The picture gives them by name, which says nothing to a person.)
 */
export function listed(rows: readonly Request[], chainTime: number): Request[] {
    const byName = (a: Request, b: Request) => (hexOf(a.name) < hexOf(b.name) ? -1 : 1);
    const open = rows.filter((request) => !ranOut(request, chainTime)).sort((a, b) => a.expiresAt - b.expiresAt || byName(a, b));
    const over = rows.filter((request) => ranOut(request, chainTime)).sort((a, b) => b.expiresAt - a.expiresAt || byName(a, b));
    return [...open, ...over];
}

// ---- a request's secret ------------------------------------------------------------------------------------------------

/**
 * A REQUEST'S SECRET, IN FULL: its 64 hex digits, a button that copies them, and for whom it is. Where the
 * browser lets this page copy nothing, the button says to select it: a press on the digits selects them all.
 */
export function SecretShown({ secret }: { secret: ArrayLike<number> }) {
    const [said, setSaid] = useState("");
    const digits = hexOf(secret);
    const copy = async () => {
        try {
            await navigator.clipboard.writeText(digits);
            setSaid("Copied");
        } catch {
            setSaid("Select it and copy");
        }
    };
    return (
        <div className="fs-secret" data-testid="secret">
            <p className="quiet">Give this secret to the person it is for.</p>
            <div className="fs-secret-line">
                <code className="fs-secret-text" data-testid="secret-text">
                    {digits}
                </code>
                <button type="button" className="btn" onClick={copy} aria-live="polite" data-testid="secret-copy">
                    {said || "Copy"}
                </button>
            </div>
        </div>
    );
}

// ---- the list ------------------------------------------------------------------------------------------------------------

export type RequestsProps = {
    units: ReadonlyMap<number, Unit>;
    /** Your requests, as the plugin's `requests` gives them. */
    requests: Requests;
    names?: Names;
    /** Withdraw was pressed and confirmed: the plugin's `revoke_request`, by the request's name (32 bytes). */
    onWithdraw: (name: Uint8Array) => Promise<unknown>;
};

/**
 * THE REQUESTS YOU MADE. Each row: how much (or any amount), for whom, and when it runs out. A row whose secret
 * this device keeps can show it again. Withdraw asks once, and then hands the request's name over. A request made
 * here that the chain has not yet said waits, says so, and cannot be withdrawn until it has.
 */
export function RequestsDrawn({ units, requests, names, onWithdraw }: RequestsProps) {
    const [failure, setFailure] = useState("");
    // By a row's name, as hex: whose secret is shown, which is asked about, which is being withdrawn.
    const [shown, setShown] = useState("");
    const [asking, setAsking] = useState("");
    const [going, setGoing] = useState("");
    const withdraw = async (request: Request) => {
        setAsking("");
        setFailure("");
        setGoing(hexOf(request.name));
        try {
            await onWithdraw(request.name);
        } catch (error) {
            setFailure(why(error));
        } finally {
            setGoing("");
        }
    };
    return (
        <div className="fs-requests" data-testid="requests-drawn" data-chain-time={requests.chainTime}>
            <div className="fs-head fs-how">
                <span className="dim">What a request is</span>
                <Info label="What a request is">
                    {WHAT_A_REQUEST_IS} One that ran out stays here until you withdraw it. A secret can be shown again only on the device that made the request.
                    {requests.chainTime > 0 && ` Whether one ran out is by the chain's time: ${whenOf(requests.chainTime)} when this was read.`}
                </Info>
            </div>
            <Refused text={failure} />
            <ul className="card entries">
                {listed(requests.rows, requests.chainTime).map((request) => {
                    const name = hexOf(request.name);
                    const unit = unitOf(units, request.unit);
                    const over = ranOut(request, requests.chainTime);
                    return (
                        <li className="entry request" key={name} data-testid="request-row" data-name={name} data-wait={request.pending ? "1" : "0"} data-ran-out={over ? "1" : "0"}>
                            <div>
                                <span className={over ? "entry-title dim" : "entry-title"} data-testid="request-asked">
                                    {askedOf(request, unit)}
                                </span>
                                <small data-testid="request-for">{forWhom(request, names)}</small>
                                <small data-testid="request-runs-out">{runsOut(request, requests.chainTime)}</small>
                                {request.pending && <small data-testid="waiting">Waiting for the chain</small>}
                            </div>
                            <span className="actions">
                                {request.secret.length > 0 && (
                                    <button type="button" className="btn" aria-expanded={shown === name} onClick={() => setShown(shown === name ? "" : name)} data-testid="request-secret">
                                        {shown === name ? "Hide secret" : "Show secret"}
                                    </button>
                                )}
                                <button
                                    type="button"
                                    className="btn plain"
                                    aria-expanded={asking === name}
                                    disabled={request.pending || going === name}
                                    onClick={() => setAsking(asking === name ? "" : name)}
                                    data-testid="request-withdraw"
                                >
                                    {going === name ? "Withdrawing…" : "Withdraw"}
                                </button>
                            </span>
                            {asking === name && !request.pending && (
                                <div className="fs-confirm" role="group" aria-label="Withdraw this request?" data-testid="withdraw-ask">
                                    <span aria-live="polite">Withdraw it? It cannot be used any more.</span>
                                    <span className="actions">
                                        <button type="button" className="btn primary" onClick={() => void withdraw(request)} data-testid="withdraw-yes">
                                            Withdraw
                                        </button>
                                        <button type="button" className="btn" onClick={() => setAsking("")} data-testid="withdraw-no">
                                            Keep it
                                        </button>
                                    </span>
                                </div>
                            )}
                            {shown === name && request.secret.length > 0 && <SecretShown secret={request.secret} />}
                        </li>
                    );
                })}
            </ul>
            {requests.more && (
                <p className="quiet" data-testid="requests-more">
                    You made more requests than are shown here.
                </p>
            )}
        </div>
    );
}

// ---- making one ----------------------------------------------------------------------------------------------------------

/** A day, in seconds; and the most days a request is good for (the plugin's limit). */
export const DAY = 86400;
export const MOST_DAYS = 30;

/** What was typed as how long a request is good for: 1 to 30 WHOLE days, as seconds; `null`: not that. */
export function daysTyped(text: string): number | null {
    const digits = /^[0-9]{1,2}$/.exec(text.trim());
    const days = digits ? Number(digits[0]) : 0;
    return days >= 1 && days <= MOST_DAYS ? days * DAY : null;
}

/** What the plugin's `create_request` takes: the unit's code, the amount in its smallest steps (0: any amount), how long, and for whom ("": anybody). */
export type Create = { unit: number; amount: bigint; validSeconds: number; from: string };

/**
 * What was typed in the sheet, as the plugin's `create_request` takes it; or the first thing wrong with it, in
 * words. No amount typed: any amount. Nobody typed: for anybody. An amount of 0 is refused, so that nobody means
 * "nothing" and makes a request for any amount.
 */
export function requestTyped(sheet: { unit: Unit | null; amount: string; from: string; days: string }, you?: string): Create | { wrong: string } {
    if (!sheet.unit) return { wrong: NO_UNIT };
    let amount = 0n;
    if (sheet.amount.trim() !== "") {
        if (typed(sheet.amount, sheet.unit.places) === 0n) return { wrong: "Enter an amount greater than zero, or leave it empty for any amount." };
        const read = amountTyped(sheet.amount, sheet.unit);
        if ("wrong" in read) return read;
        amount = read.amount;
    }
    let from = "";
    if (sheet.from.trim() !== "") {
        const who = whoTyped(sheet.from, you);
        if ("wrong" in who) return who;
        from = who.account;
    }
    const validSeconds = daysTyped(sheet.days);
    if (validSeconds === null) return { wrong: `A request is good for 1 to ${MOST_DAYS} whole days.` };
    return { unit: sheet.unit.code, amount, validSeconds, from };
}

export type RequestSheetProps = {
    /** The built-in units, by code: the plugin's `units`. */
    units: ReadonlyMap<number, Unit>;
    /** Your ties: their units are offered first. */
    ties?: readonly Pick<Tie, "unit">[];
    /** The account that is signed in: a request is for somebody else. */
    you?: string;
    /** The code of the unit the sheet opens on. */
    opensOn?: number;
    /** Makes it (the plugin's `create_request`), and answers with its secret: 32 bytes. It fails with the plugin's own sentence. */
    onCreate: (asked: Create) => Promise<{ secret: ArrayLike<number> }>;
    onClose: () => void;
};

/**
 * MAKE A REQUEST: how much or any amount, in what unit, for anybody or one account, good for 1 to 30 whole days.
 * Once it is made the sheet shows its secret, ONCE and in full, to be copied and given to the person it is for;
 * the list can show it again while this device keeps it.
 */
export function RequestSheet({ units, ties, you, opensOn = OPENS_ON, onCreate, onClose }: RequestSheetProps) {
    const [code, setCode] = useState<number | null>(units.has(opensOn) ? opensOn : null);
    const [amount, setAmount] = useState("");
    const [from, setFrom] = useState("");
    const [days, setDays] = useState("7");
    const [made, setMade] = useState<ArrayLike<number> | null>(null);
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState("");
    const unit = code === null ? null : (units.get(code) ?? null);
    /** What was said of what was typed before is over once something else is typed. */
    const typedIn =
        <T,>(set: (value: T) => void) =>
        (value: T) => {
            setFailure("");
            set(value);
        };
    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const read = requestTyped({ unit, amount, from, days }, you);
        if ("wrong" in read) return setFailure(read.wrong);
        setBusy(true);
        setFailure("");
        try {
            setMade((await onCreate(read)).secret);
        } catch (error) {
            setFailure(why(error));
        } finally {
            setBusy(false);
        }
    };
    if (made)
        return (
            <Sheet title="Request made" onClose={onClose} testid="sheet-request">
                <SecretShown secret={made} />
                <button type="button" className="btn primary wide" onClick={onClose} data-testid="request-done">
                    Done
                </button>
            </Sheet>
        );
    return (
        <Sheet title="Make a request" onClose={onClose} busy={busy} testid="sheet-request">
            <form onSubmit={submit}>
                <div className="fs-head fs-lead">
                    <span className="dim">What a request is</span>
                    <Info label="What a request is">{WHAT_A_REQUEST_IS}</Info>
                </div>
                <Field label={unit ? `How much, in ${unit.letters}` : "How much"} hint="Leave empty for any amount.">
                    <input
                        value={amount}
                        onChange={(event) => typedIn(setAmount)(event.target.value.trim())}
                        inputMode={unit && unit.places === 0 ? "numeric" : "decimal"}
                        autoComplete="off"
                        placeholder="Any amount"
                        data-testid="field-amount"
                    />
                </Field>
                <UnitPicker units={units} ties={ties} value={code} onPick={(picked) => typedIn(setCode)(picked.code)} />
                <Field label="For whom" hint="Leave empty for anybody who holds its secret.">
                    <input value={from} onChange={(event) => typedIn(setFrom)(event.target.value)} data-testid="field-from" {...quietProps(FOR_WHOM_WORDS)} />
                </Field>
                <Field label="Good for (days)" hint={`1 to ${MOST_DAYS}.`}>
                    <input value={days} onChange={(event) => typedIn(setDays)(event.target.value.trim())} inputMode="numeric" autoComplete="off" data-testid="field-days" />
                </Field>
                {failure && (
                    <p className="problem" role="alert" data-testid="problem">
                        {failure}
                    </p>
                )}
                <button type="submit" className="btn primary wide" disabled={busy} data-testid="request-submit">
                    {busy ? "Sending…" : "Make request"}
                </button>
            </form>
        </Sheet>
    );
}
