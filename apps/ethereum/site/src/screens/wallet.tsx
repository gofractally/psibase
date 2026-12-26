import { useCallback, useEffect, useId, useState } from "react";

import { publicQuery } from "@/generated/public.pql";
import { serversQuery } from "@/generated/servers.pql";
import { walletQuery } from "@/generated/wallet.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useOwnDeposits } from "@/hooks/use-own-deposits";
import { useSession } from "@/hooks/use-session";
import { addressText } from "@/lib/address";
import { unitsOfBytes } from "@/lib/coin-amount";
import { refusalOf, walletOpen, walletRead, walletRemoveToken } from "@/lib/plugin";
import { OWN_WALLET, VAULT_NOT_ASKED, VAULT_READY, momentText, networkText, sendState, walletText } from "@/lib/words";

import { AddToken } from "@/components/add-token";
import { Deposits } from "@/components/deposits";
import { MoveInWallet } from "@/components/move-in-wallet";
import { NotAllowed } from "@/components/not-allowed";
import { Send } from "@/components/send";
import { Address, CoinAmount, CoinName, Copy, Failed, Hex, Info, coinLabel } from "@/components/ui";
import { VaultNote } from "@/components/vault-note";

const NO_VARIABLES = {};

/**
 * THE WALLET: the account's own Ethereum. Its address, what the address
 * holds of each coin as an Ethereum node last said, and what was sent
 * from here; and what is on its way into the bridge, which the person
 * brings over themselves. Everything shown is the answer of live queries
 * of the plugin (the wallet; the nodes, for the one thing this screen says
 * of them: that a host is not allowed; the bridge's coins, which a move in
 * is of; the deposits on their way).
 *
 * THE SCREEN READS NOTHING ITSELF, AND NOTHING HERE READS BECAUSE TIME
 * PASSED. It asks the plugin to ask the vault and to read Ethereum
 * (`wallet_open`, then `wallet_read`, and `deposit_read` where a deposit
 * is on its way) on three events of the person's: the screen is opened,
 * the person comes back to it (`onFront`), and "Read again" is pressed
 * (that read alone). What is shown is as of the time written beside
 * "Coins" until one of those.
 */
