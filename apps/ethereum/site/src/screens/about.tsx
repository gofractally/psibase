import { useEffect } from "react";
import { useLocation } from "react-router-dom";

import { publicQuery } from "@/generated/public.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useSession } from "@/hooks/use-session";
import { amountText } from "@/lib/amount";
import { APP, TOKEN, percentText } from "@/lib/words";

import { Account, Address, Failed } from "@/components/ui";

const NO_VARIABLES = {};

/**
 * ABOUT: the bridge's terms, as the bridge says them, and how a move in and
 * a move out work. The "i" marks of the other screens link to its parts.
 */
export const AboutScreen = () => {
    const { plugin } = useSession();
    const shown = useLiveQuery(plugin, "public", publicQuery, NO_VARIABLES, null);
    const bridge = shown.data?.bridge;
    // (A link names a part: it is brought into view. The router does not.)
    const { hash } = useLocation();
    useEffect(() => {
        if (hash) document.getElementById(hash.slice(1))?.scrollIntoView();
    }, [hash, bridge]);
    return (
        <>
            <h2 id="bridge">The bridge</h2>
            <p>
                ETH locked in a vault on Ethereum is a token of this network, <b>{TOKEN}</b>, one for one. <Account name={APP} /> holds it for you until you move it out or take it into your own balance.
            </p>
            <h2 id="terms">Its terms</h2>
            {shown.error && <Failed words={shown.error} onRead={shown.retry} />}
            {shown.data && !bridge && !shown.error && (
                <p className="note" data-testid="not-set-up">
                    The bridge is not set up on this network.
                </p>
            )}
            {!shown.data && !shown.error && (
                <p className="quiet" aria-busy="true">
                    Reading the bridge…
                </p>
            )}
            {bridge && (
                <dl className="terms" data-testid="terms">
                    <dt>Moving in costs</dt>
                    <dd data-testid="term-in">
                        {percentText(bridge.feeBps)} of the amount; {percentText(bridge.publisherBps)} of that goes to whoever publishes the proof
                    </dd>
                    <dt>Moving out costs</dt>
                    <dd data-testid="term-out">
                        {amountText(bridge.withdrawalFee)} {TOKEN}
                    </dd>
                    <dt>A batch is made</dt>
                    <dd data-testid="term-batch">
                        when {bridge.batchSize} {bridge.batchSize === 1 ? "move out waits" : "moves out wait"}, or after five minutes
                    </dd>
                    <dt>Network</dt>
                    <dd data-testid="term-network">Ethereum chain {`${bridge.chainId}`}</dd>
                    <dt>The vault</dt>
                    <dd data-testid="term-vault">
                        <Address digits={bridge.vault} />
                    </dd>
                    <dt>Fees are held for</dt>
                    <dd data-testid="term-treasury">
                        <Account name={bridge.treasury} />
                    </dd>
                    <dt>Signers</dt>
                    <dd data-testid="term-signers">
                        Two of {bridge.signers.length === 3 ? "three" : bridge.signers.length} sign each batch:
                        <ul className="list">
                            {bridge.signers.map((signer) => (
                                <li key={signer.index}>
                                    <span>
                                        <Account name={signer.provider} />
                                    </span>
                                    <small>
                                        <Address digits={signer.address} />
                                    </small>
                                </li>
                            ))}
                        </ul>
                    </dd>
                </dl>
            )}
            <h2 id="move-in">Moving in</h2>
            <p>
                Move in shows a call to the vault for an amount, to send from an Ethereum wallet of your own. A plain send to the vault is refused. Once Ethereum has made it final and its proof is published on
                this network, the amount less the fee is held for you here. This page sends nothing to Ethereum.
            </p>
            <h2 id="move-out">Moving out</h2>
            <p>
                Say an Ethereum address and an amount. The amount and the fee are locked, and the request waits for a batch; until it is in one you can cancel it. The signers sign the batch, anybody can then
                send its call to the vault, and when that is proven here the move out is paid.
            </p>
            <h2 id="relay">The relay</h2>
            <p>This network follows Ethereum&apos;s own finality through its relay. A deposit, and a batch&apos;s payment, each count here only when proven against a block the relay holds.</p>
        </>
    );
};
