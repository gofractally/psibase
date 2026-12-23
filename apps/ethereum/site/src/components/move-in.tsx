import { type FormEvent, useId, useRef, useState } from "react";

import { useSession } from "@/hooks/use-session";
import { bridgeUnits } from "@/lib/coin-amount";
import { type EthCall, approveCall, depositAdd, depositCall, refusalOf } from "@/lib/plugin";
import { feeAhead, percentText } from "@/lib/words";

import { type BridgeCoin, CallToSend } from "./ui";

/**
 * Move in: a coin of the bridge's, an amount, and the calls the plugin
 * says deposit it for the signed-in account, for the person to send from
 * an Ethereum wallet of their own: ETH goes with the vault's deposit
 * itself; another coin is first allowed to the vault (the coin's own
 * `approve`), then deposited. THE PAGE SENDS NOTHING TO ETHEREUM.
 *
 * ONCE IT IS SENT, THE DEPOSIT'S TRANSACTION HASH is given here: the
 * plugin then follows that deposit (`deposit_add`: it reads Ethereum
 * once, and refuses what is no hash in its own words), and it shows among
 * the deposits on their way, to be brought over when Ethereum has made it
 * final.
 */
export const MoveIn = ({
    account,
    fees,
    coins,
    onClose,
}: {
    account: string;
    /** The share the bridge keeps, and one it has announced with when it begins (0: none). */
    fees: { feeBps: number; nextFeeBps: number; nextFeeAt: bigint };
    coins: readonly BridgeCoin[];
    onClose: () => void;
}) => {
    const { plugin } = useSession();
    const id = useId();
    const [token, setToken] = useState(coins[0]?.token);
    const coin = coins.find((one) => one.token === token) ?? coins[0];
    const [amount, setAmount] = useState("");
    const [said, setSaid] = useState<{ calls?: { step: string; call: EthCall }[]; refusal?: string; busy?: boolean }>({});
    // The hash of a deposit that was sent, as it is typed, and what became of following it.
    const [hash, setHash] = useState("");
    const [followed, setFollowed] = useState<{ busy?: boolean; refusal?: string; done?: boolean }>({});
    const follow = () => {
        setFollowed({ busy: true });
        depositAdd(plugin, account, hash).then(
            () => {
                setHash("");
                setFollowed({ done: true });
            },
            (error) => setFollowed({ refusal: refusalOf(error) }),
        );
    };
    // Which calls were asked for last: those of any other amount or coin are shown under nothing.
    const asking = useRef(0);
    const ask = (event: FormEvent) => {
        event.preventDefault();
        if (!coin) return;
        const typed = bridgeUnits(amount, coin.places);
        if (typed.units === undefined) return setSaid({ refusal: typed.refusal });
        const mine = ++asking.current;
        // (Another coin or amount since: these calls are of nothing on the screen.)
        const still = () => asking.current === mine;
        setSaid({ busy: true });
        const units = typed.units;
        const deposit = () => depositCall(plugin, account, coin.token, units);
        (coin.contract.length === 0
            ? deposit().then((call) => [{ step: "", call }])
            : approveCall(plugin, account, coin.token, units).then((allow) =>
                  still()
                      ? deposit().then((call) => [
                            { step: "1. Allow the vault", call: allow },
                            { step: "2. Deposit", call },
                        ])
                      : [],
              )
        ).then(
            (calls) => still() && setSaid({ calls }),
            (error) => still() && setSaid({ refusal: refusalOf(error) }),
        );
    };
    return (
        <form className="sheet" onSubmit={ask} aria-labelledby={`${id}-title`} data-testid="move-in">
            <h3 id={`${id}-title`}>Move in</h3>
            <label htmlFor={`${id}-coin`}>Token</label>
            <select
                id={`${id}-coin`}
                value={coin?.token}
                onChange={(event) => {
                    // (Another coin: what was shown is not its call any more, nor is one on its way.)
                    asking.current++;
                    setToken(Number(event.target.value));
                    setSaid({});
                }}
                data-testid="in-coin"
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
                    // (Another amount: what was shown is not its call any more, nor is one on its way.)
                    asking.current++;
                    setAmount(event.target.value);
                    setSaid({});
                }}
                data-testid="in-amount"
            />
            <div className="kv">
                <span>You get</span>
                <b data-testid="in-get">
                    {coin?.label}, one for one, less {percentText(fees.feeBps)}
                </b>
            </div>
            {feeAhead(fees) && (
                <p className="note" data-testid="in-fee-ahead">
                    {feeAhead(fees)}
                </p>
            )}
            {said.refusal && (
                <p className="note bad" role="alert" data-testid="in-refused">
                    {said.refusal}
                </p>
            )}
            {said.calls && (
                <>
                    {said.calls.map(({ step, call }) => (
                        <div key={step} data-testid="in-call">
                            {step && <h4 data-testid="in-step">{step}</h4>}
                            <CallToSend call={call} />
                        </div>
                    ))}
                    <p className="quiet" data-testid="in-next">
                        Nothing was sent. Send {said.calls.length > 1 ? "these, in this order," : "this"} from an Ethereum wallet of your own; then give the deposit&apos;s transaction hash below.
                    </p>
                </>
            )}
            <label htmlFor={`${id}-hash`}>Already sent? The deposit&apos;s transaction hash</label>
            <input
                id={`${id}-hash`}
                autoComplete="off"
                spellCheck={false}
                placeholder="0x…"
                value={hash}
                onChange={(event) => {
                    setHash(event.target.value);
                    setFollowed({});
                }}
                data-testid="in-hash"
            />
            {followed.refusal && (
                <p className="note bad" role="alert" data-testid="in-hash-refused">
                    {followed.refusal}
                </p>
            )}
            {followed.done && (
                <p className="quiet" role="status" data-testid="in-hash-followed">
                    It is among your deposits, below.
                </p>
            )}
            <div className="bar">
                <button type="submit" className="b" disabled={said.busy} data-testid="in-ask">
                    Show what to send
                </button>
                <button type="button" className="b q" disabled={followed.busy || hash.trim() === ""} onClick={follow} data-testid="in-follow">
                    Follow it
                </button>
                <button type="button" className="b q" onClick={onClose}>
                    Close
                </button>
            </div>
        </form>
    );
};
