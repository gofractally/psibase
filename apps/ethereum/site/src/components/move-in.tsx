import { type FormEvent, useId, useState } from "react";

import { useSession } from "@/hooks/use-session";
import { unitsOf } from "@/lib/amount";
import { type EthCall, depositCall, refusalOf } from "@/lib/plugin";
import { TOKEN, percentText } from "@/lib/words";

import { CallToSend } from "./ui";

/**
 * Move in: an amount, and the call the plugin says deposits it for the
 * signed-in account, for the person to send from an Ethereum wallet of
 * their own. THE PAGE SENDS NOTHING TO ETHEREUM AND PROVES NOTHING.
 */
export const MoveIn = ({ account, feeBps, onClose }: { account: string; feeBps: number; onClose: () => void }) => {
    const { plugin } = useSession();
    const id = useId();
    const [amount, setAmount] = useState("");
    const [said, setSaid] = useState<{ call?: EthCall; refusal?: string; busy?: boolean }>({});
    const ask = (event: FormEvent) => {
        event.preventDefault();
        const typed = unitsOf(amount);
        if (typed.units === undefined) return setSaid({ refusal: typed.refusal });
        setSaid({ busy: true });
        depositCall(plugin, account, typed.units).then(
            (call) => setSaid({ call }),
            (error) => setSaid({ refusal: refusalOf(error) }),
        );
    };
    return (
        <form className="sheet" onSubmit={ask} aria-labelledby={`${id}-title`} data-testid="move-in">
            <h3 id={`${id}-title`}>Move in</h3>
            <label htmlFor={`${id}-amount`}>Amount</label>
            <input
                id={`${id}-amount`}
                inputMode="decimal"
                autoComplete="off"
                placeholder="0.00"
                value={amount}
                onChange={(event) => {
                    // (Another amount: what was shown is not its call any more.)
                    setAmount(event.target.value);
                    setSaid({});
                }}
                data-testid="in-amount"
            />
            <div className="kv">
                <span>You get</span>
                <b data-testid="in-get">
                    {TOKEN}, one for one, less {percentText(feeBps)}
                </b>
            </div>
            {said.refusal && (
                <p className="note bad" role="alert" data-testid="in-refused">
                    {said.refusal}
                </p>
            )}
            {said.call && (
                <>
                    <CallToSend call={said.call} />
                    <p className="quiet" data-testid="in-next">
                        Nothing was sent. Send this from an Ethereum wallet of your own; the deposit shows here once its proof is published on this network.
                    </p>
                </>
            )}
            <div className="bar">
                <button type="submit" className="b" disabled={said.busy} data-testid="in-ask">
                    Show what to send
                </button>
                <button type="button" className="b q" onClick={onClose}>
                    Close
                </button>
            </div>
        </form>
    );
};
