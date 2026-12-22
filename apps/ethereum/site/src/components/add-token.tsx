import { type FormEvent, useId, useState } from "react";

import { useSession } from "@/hooks/use-session";
import { type TokenSaid, refusalOf, walletAddToken, walletToken } from "@/lib/plugin";
import { quoted } from "@/lib/words";

import { Address } from "@/components/ui";

/**
 * ADD A TOKEN: a contract's address, then WHAT THE CONTRACT SAYS OF
 * ITSELF, shown before anything is added, then the press that adds it.
 * The first press has the plugin ask the contract (`wallet_token`); the
 * second puts that contract on the list (`wallet_add_token`). What it
 * says is a stranger's word: it is shown in quotes, beside the address.
 */
export const AddToken = ({ account, onAdded, onClose }: { account: string; onAdded: () => void; onClose: () => void }) => {
    const { plugin } = useSession();
    const id = useId();
    const [contract, setContract] = useState("");
    const [said, setSaid] = useState<TokenSaid>();
    const [asked, setAsked] = useState<{ busy: boolean; refusal?: string }>({ busy: false });
    const ask = (event: FormEvent) => {
        event.preventDefault();
        setAsked({ busy: true });
        walletToken(plugin, account, contract).then(
            (token) => {
                setSaid(token);
                setAsked({ busy: false });
            },
            (error) => setAsked({ busy: false, refusal: refusalOf(error) }),
        );
    };
    const add = () => {
        if (!said) return;
        setAsked({ busy: true });
        walletAddToken(plugin, account, said.contract).then(
            () => {
                onAdded();
                onClose();
            },
            (error) => setAsked({ busy: false, refusal: refusalOf(error) }),
        );
    };
    return (
        <form className="sheet" onSubmit={ask} aria-labelledby={`${id}-title`} data-testid="add-token">
            <h3 id={`${id}-title`}>Add a token</h3>
            <label htmlFor={`${id}-contract`}>Its contract on Ethereum</label>
            <input
                id={`${id}-contract`}
                autoComplete="off"
                spellCheck={false}
                placeholder="0x…"
                value={contract}
                onChange={(event) => {
                    setContract(event.target.value);
                    setSaid(undefined);
                    setAsked((now) => ({ busy: now.busy }));
                }}
                data-testid="token-contract"
            />
            {said && (
                <div data-testid="token-said">
                    <div className="kv">
                        <span>The contract</span>
                        <b>
                            <Address digits={said.contract} />
                        </b>
                    </div>
                    <div className="kv">
                        <span>Calls itself</span>
                        <b data-testid="token-symbol">{quoted(said.symbol)}</b>
                    </div>
                    <div className="kv">
                        <span>Says its name is</span>
                        <b data-testid="token-name">{quoted(said.name)}</b>
                    </div>
                    <div className="kv">
                        <span>Says its decimals are</span>
                        <b data-testid="token-decimals">{said.decimals === null ? "none: an amount of it is a whole number" : said.decimals}</b>
                    </div>
                    <p className="quiet">Any contract can call itself anything. The address is what the coin is.</p>
                </div>
            )}
            {asked.refusal && (
                <p className="note bad" role="alert" data-testid="token-refused">
                    {asked.refusal}
                </p>
            )}
            <div className="bar">
                {said ? (
                    <button type="button" className="b" disabled={asked.busy} onClick={add} data-testid="token-add">
                        Add
                    </button>
                ) : (
                    <button type="submit" className="b" disabled={asked.busy} data-testid="token-ask">
                        Ask the contract
                    </button>
                )}
                <button type="button" className="b q" onClick={onClose}>
                    {asked.busy ? "Close" : "Cancel"}
                </button>
            </div>
        </form>
    );
};
