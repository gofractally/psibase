import { type FormEvent, useId, useState } from "react";

import { useSession } from "@/hooks/use-session";
import { coinText, coinUnits, hexOfUnits, unitsOfHex } from "@/lib/coin-amount";
import { type Quote, type SendArgs, refusalOf, walletQuote, walletSend } from "@/lib/plugin";

import { Address, type Coin, coinLabel } from "@/components/ui";

/**
 * SEND: a coin, who to, and how much. TWO PRESSES. "Review" asks the
 * plugin what this send would cost now (`wallet_quote`: it asks an
 * Ethereum node, signs nothing) and the fee is shown; "Send" then sends
 * exactly what was reviewed (`wallet_send`: the vault signs it). Anything
 * typed after a review drops it. The address goes on as it was typed (the
 * plugin reads it) and the amount as the whole number of the coin's
 * smallest part; every refusal is in the plugin's words, but that of
 * something typed that is not a number of this coin.
 */
export const Send = ({
    account,
    from,
    coins,
    held,
    onClose,
}: {
    account: string;
    /** The address sending (40 hex digits). */
    from: string;
    /** The coins of the list: ETH first. */
    coins: readonly Coin[];
    /** What the address holds of a coin, as the last read said; undefined: not read. */
    held: (contract: string) => bigint | undefined;
    onClose: () => void;
}) => {
    const { plugin } = useSession();
    const id = useId();
    const [contract, setContract] = useState(coins[0]?.contract ?? "");
    const [to, setTo] = useState("");
    const [amount, setAmount] = useState("");
    const [reviewed, setReviewed] = useState<{ send: SendArgs; quote: Quote }>();
    const [asked, setAsked] = useState<{ busy: boolean; refusal?: string }>({ busy: false });
    const coin = coins.find((one) => one.contract === contract) ?? coins[0];
    if (!coin) return null;
    const has = held(coin.contract);
    // (What was reviewed is for what was typed then.)
    const typedAgain = () => {
        setReviewed(undefined);
        setAsked((now) => ({ busy: now.busy }));
    };
    const review = (event: FormEvent) => {
        event.preventDefault();
        const typed = coinUnits(amount, coin.decimals);
        if (typed.units === undefined) return setAsked({ busy: false, refusal: typed.refusal });
        const send = { from, coin: coin.contract, to, amount: hexOfUnits(typed.units) };
        setAsked({ busy: true });
        walletQuote(plugin, account, send).then(
            (quote) => {
                setReviewed({ send, quote });
                setAsked({ busy: false });
            },
            (error) => setAsked({ busy: false, refusal: refusalOf(error) }),
        );
    };
    const send = () => {
        if (!reviewed) return;
        setAsked({ busy: true });
        walletSend(plugin, account, reviewed.send).then(onClose, (error) => setAsked({ busy: false, refusal: refusalOf(error) }));
    };
    return (
        <form className="sheet" onSubmit={review} aria-labelledby={`${id}-title`} data-testid="send">
            <h3 id={`${id}-title`}>Send</h3>
            <label htmlFor={`${id}-coin`}>Coin</label>
            <select
                id={`${id}-coin`}
                value={coin.contract}
                onChange={(event) => {
                    setContract(event.target.value);
                    typedAgain();
                }}
                data-testid="send-coin"
            >
                {coins.map((one) => (
                    <option key={one.contract} value={one.contract}>
                        {coinLabel(one)}
                    </option>
                ))}
            </select>
            {coin.contract !== "" && (
                <small className="quiet" data-testid="send-contract">
                    The coin at <Address digits={coin.contract} />
                </small>
            )}
            <div className="kv">
                <span>You hold</span>
                <b data-testid="send-held">{has === undefined ? "…" : `${coinText(has, coin.decimals)} ${coinLabel(coin)}`}</b>
            </div>
            <label htmlFor={`${id}-to`}>To</label>
            <input
                id={`${id}-to`}
                autoComplete="off"
                spellCheck={false}
                placeholder="0x…"
                value={to}
                onChange={(event) => {
                    setTo(event.target.value);
                    typedAgain();
                }}
                data-testid="send-to"
            />
            <label htmlFor={`${id}-amount`}>Amount</label>
            <input
                id={`${id}-amount`}
                inputMode="decimal"
                autoComplete="off"
                placeholder="0.00"
                value={amount}
                onChange={(event) => {
                    setAmount(event.target.value);
                    typedAgain();
                }}
                data-testid="send-amount"
            />
            {reviewed && (
                <div data-testid="send-quote">
                    <div className="kv">
                        <span>Ethereum&apos;s fee</span>
                        <b data-testid="send-fee">about {coinText(unitsOfHex(reviewed.quote.fee), 18)} ETH</b>
                    </div>
                    <div className="kv">
                        <span>At most</span>
                        <b data-testid="send-fee-most">{coinText(unitsOfHex(reviewed.quote.fee_most), 18)} ETH</b>
                    </div>
                    <div className="kv">
                        <span>As said by</span>
                        <b data-testid="send-server">{reviewed.quote.server}</b>
                    </div>
                </div>
            )}
            {asked.refusal && (
                <p className="note bad" role="alert" data-testid="send-refused">
                    {asked.refusal}
                </p>
            )}
            <div className="bar">
                {reviewed ? (
                    <button type="button" className="b" disabled={asked.busy} onClick={send} data-testid="send-go">
                        Send
                    </button>
                ) : (
                    <button type="submit" className="b" disabled={asked.busy} data-testid="send-review">
                        Review
                    </button>
                )}
                <button type="button" className="b q" onClick={onClose}>
                    {asked.busy ? "Close" : "Cancel"}
                </button>
            </div>
        </form>
    );
};
