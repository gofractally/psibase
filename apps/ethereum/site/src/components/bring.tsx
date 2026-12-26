import { type FormEvent, useId, useRef, useState } from "react";

import { useSession } from "@/hooks/use-session";
import { type EthCall, refusalOf, registerCall } from "@/lib/plugin";
import { APP } from "@/lib/words";

import { CallToSend } from "./ui";

/**
 * BRING ANOTHER TOKEN: a coin's contract on Ethereum, as the person types
 * it, and the call the plugin says registers it with the vault, for the
 * person to send from an Ethereum wallet of their own. Anyone may bring
 * any coin; what is not a contract's address, and a coin the bridge has
 * already, the plugin refuses in its words. THE PAGE SENDS NOTHING.
 */
export const Bring = ({ account, onClose }: { account: string; onClose: () => void }) => {
    const { plugin } = useSession();
    const id = useId();
    const [contract, setContract] = useState("");
    const [said, setSaid] = useState<{ call?: EthCall; refusal?: string; busy?: boolean }>({});
    // Which address was asked last: the call of any other is shown under nothing on the screen.
    const asking = useRef(0);
    const ask = (event: FormEvent) => {
        event.preventDefault();
        const mine = ++asking.current;
        setSaid({ busy: true });
        registerCall(plugin, account, contract).then(
            (call) => asking.current === mine && setSaid({ call }),
            (error) => asking.current === mine && setSaid({ refusal: refusalOf(error) }),
        );
    };
    return (
        <form className="sheet" onSubmit={ask} aria-labelledby={`${id}-title`} data-testid="bring">
            <h3 id={`${id}-title`}>Bring another token</h3>
            <label htmlFor={`${id}-contract`}>Its contract on Ethereum</label>
            <input
                id={`${id}-contract`}
                autoComplete="off"
                spellCheck={false}
                placeholder="0x…"
                value={contract}
                onChange={(event) => {
                    // (Another address: what was shown is not its call any more, nor is one on its way.)
                    asking.current++;
                    setContract(event.target.value);
                    setSaid({});
                }}
                data-testid="bring-contract"
            />
            <div className="kv">
                <span>Shown here as</span>
                <b data-testid="bring-shown">{APP}.#N, until the bridge names it</b>
            </div>
            {said.refusal && (
                <p className="note bad" role="alert" data-testid="bring-refused">
                    {said.refusal}
                </p>
            )}
            {said.call && (
                <>
                    <CallToSend call={said.call} />
                    <p className="quiet" data-testid="bring-next">
                        Nothing was sent. Send this from an Ethereum wallet of your own; the token shows here once its registration&apos;s proof is published on this network.
                    </p>
                </>
            )}
            <div className="bar">
                <button type="submit" className="b" disabled={said.busy} data-testid="bring-ask">
                    Show what to send
                </button>
                <button type="button" className="b q" onClick={onClose}>
                    Close
                </button>
            </div>
        </form>
    );
};
