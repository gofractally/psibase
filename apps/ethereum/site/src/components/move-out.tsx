import { type FormEvent, useId, useState } from "react";

import { bridgeUnits, coinText } from "@/lib/coin-amount";

import type { BridgeCoin } from "./ui";

/** A coin of the bridge's with what a withdrawal of it costs, in its own units, as the plugin says it. */
export type OutCoin = BridgeCoin & { withdrawalFee: bigint };

/**
 * Move out: a coin of the bridge's, an Ethereum address and an amount.
 * What it costs (the coin's own fee, as the plugin says it) and what will
 * be taken are shown before the press. The press hands on the coin's
 * token, exactly what was typed as the address (the plugin reads it, and
 * refuses what is not one in its own words) and the amount in the coin's
 * units.
 */
export const MoveOut = ({
    coins,
    signers,
    busy,
    refusal,
    onAsk,
    onClose,
}: {
    coins: readonly OutCoin[];
    /** How many signers the vault has. */
    signers: number;
    /** The plugin has been asked, and has not answered yet. */
    busy: boolean;
    /** Why the plugin did not do it, in its words. */
    refusal: string | undefined;
    onAsk: (token: number, address: string, units: bigint) => void;
    onClose: () => void;
}) => {
    const id = useId();
    const [token, setToken] = useState(coins[0]?.token);
    const coin = coins.find((one) => one.token === token) ?? coins[0];
    const [to, setTo] = useState("");
    const [amount, setAmount] = useState("");
    // (What was typed is not an amount of this coin: said at the press.)
    const [typedRefusal, setTypedRefusal] = useState<string>();
    const typed = coin ? bridgeUnits(amount, coin.places) : undefined;
    const ask = (event: FormEvent) => {
        event.preventDefault();
        if (!coin || !typed) return;
        setTypedRefusal(typed.refusal);
        if (typed.units !== undefined) onAsk(coin.token, to, typed.units);
    };
    const said = typedRefusal ?? refusal;
    return (
        <form className="sheet" onSubmit={ask} aria-labelledby={`${id}-title`} data-testid="move-out">
            <h3 id={`${id}-title`}>Move out</h3>
            <label htmlFor={`${id}-coin`}>Token</label>
            <select
                id={`${id}-coin`}
                value={coin?.token}
                onChange={(event) => {
                    setToken(Number(event.target.value));
                    setTypedRefusal(undefined);
                }}
                data-testid="out-coin"
            >
                {coins.map((one) => (
                    <option key={one.token} value={one.token}>
                        {one.label}
                    </option>
                ))}
            </select>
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
            {coin && (
                <>
                    <div className="kv">
                        <span>Fee</span>
                        <b data-testid="out-fee">
                            {coinText(coin.withdrawalFee, coin.places)} {coin.label}
                        </b>
                    </div>
                    <div className="kv">
                        <span>Taken from what is held for you</span>
                        <b data-testid="out-taken">{typed?.units === undefined ? "…" : `${coinText(typed.units + coin.withdrawalFee, coin.places)} ${coin.label}`}</b>
                    </div>
                </>
            )}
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
