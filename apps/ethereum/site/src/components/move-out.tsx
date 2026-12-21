import { type FormEvent, useId, useState } from "react";

import { amountText, unitsOf } from "@/lib/amount";
import { TOKEN } from "@/lib/words";

/**
 * Move out: an Ethereum address and an amount. What it costs and what will
 * be taken are shown before the press. The press hands on exactly what was
 * typed as the address (the plugin reads it, and refuses what is not one in
 * its own words) and the amount in units.
 */
export const MoveOut = ({
    fee,
    signers,
    busy,
    refusal,
    onAsk,
    onClose,
}: {
    /** What a withdrawal costs, in units (`bridge.withdrawalFee`). */
    fee: bigint;
    /** How many signers the vault has. */
    signers: number;
    /** The plugin has been asked, and has not answered yet. */
    busy: boolean;
    /** Why the plugin did not do it, in its words. */
    refusal: string | undefined;
    onAsk: (address: string, units: bigint) => void;
    onClose: () => void;
}) => {
    const id = useId();
    const [to, setTo] = useState("");
    const [amount, setAmount] = useState("");
    // (What was typed is not an amount: said at the press, in the words of the plugin's own rule.)
    const [typedRefusal, setTypedRefusal] = useState<string>();
    const typed = unitsOf(amount);
    const ask = (event: FormEvent) => {
        event.preventDefault();
        setTypedRefusal(typed.refusal);
        if (typed.units !== undefined) onAsk(to, typed.units);
    };
    const said = typedRefusal ?? refusal;
    return (
        <form className="sheet" onSubmit={ask} aria-labelledby={`${id}-title`} data-testid="move-out">
            <h3 id={`${id}-title`}>Move out</h3>
            <label htmlFor={`${id}-amount`}>Amount</label>
            <input
                id={`${id}-amount`}
                inputMode="decimal"
                autoComplete="off"
                placeholder="0.00"
                value={amount}
                onChange={(event) => {
                    setAmount(event.target.value);
                    setTypedRefusal(undefined);
                }}
                data-testid="out-amount"
            />
            <label htmlFor={`${id}-to`}>To, on Ethereum</label>
            <input id={`${id}-to`} autoComplete="off" spellCheck={false} placeholder="0x…" value={to} onChange={(event) => setTo(event.target.value)} data-testid="out-to" />
            <div className="kv">
                <span>Fee</span>
                <b data-testid="out-fee">
                    {amountText(fee)} {TOKEN}
                </b>
            </div>
            <div className="kv">
                <span>Taken from what is held for you</span>
                <b data-testid="out-taken">{typed.units === undefined ? "…" : `${amountText(typed.units + fee)} ${TOKEN}`}</b>
            </div>
            <div className="kv">
                <span>Paid when</span>
                <b>2 of {signers} signers have signed</b>
            </div>
            {said && (
                <p className="note bad" role="alert" data-testid="out-refused">
                    {said}
                </p>
            )}
            <div className="bar">
                <button type="submit" className="b" disabled={busy} data-testid="out-ask">
                    Move out
                </button>
                <button type="button" className="b q" onClick={onClose}>
                    {busy ? "Close" : "Cancel"}
                </button>
            </div>
        </form>
    );
};
