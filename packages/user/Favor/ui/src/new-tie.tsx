// Extending good will to somebody who is not on the screen: their account typed, the unit picked, the amount by
// the one rule (draw.ts `typed`), and the two other things a tie says of your side, as the sheet for a tie that is
// on the screen has them (screens.tsx `GoodWillSheet`).
//
// Nothing here asks anything of the plugin: what the person asked leaves through `onExtend`, which the page's part
// hands to the plugin's `extend`.
import { type FormEvent, useState } from "react";

import { typed, written } from "./draw";
import { type Tie, type Unit, amountOf, noTie, percentOf } from "./picture";
import { WHO_WORDS, quietProps } from "./quiet";
import { type Extend, type Names, type OnExtend, Info, goodWillTyped, nameOf } from "./screens";
import { Field, Sheet, Switch } from "./ui";
import { NO_UNIT, OPENS_ON, UnitPicker } from "./units";
import { named, whoTyped } from "./who";
import { why } from "./words";

/**
 * What was typed in the sheet, as the plugin's `extend` takes it; or the first thing wrong with it, in words.
 * `known`: your tie with that account in that unit, where there is one on the screen. Nothing is extended there
 * now: an amount of 0 would set nothing, and is refused; something is: 0 ends it.
 */
export function newTieTyped(sheet: { account: string; unit: Unit | null; amount: string; kept: string; passing: boolean }, known: Tie | null, you?: string): Extend | { wrong: string } {
    const to = whoTyped(sheet.account, you);
    if ("wrong" in to) return to;
    if (!sheet.unit) return { wrong: NO_UNIT };
    const read = goodWillTyped(sheet.amount, sheet.kept, sheet.passing, sheet.unit);
    if ("wrong" in read) return read;
    if (read.amount === 0n && !(known && known.youExtend > 0n)) return { wrong: "Enter an amount greater than zero." };
    // (Where favors do not pass through, what would be kept of one stays what the tie has.)
    return { peer: to.account, unit: sheet.unit.code, amount: read.amount, feePpm: sheet.passing ? read.feePpm : (known?.yourFeePpm ?? 0), forwarding: sheet.passing };
}

export type NewTieProps = {
    /** The built-in units, by code: the plugin's `units`. */
    units: ReadonlyMap<number, Unit>;
    /** Your ties: their units are offered first, and a tie the typed account already has is said. */
    ties?: Tie[];
    names?: Names;
    /** The account that is signed in: refused as the other person before anything is asked. */
    you?: string;
    /** The code of the unit the sheet opens on. */
    opensOn?: number;
    onExtend: OnExtend;
    onClose: () => void;
};

/**
 * A NEW TIE: extend good will to somebody by their account. A new tie passes favors on and keeps nothing until
 * the person says otherwise. Where the account typed already has a tie with you in the unit and you extend them
 * something there, the sheet says how much: what is sent SETS it.
 */
export function NewTieSheet({ units, ties = [], names, you, opensOn = OPENS_ON, onExtend, onClose }: NewTieProps) {
    const [account, setAccount] = useState("");
    const [code, setCode] = useState<number | null>(units.has(opensOn) ? opensOn : null);
    const [amount, setAmount] = useState("");
    const [kept, setKept] = useState<string | null>(null);
    const [passing, setPassing] = useState<boolean | null>(null);
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState("");
    const unit = code === null ? null : (units.get(code) ?? null);
    const peer = named(account);
    const known = (peer !== null && unit && ties.find((tie) => tie.peer === peer && tie.unit === unit.code)) || null;
    // Your side as it is, where you have set one; a side not yet set passes favors on and keeps nothing.
    const yours = known && known.youExtend > 0n ? known : noTie(peer ?? "", unit?.code ?? 0);
    const keptNow = kept ?? percentOf(yours.yourFeePpm);
    const passingNow = passing ?? yours.yourForwarding;
    const who = peer === null ? "them" : nameOf(names, peer);
    const ends = !!unit && yours.youExtend > 0n && typed(amount, unit.places) === 0n;
    const verb = ends ? "End good will" : yours.youExtend > 0n ? "Change good will" : "Extend good will";
    /** What was said of what was typed before is over once something else is typed. */
    const typedIn =
        <T,>(set: (value: T) => void) =>
        (value: T) => {
            setFailure("");
            set(value);
        };
    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const read = newTieTyped({ account, unit, amount, kept: keptNow, passing: passingNow }, known, you);
        if ("wrong" in read) return setFailure(read.wrong);
        setBusy(true);
        setFailure("");
        try {
            await onExtend(read);
            onClose();
        } catch (error) {
            setFailure(why(error));
            setBusy(false);
        }
    };
    return (
        <Sheet title="Extend good will" onClose={onClose} busy={busy} testid="sheet-new-tie">
            <form onSubmit={submit}>
                <Field label="To whom">
                    <input value={account} onChange={(event) => typedIn(setAccount)(event.target.value)} data-testid="field-account" {...quietProps(WHO_WORDS)} />
                </Field>
                <UnitPicker units={units} ties={ties} value={code} onPick={(picked) => typedIn(setCode)(picked.code)} />
                <Field
                    label={unit ? `Good will you extend, in ${unit.letters}` : "Good will you extend"}
                    hint={unit && yours.youExtend > 0n ? `You extend ${who} ${amountOf(yours.youExtend, unit)} now. This sets it; 0 ends it.` : undefined}
                >
                    <input
                        value={amount}
                        onChange={(event) => typedIn(setAmount)(event.target.value.trim())}
                        inputMode={unit && unit.places === 0 ? "numeric" : "decimal"}
                        autoComplete="off"
                        placeholder={unit ? written(200n * 10n ** BigInt(unit.places), unit.places) : ""}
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
                <button type="submit" className="btn primary wide" disabled={busy} data-testid="new-tie-submit">
                    {busy ? "Sending…" : verb}
                </button>
            </form>
        </Sheet>
    );
}
