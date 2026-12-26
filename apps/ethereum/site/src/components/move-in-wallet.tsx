import { type FormEvent, useId, useRef, useState } from "react";

import { useSession } from "@/hooks/use-session";
import { bridgeUnits, coinText, unitsOfHex } from "@/lib/coin-amount";
import { type MoveInReview, moveInQuote, moveInSend, refusalOf } from "@/lib/plugin";
import { timeText } from "@/lib/words";

import type { BridgeCoin } from "@/components/ui";

/**
 * MOVE IN, FROM THE WALLET: a coin of the bridge's and an amount, sent
 * into the bridge's vault from the address shown. TWO PRESSES. "Review"
 * asks the plugin what this would send and cost now (`movein_quote`: it
 * asks an Ethereum node, signs nothing) and EVERY ETHEREUM TRANSACTION IS
 * LISTED, in the plugin's words and in order, with the most its fee can
 * be, and the bridge's own fee. "Move in" then sends exactly that, once
 * (`movein_send`: the vault signs each). Anything typed after a review
 * drops it, and a review still on its way then is dropped too: its answer
 * is for what was typed before, and is never shown as the review of what
 * is typed now. What was sent shows among the deposits, to be brought
 * over when Ethereum has made it final.
 */
export const MoveInWallet = ({
    account,
    from,
    coins,
    onClose,
}: {
    account: string;
    /** The address sending (40 hex digits). */
    from: string;
    /** The bridge's coins. */
    coins: readonly BridgeCoin[];
    onClose: () => void;
}) => {
    const { plugin } = useSession();
    const id = useId();
    const [token, setToken] = useState(coins[0]?.token);
    const [amount, setAmount] = useState("");
    const [reviewed, setReviewed] = useState<{ token: number; units: bigint; review: MoveInReview }>();
    const [asked, setAsked] = useState<{ busy: false | "review" | "send"; refusal?: string }>({ busy: false });
    // Which review was asked for last: the answer to any other is for nothing on the screen.
    const asking = useRef(0);
    const coin = coins.find((one) => one.token === token) ?? coins[0];
    if (!coin) return null;
    // (What was reviewed is for what was typed then; so is a review on its way.)
    const typedAgain = () => {
        asking.current++;
        setReviewed(undefined);
        setAsked((now) => ({ busy: now.busy === "send" ? "send" : false }));
    };
    const review = (event: FormEvent) => {
        event.preventDefault();
        const typed = bridgeUnits(amount, coin.places);
        if (typed.units === undefined) return setAsked({ busy: false, refusal: typed.refusal });
        const units = typed.units;
        const mine = ++asking.current;
        setAsked({ busy: "review" });
        moveInQuote(plugin, account, from, coin.token, units).then(
            (said) => {
                if (asking.current !== mine) return;
                setReviewed({ token: coin.token, units, review: said });
                setAsked({ busy: false });
            },
            (error) => {
                if (asking.current !== mine) return;
                setAsked({ busy: false, refusal: refusalOf(error) });
            },
        );
    };
    const send = () => {
        if (!reviewed) return;
        setAsked({ busy: "send" });
        // (As a send: nothing is read because it was sent. Its row says when to come back.)
        moveInSend(plugin, account, from, reviewed.token, reviewed.units).then(onClose, (error) => {
            // (What was reviewed was taken by the press: it is reviewed again before another.)
            setReviewed(undefined);
            setAsked({ busy: false, refusal: refusalOf(error) });
        });
    };
    const units = (value: number | string) => coinText(BigInt(value), coin.places);
    return (
        <form className="sheet" onSubmit={review} aria-labelledby={`${id}-title`} data-testid="move-in-wallet">
            <h3 id={`${id}-title`}>Move in</h3>
            <label htmlFor={`${id}-coin`}>Token</label>
            <select
                id={`${id}-coin`}
                value={coin.token}
                onChange={(event) => {
                    setToken(Number(event.target.value));
                    typedAgain();
                }}
                data-testid="movein-coin"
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
                    typedAgain();
                }}
                data-testid="movein-amount"
            />
            {reviewed && (
                <div data-testid="movein-review">
                    <ol className="list" data-testid="movein-txs">
                        {reviewed.review.txs.map((tx) => (
                            <li key={`${tx.nonce}`} data-testid="movein-tx">
                                <span data-testid="movein-tx-text">{tx.text}</span>{" "}
                                <small data-testid="movein-tx-fee">fee at most {coinText(unitsOfHex(tx.fee_most), 18)} ETH</small>
                            </li>
                        ))}
                    </ol>
                    <div className="kv">
                        <span>Ethereum&apos;s fees, at most</span>
                        <b data-testid="movein-fee-most">{coinText(unitsOfHex(reviewed.review.fee_most), 18)} ETH</b>
                    </div>
                    <div className="kv">
                        <span>The bridge&apos;s fee</span>
                        <b data-testid="movein-bridge-fee">
                            {units(reviewed.review.bridge_fee)} {coin.label}
                        </b>
                    </div>
                    <div className="kv">
                        <span>Part of that fee goes to whoever brings it over</span>
                        <b data-testid="movein-publisher">
                            {units(reviewed.review.publisher_part)} {coin.label}
                        </b>
                    </div>
                    <div className="kv">
                        <span>You get</span>
                        <b data-testid="movein-credited">
                            {units(reviewed.review.credited)} {coin.label}
                        </b>
                    </div>
                    {BigInt(reviewed.review.next_fee_at) > 0n && (
                        <div className="kv">
                            <span data-testid="movein-next-from">If it is brought over from {timeText(BigInt(reviewed.review.next_fee_at))} on, you get</span>
                            <b data-testid="movein-next-credited">
                                {units(reviewed.review.next_credited)} {coin.label}
                            </b>
                        </div>
                    )}
                    <div className="kv">
                        <span>As said by</span>
                        <b data-testid="movein-server">{reviewed.review.server}</b>
                    </div>
                </div>
            )}
            {asked.refusal && (
                <p className="note bad" role="alert" data-testid="movein-refused">
                    {asked.refusal}
                </p>
            )}
            <div className="bar">
                {reviewed ? (
                    <button type="button" className="b" disabled={!!asked.busy} onClick={send} data-testid="movein-go">
                        Move in
                    </button>
                ) : (
                    <button type="submit" className="b" disabled={!!asked.busy} data-testid="movein-review-press">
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