export const WalletScreen = () => {
    const { plugin, account, signIn, onFront, times } = useSession();
    const shown = useLiveQuery(plugin, "wallet", walletQuery, account ? NO_VARIABLES : undefined, account ?? null);
    const nodes = useLiveQuery(plugin, "servers", serversQuery, account ? NO_VARIABLES : undefined, account ?? null);
    // The bridge, for its coins: what a move in is of.
    const bridge = useLiveQuery(plugin, "public", publicQuery, account ? NO_VARIABLES : undefined, null);
    const deposits = useOwnDeposits();
    const arriveDeposits = deposits.arrive;
    const pick = useId();
    const [open, setOpen] = useState<"send" | "receive" | "token" | "in">();
    // Which of the wallet's addresses is shown: its place among those the plugin lists.
    const [place, setPlace] = useState(0);
    // Why the plugin did not do what the screen asked, in its words.
    const [refusal, setRefusal] = useState<string>();

    const read = useCallback(() => {
        if (!account) return;
        setRefusal(undefined);
        walletRead(plugin, account).catch((error) => setRefusal(refusalOf(error)));
    }, [plugin, account]);
    // The person opened the screen, or came back to it: the vault is asked, then Ethereum is read.
    const arrive = useCallback(() => {
        if (!account) return;
        setRefusal(undefined);
        walletOpen(plugin, account)
            .then(() => walletRead(plugin, account))
            .catch((error) => setRefusal(refusalOf(error)));
        arriveDeposits();
    }, [plugin, account, arriveDeposits]);
    useEffect(() => {
        arrive();
        return onFront(arrive);
    }, [arrive, onFront]);

    if (account === null)
        return (
            <div className="card">
                <div className="row" data-testid="sign-in">
                    <div className="nm">Sign in to see your own Ethereum: its address, what it holds, and to send.</div>
                    {/* A link, so that it can be opened in another tab; a plain press goes by the library. */}
                    <a
                        className="b"
                        href={signIn.href}
                        onClick={(event) => {
                            if (event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
                            event.preventDefault();
                            signIn.go();
                        }}
                    >
                        Sign in
                    </a>
                </div>
            </div>
        );
    if (!shown.data)
        return shown.error ? (
            <Failed words={shown.error} onRead={shown.retry} />
        ) : (
            <p className="quiet" aria-busy="true">
                Reading your wallet…
            </p>
        );
    const wallet = shown.data.wallet;
    if (!wallet)
        return shown.error ? (
            <Failed words={shown.error} onRead={shown.retry} />
        ) : (
            <p className="note" data-testid="no-wallet">
                The bridge is not set up on this network, and it is the bridge that says which Ethereum network your wallet is on.
            </p>
        );

    const address = wallet.addresses.length ? wallet.addresses[Math.min(place, wallet.addresses.length - 1)] : undefined;
    const ready = wallet.vault === VAULT_READY;
    // (The bridge's coins are the plugin's answer NOW; a bridge that is stopped takes nothing in.)
    const bridgeCoins = bridge.data?.coins ?? [];
    const canMoveIn = ready && bridgeCoins.length > 0 && bridge.data?.bridge?.paused === false;
    const held = (contract: string): bigint | undefined => {
        const one = address?.held.find((has) => has.contract === contract);
        return one && unitsOfBytes(one.amount);
    };
    const remove = (contract: string) => {
        if (!account) return;
        setRefusal(undefined);
        walletRemoveToken(plugin, account, contract).catch((error) => setRefusal(refusalOf(error)));
    };

    return (
        <>
            {shown.error && <Failed words={shown.error} onRead={shown.retry} />}
            <h2>
                <span>Your own Ethereum</span>
                <Info to="/about#wallet" label="About your own Ethereum">
                    Coins on Ethereum itself. The keys are in your vault on this device; this network cannot move them. What you hold is what the Ethereum node says.
                </Info>
                <span className="aside" data-testid="network">
                    {networkText(wallet.chainId)}
                </span>
            </h2>
            <VaultNote wallet={wallet} from="/" onAsk={arrive} />
            {refusal && (
                <p className="note bad" role="alert" data-testid="wallet-refused">
                    {refusal}
                </p>
            )}
            <div className="card" data-testid="address-card">
                {address ? (
                    <div className="row">
                        <div className="nm">
                            <code className="hex" data-testid="address">
                                {addressText(address.address)}
                            </code>
                            <small data-testid="address-of">
                                Your address
                                {wallet.addresses.length > 1 ? `, ${address.index + 1} of ${wallet.addresses.length}` : ""}
                                {wallet.shown !== OWN_WALLET ? ` · ${walletText(wallet.shown)}` : ""}
                            </small>
                        </div>
                        <Copy text={addressText(address.address)} />
                    </div>
                ) : (
                    <div className="row">
                        <div className="nm">
                            <small data-testid="no-address" aria-busy={wallet.vault === VAULT_NOT_ASKED}>
                                {wallet.vault === VAULT_NOT_ASKED ? "…" : "Your address shows here once your vault is open."}
                            </small>
                        </div>
                    </div>
                )}
                {wallet.addresses.length > 1 && (
                    <div className="row">
                        <label htmlFor={pick}>Address shown</label>
                        <select id={pick} value={address?.index} onChange={(event) => setPlace(wallet.addresses.findIndex((one) => `${one.index}` === event.target.value))} data-testid="address-pick">
                            {wallet.addresses.map((one) => (
                                <option key={one.index} value={one.index}>
                                    {one.index + 1}: {addressText(one.address)}
                                </option>
                            ))}
                        </select>
                    </div>
                )}
            </div>
            {address && (
                <div className="bar">
                    <button type="button" className="b q" aria-expanded={open === "receive"} onClick={() => setOpen(open === "receive" ? undefined : "receive")} data-testid="open-receive">
                        Receive
                    </button>
                    {/* (A send is signed by the vault: offered while it is ready, as it last said.) */}
                    <button type="button" className="b" disabled={!ready} aria-expanded={open === "send"} onClick={() => setOpen(open === "send" ? undefined : "send")} data-testid="open-send">
                        Send
                    </button>
                    {/* (Into the bridge: signed by the vault too, and offered where the bridge takes deposits.) */}
                    <button type="button" className="b q" disabled={!canMoveIn} aria-expanded={open === "in"} onClick={() => setOpen(open === "in" ? undefined : "in")} data-testid="open-move-in">
                        Move in
                    </button>
                </div>
            )}
            {open === "receive" && address && (
                <div className="sheet" data-testid="receive">
                    <h3>Receive</h3>
                    <code className="hex" data-testid="receive-address">
                        {addressText(address.address)}
                    </code>
                    <p className="quiet">ETH and any ERC20 coin, on {networkText(wallet.chainId)}.</p>
                    <div className="bar">
                        <Copy text={addressText(address.address)} />
                        <button type="button" className="b q" onClick={() => setOpen(undefined)}>
                            Close
                        </button>
                    </div>
                </div>
            )}
            {open === "send" && address && account && <Send account={account} from={address.address} coins={wallet.coins} held={held} onClose={() => setOpen(undefined)} />}
            {open === "in" && address && account && canMoveIn && <MoveInWallet account={account} from={address.address} coins={bridgeCoins} onClose={() => setOpen(undefined)} />}
            <Deposits
                own={deposits}
                coins={bridgeCoins}
                // (An Ethereum node that is not allowed is said beside the coins, below: here, the beacon nodes.)
                nodes={deposits.beacons}
                onAllowed={deposits.read}
            />
            <h2>
                <span>Coins</span>
                <span className="asof" data-testid="as-of" aria-busy={wallet.reading}>
                    {wallet.reading ? "reading…" : wallet.asOf === 0n ? "not read yet" : `as of ${momentText(wallet.asOf, times)}`}
                </span>
                <button type="button" className="b q aside" disabled={wallet.reading} onClick={read} data-testid="read-again">
                    Read again
                </button>
            </h2>
            {wallet.said && (
                <p className="note" role="status" data-testid="read-said">
                    {wallet.said}
                </p>
            )}
            <NotAllowed nodes={nodes.data?.servers?.servers ?? []} onAllowed={read} />
            <div className="card" data-testid="coins">
                {wallet.coins.map((coin) => {
                    const has = held(coin.contract);
                    return (
                        <div className="row" key={coin.contract} data-testid="coin" data-contract={coin.contract}>
                            <CoinName coin={coin} />
                            <div className="amt" data-testid="coin-amount">
                                {has === undefined ? "…" : <CoinAmount units={has} places={coin.decimals} />}
                            </div>
                            {coin.contract !== "" && (
                                <button type="button" className="b q" onClick={() => remove(coin.contract)} data-testid="coin-remove">
                                    Remove
                                </button>
                            )}
                        </div>
                    );
                })}
            </div>
            <div className="bar">
                <button type="button" className="b q" aria-expanded={open === "token"} onClick={() => setOpen(open === "token" ? undefined : "token")} data-testid="open-token">
                    Add a token
                </button>
            </div>
            {open === "token" && account && <AddToken account={account} onAdded={read} onClose={() => setOpen(undefined)} />}
            <h2>
                <span>Sent</span>
                <Info to="/about#wallet-not" label="About what is listed">
                    What you sent from here. A coin that came in shows only in what you hold.
                </Info>
            </h2>
            <div className="card" data-testid="sends">
                {wallet.sends.map((send) => {
                    const coin = wallet.coins.find((one) => one.contract === send.coin);
                    return (
                        <div className="flow" key={send.hash} data-testid="sent" data-hash={send.hash}>
                            <div className="t">
                                <b data-testid="sent-what">
                                    Sent <CoinAmount units={unitsOfBytes(send.amount)} places={coin?.decimals ?? null} /> {coinLabel(coin)}
                                </b>
                                <span className="state" data-testid="state">
                                    {sendState(send)}
                                </span>
                            </div>
                            <small>
                                to <Address digits={send.to} /> · {momentText(send.sent, times)}
                            </small>
                            {!coin && (
                                <small>
                                    the coin at <Address digits={send.coin} />
                                </small>
                            )}
                            {/* (What the wallet sent from another address than the one shown says which.) */}
                            {send.from !== address?.address && (
                                <small data-testid="sent-from">
                                    from <Address digits={send.from} />
                                </small>
                            )}
                            <small>
                                <Hex hex={send.hash} />
                            </small>
                        </div>
                    );
                })}
                {wallet.sends.length === 0 && (
                    <div className="flow">
                        <small>Nothing sent.</small>
                    </div>
                )}
            </div>
        </>
    );
};
