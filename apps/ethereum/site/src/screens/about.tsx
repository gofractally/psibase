import { useEffect } from "react";
import { useLocation } from "react-router-dom";

import { publicQuery } from "@/generated/public.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useSession } from "@/hooks/use-session";
import { amountText } from "@/lib/amount";
import { APP, TOKEN, feeText, timeText } from "@/lib/words";

import { Account, Address, Failed } from "@/components/ui";

const NO_VARIABLES = {};

/**
 * ABOUT: the bridge's terms, as the bridge says them, how a move in and a
 * move out work, and what the account's own Ethereum wallet is and is not.
 * The "i" marks of the other screens link to its parts, and so does
 * Settings.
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
            <h2 id="coins">Other coins</h2>
            <p data-testid="about-coins">
                Any ERC20 coin can be brought over: its contract is registered with the vault, and the coin is then another token of <Account name={APP} />. A token the bridge has named is shown as{" "}
                <b>{APP}.usdt</b>; until then it is <b>{APP}.#N</b> beside its contract&apos;s address, which is what the coin is. What a contract calls itself is the contract&apos;s own word, shown in
                quotes: any contract may say USDT. A coin whose issuer can block an address can block the vault: what is moved in of it is then stuck, and that is a risk of the coin.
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
                    <dd data-testid="term-in">{feeText(bridge.feeBps, bridge.publisherBps)}</dd>
                    {bridge.nextFeeAt > 0n && (
                        <>
                            <dt data-testid="term-in-from">Brought over from {timeText(bridge.nextFeeAt)} on, it costs</dt>
                            <dd data-testid="term-in-next">{feeText(bridge.nextFeeBps, bridge.nextPublisherBps)}</dd>
                        </>
                    )}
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
                From the Wallet, Move in sends a coin into the vault from your own address: one review lists every Ethereum transaction it sends (for a coin, the coin&apos;s own, which allows the vault to
                take the amount, then the vault&apos;s deposit; an unspent allowance of another amount is set to nothing first), their fees and the bridge&apos;s fee, and one press sends them, each
                signed by your vault. On the Bridge screen, Move in shows the same calls to send from any Ethereum wallet, and takes the deposit&apos;s transaction hash once it is sent. A plain send
                to the vault is refused.
            </p>
            <h2 id="own-proof">Bringing a deposit over</h2>
            <p>
                A deposit counts here once Ethereum has made it final (about 15 minutes after it is in a block) and its proof is published on this network. You bring your own over: when you open the
                screen, come back to it or press Read again, the app reads the deposit from an Ethereum node and what Ethereum has made final from a beacon node, checks it on this device (all but
                the signature of Ethereum&apos;s committee, which this network checks), and says how many proof steps the press will publish. Bring it over publishes them, and the bridge credits the
                deposit, less its fee; the part of the fee that goes to whoever publishes the proof (Its terms, above) is then yours. Nothing is read while the page sits open, and nothing is published
                without the press. A node that does not tell the truth costs you the read: what does not check here is not published, and a signature that is not the committee&apos;s is refused by
                this network, with everything sent beside it. Anybody may bring any deposit over; it is credited to the account the deposit itself names.
            </p>
            <p>
                The deposits you follow are kept on this device only. On another device, name a deposit by its Ethereum transaction&apos;s hash. A deposit in a block with a receipt of more than 1 MiB
                cannot be proven from an app today, and one further back than one proof reaches takes a second press.
            </p>
            <h2 id="move-out">Moving out</h2>
            <p>
                Say an Ethereum address and an amount. The amount and the fee are locked, and the request waits for a batch; until it is in one you can cancel it. The signers sign the batch, anybody can then
                send its call to the vault, and when that is proven here the move out is paid. The fee is charged on {TOKEN} only. A payment the receiving address refuses is kept by the vault for that
                address: the Bridge screen shows it once your Wallet has read Ethereum, with the call that sends it on.
            </p>
            <h2 id="relay">The relay</h2>
            <p>This network follows Ethereum&apos;s own finality through its relay. A deposit, and a batch&apos;s payment, each count here only when proven against a block the relay holds.</p>
            <h2 id="wallet">Your own Ethereum</h2>
            <p>
                The Wallet is an address on Ethereum itself, on the Ethereum network the bridge names. Its keys are in your vault on this device: this app never has them, and this network cannot move what the
                address holds. It shows ETH, and each ERC20 coin you add by its contract&apos;s address. What a contract calls itself is the contract&apos;s own word, shown in quotes: the address is what the
                coin is.
            </p>
            <p>
                What you hold is what an Ethereum node says, as of the time written beside it. It is read when you open the Wallet, when you come back to it, and when you press Read again; never because
                time passed. Nothing here proves what the node says.
            </p>
            <h2 id="nodes">The Ethereum node</h2>
            <p>
                The node is where what you hold is read and where what you send goes out. It sees your address; it cannot move your coins. For Ethereum Mainnet and Sepolia the app names some; you can give your
                own, an https address. Every one of them is a host outside this network: this app reaches it only after you have allowed that host, which Home asks you about. A node that is not allowed is not a
                node that does not answer, and the two are said apart.
            </p>
            <h2 id="beacons">The beacon node</h2>
            <p>
                A beacon node says what Ethereum has made final, signed by Ethereum&apos;s own committee; it is asked only when you bring a deposit over yourself, and is not told your account or your
                deposit (like any server you reach, it sees your device&apos;s internet address). What it answers is checked on this device against what this network&apos;s relay holds, and the committee&apos;s signature is checked by this network before anything is taken. For
                Ethereum Mainnet and Sepolia the app names some; you can give your own. It is a host outside this network, as an Ethereum node is: reached only after you have allowed it, which Home asks
                you about.
            </p>
            <h2 id="keys">Keys</h2>
            <p>
                The wallet&apos;s recovery words are shown, and a phrase from another wallet is typed, only on the vault&apos;s own page, after your passkey; it opens in a tab of its own. A phrase you bring in is
                another wallet, and you choose which one is shown.
            </p>
            <h2 id="wallet-not">What the wallet does not do yet</h2>
            <ul className="list" data-testid="wallet-not">
                <li>It lists what you sent from here. A coin that came in shows only in what you hold.</li>
                <li>Of what you hold, it proves nothing a node says.</li>
                <li>It takes a recovery phrase, not a single private key, and no extra passphrase; it uses one path for addresses (m/44&apos;/60&apos;/0&apos;/0/n).</li>
                <li>A send cannot be sped up or cancelled.</li>
                <li>It shows no QR code.</li>
            </ul>
        </>
    );
};
