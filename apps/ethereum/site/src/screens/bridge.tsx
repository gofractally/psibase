import { useEffect, useState } from "react";

import { mineQuery } from "@/generated/mine.pql";
import { publicQuery } from "@/generated/public.pql";
import { serversQuery } from "@/generated/servers.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useOwnDeposits } from "@/hooks/use-own-deposits";
import { useSession } from "@/hooks/use-session";
import { hexOfBytes } from "@/lib/address";
import { type EthCall, cancelMoveOut, claimCall, moveOut, refusalOf } from "@/lib/plugin";
import { APP, DEPOSIT_STATE, withdrawalState } from "@/lib/words";

import { BatchSheet } from "@/components/batch";
import { Bring } from "@/components/bring";
import { Deposits } from "@/components/deposits";
import { MoveIn } from "@/components/move-in";
import { MoveOut } from "@/components/move-out";
import { Account, Address, BridgeCoinName, CallToSend, CoinAmount, Failed, Info, NotLive } from "@/components/ui";

const NO_VARIABLES = {};

/**
 * THE BRIDGE: its coins, each by the label the plugin says (`eth`,
 * `eth.usdt`; `eth.#N` beside its contract until its token is named); what
 * the bridge holds of each for the signed-in account; what of the
 * account's is under way, each row with its coin; what the vault keeps for
 * an address a paid withdrawal went to; and what is in the vault of each
 * coin. Every amount is written with its coin's own places. Everything
 * shown is the answer of live queries (what is everybody's, and what is
 * the account's own); the screen reads nothing, and what changes on it
 * changed in an answer.
 *
 * A DEPOSIT THE PERSON BRINGS OVER THEMSELVES (one sent from the Wallet,
 * or from any wallet and named here by its transaction's hash) is listed
 * with how far it has come. Ethereum is asked of those only when the
 * person opens the screen, comes back to it (`onFront`) or presses "Read
 * again": never because time passed.
 */
export const BridgeScreen = () => {
    const { plugin, account, signIn, onFront } = useSession();
    const shown = useLiveQuery(plugin, "public", publicQuery, NO_VARIABLES, null);
    const own = useLiveQuery(plugin, "mine", mineQuery, account ? NO_VARIABLES : undefined, account ?? null);
    // The Ethereum nodes, for the one thing this screen says of them: that a host is not allowed.
    const nodes = useLiveQuery(plugin, "servers", serversQuery, account ? NO_VARIABLES : undefined, account ?? null);
    const deposits = useOwnDeposits();
    const arriveDeposits = deposits.arrive;
    // The person opened the screen, or came back to it.
    useEffect(() => {
        arriveDeposits();
        return onFront(arriveDeposits);
    }, [arriveDeposits, onFront]);
    const [open, setOpen] = useState<"in" | "out" | "bring">();
    // The row whose batch is open, by its request: a batch pays several, and it opens under the one that was pressed.
    const [batchOpen, setBatchOpen] = useState<bigint>();
    // A move out the plugin was asked for: whether it has answered, and why it did not do it.
    const [asked, setAsked] = useState<{ busy: boolean; refusal?: string }>({ busy: false });
    // Why a cancel was not done, in the plugin's words.
    const [notCancelled, setNotCancelled] = useState<string>();
    // The call that sends on what the vault keeps, for the row it was asked of: the plugin's, or why it gave none.
    const [claim, setClaim] = useState<{ of: string; call?: EthCall; refusal?: string }>();

    if (!shown.data || !shown.data.bridge)
        return shown.error ? (
            <Failed words={shown.error} onRead={shown.retry} />
        ) : shown.data ? (
            <p className="note" data-testid="not-set-up">
                The bridge is not set up on this network.
            </p>
        ) : (
            <p className="quiet" aria-busy="true">
                Reading the bridge…
            </p>
        );
    const { bridge } = shown.data;
    // (The coins are the plugin's answer NOW: none in it is none shown.)
    const coins = shown.data.coins ?? [];
    const batches = shown.data.batches ?? [];
    const mine = own.data?.mine;

    const ask = (token: number, address: string, units: bigint) => {
        if (!account) return;
        setAsked({ busy: true });
        moveOut(plugin, account, token, address, units).then(
            () => {
                setAsked({ busy: false });
                setOpen((now) => (now === "out" ? undefined : now));
            },
            (error) => setAsked({ busy: false, refusal: refusalOf(error) }),
        );
    };
    const cancel = (request: bigint) => {
        if (!account) return;
        setNotCancelled(undefined);
        cancelMoveOut(plugin, account, request).catch((error) => setNotCancelled(refusalOf(error)));
    };
    const showClaim = (of: string, token: number, recipient: string) => {
        if (!account) return;
        setClaim({ of });
        claimCall(plugin, account, token, recipient).then(
            (call) => setClaim((now) => (now?.of === of ? { of, call } : now)),
            (error) => setClaim((now) => (now?.of === of ? { of, refusal: refusalOf(error) } : now)),
        );
    };

    return (
        <>
            {shown.error && <Failed words={shown.error} onRead={shown.retry} />}
            {bridge.paused && (
                <p className="note" role="status" data-testid="stopped">
                    The bridge is stopped: nothing can be moved in or out.
                </p>
            )}
            <h2>
                <span>
                    On this network, held for you by <Account name={APP} />
                </span>
                <Info to="/about#bridge" label="About the bridge">
                    Tokens of this network. Each is backed one for one by coins locked in the bridge&apos;s vault on Ethereum.
                </Info>
                {!shown.followed && (
                    <NotLive
                        onRead={() => {
                            shown.retry();
                            own.retry();
                        }}
                    />
                )}
            </h2>
            {account === null && (
                <div className="card">
                    <div className="row" data-testid="sign-in">
                        <div className="nm">Sign in to see what the bridge holds for you, and to move a token in or out.</div>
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
            )}
            {account && (
                <>
                    {own.error && <Failed words={own.error} onRead={own.retry} />}
                    <div className="card" data-testid="held-list">
                        {(mine ? mine.held : coins.map((coin) => ({ coin, amount: undefined }))).map(({ coin, amount }) => (
                            <div className="row" key={coin.token} data-testid="held" data-coin={coin.label}>
                                <BridgeCoinName coin={coin} held />
                                <div className="amt" data-testid="held-amount">
                                    {amount === undefined ? "…" : <CoinAmount units={amount} places={coin.places} />}
                                </div>
                            </div>
                        ))}
                    </div>
                    {!bridge.paused && (
                        <div className="bar">
                            <button type="button" className="b" aria-expanded={open === "in"} onClick={() => setOpen(open === "in" ? undefined : "in")} data-testid="open-in">
                                Move in
                            </button>
                            <button
                                type="button"
                                className="b q"
                                aria-expanded={open === "out"}
                                onClick={() => {
                                    setAsked((now) => ({ busy: now.busy }));
                                    setOpen(open === "out" ? undefined : "out");
                                }}
                                data-testid="open-out"
                            >
                                Move out
                            </button>
                            <button type="button" className="b q" aria-expanded={open === "bring"} onClick={() => setOpen(open === "bring" ? undefined : "bring")} data-testid="open-bring">
                                Bring another token
                            </button>
                        </div>
                    )}
                    {!bridge.paused && open === "in" && <MoveIn account={account} feeBps={bridge.feeBps} coins={coins} onClose={() => setOpen(undefined)} />}
                    {!bridge.paused && open === "out" && (
                        <MoveOut coins={coins} signers={bridge.signers.length} busy={asked.busy} refusal={asked.refusal} onAsk={ask} onClose={() => setOpen(undefined)} />
                    )}
                    {!bridge.paused && open === "bring" && <Bring account={account} onClose={() => setOpen(undefined)} />}
                    {open !== "out" && asked.refusal && (
                        <p className="note bad" role="alert" data-testid="not-moved-out">
                            Not moved out: {asked.refusal}
                        </p>
                    )}
                    <Deposits own={deposits} coins={coins} nodes={[...(nodes.data?.servers?.servers ?? []), ...deposits.beacons]} onAllowed={deposits.read} />
                    <h2>
                        <span>Under way</span>
                        <Info to="/about#move-out" label="About moving out">
                            A payment the receiving address refuses is kept by the vault for it. It shows here, to be sent on, once your Wallet has read Ethereum.
                        </Info>
                    </h2>
                    {notCancelled && (
                        <p className="note bad" role="alert" data-testid="not-cancelled">
                            Not cancelled: {notCancelled}
                        </p>
                    )}
                    <div className="card" data-testid="under-way">
                        {mine?.withdrawals.map((withdrawal, at) => {
                            const state = withdrawalState(withdrawal, batches, bridge.signers.length);
                            const batch = withdrawal.batch;
                            const shownBatch = batch !== null && batchOpen === withdrawal.id;
                            return (
                                <div className="flow" key={`${withdrawal.id}-${at}`} data-testid="withdrawal" data-request={`${withdrawal.id}`} data-pending={withdrawal.pending ? "" : undefined}>
                                    <div className="t">
                                        <b>
                                            Move out <CoinAmount units={withdrawal.amount} places={withdrawal.coin.places} /> {withdrawal.coin.label}
                                        </b>
                                        <span className="state">
                                            {batch === null ? (
                                                <span data-testid="state">{state}</span>
                                            ) : (
                                                <button type="button" className="b q" aria-expanded={shownBatch} onClick={() => setBatchOpen(shownBatch ? undefined : withdrawal.id)} data-testid="state">
                                                    {state}
                                                </button>
                                            )}
                                            {withdrawal.pending && (
                                                <span className="pend" title="Asked here: the chain has not said it yet." data-testid="pending">
                                                    Pending
                                                </span>
                                            )}
                                        </span>
                                    </div>
                                    <small>
                                        to <Address digits={withdrawal.address} /> · fee <CoinAmount units={withdrawal.fee} places={withdrawal.coin.places} />
                                    </small>
                                    {withdrawal.canCancel && (
                                        <div className="act">
                                            <button type="button" className="b q" onClick={() => cancel(withdrawal.id)} data-testid="cancel">
                                                Cancel
                                            </button>
                                        </div>
                                    )}
                                    {shownBatch && (
                                        <BatchSheet nonce={batch} row={batches.find((row) => row.nonce === batch)} signers={bridge.signers} onClose={() => setBatchOpen(undefined)} />
                                    )}
                                </div>
                            );
                        })}
                        {mine?.deposits.map((deposit) => (
                            <div className="flow" key={`in-${deposit.id}`} data-testid="deposit">
                                <div className="t">
                                    <b>
                                        Move in <CoinAmount units={deposit.amount} places={deposit.coin.places} /> {deposit.coin.label}
                                    </b>
                                    <span className="state" data-testid="state">
                                        {DEPOSIT_STATE}
                                    </span>
                                </div>
                                <small>
                                    <CoinAmount units={deposit.credited} places={deposit.coin.places} /> after the fee
                                </small>
                            </div>
                        ))}
                        {mine && mine.withdrawals.length + mine.deposits.length === 0 && (
                            <div className="flow">
                                <small>Nothing under way.</small>
                            </div>
                        )}
                        {!mine && !own.error && (
                            <div className="flow">
                                <small aria-busy="true">…</small>
                            </div>
                        )}
                    </div>
                    {mine && mine.kept.length > 0 && (
                        <>
                            <h2>
                                <span>Kept by the vault</span>
                                <Info to="/about#move-out" label="About what the vault keeps">
                                    Paid, and refused by the address it was sent to. The vault keeps it for that address until somebody sends it on. As your Wallet last read Ethereum.
                                </Info>
                            </h2>
                            <div className="card" data-testid="kept-list">
                                {mine.kept.map((kept) => {
                                    const recipient = hexOfBytes(kept.address);
                                    const of = `${kept.coin.token}-${recipient}`;
                                    const said = claim?.of === of ? claim : undefined;
                                    return (
                                        <div className="flow" key={of} data-testid="kept" data-coin={kept.coin.label}>
                                            <div className="t">
                                                <b data-testid="kept-amount">
                                                    <CoinAmount units={kept.amount} places={kept.coin.places} /> {kept.coin.label}
                                                </b>
                                                <span className="state">
                                                    <button
                                                        type="button"
                                                        className="b q"
                                                        aria-expanded={!!said}
                                                        onClick={() => (said ? setClaim(undefined) : showClaim(of, kept.coin.token, recipient))}
                                                        data-testid="claim"
                                                    >
                                                        Claim
                                                    </button>
                                                </span>
                                            </div>
                                            <small>
                                                there to claim, for <Address digits={recipient} />
                                            </small>
                                            {said?.call && <CallToSend call={said.call} />}
                                            {said?.refusal && (
                                                <p className="note bad" role="alert" data-testid="claim-refused">
                                                    {said.refusal}
                                                </p>
                                            )}
                                        </div>
                                    );
                                })}
                            </div>
                        </>
                    )}
                </>
            )}
            <h2>
                <span>In the vault on Ethereum</span>
                <Info to="/about#terms" label="About the vault">
                    What the vault holds for everybody. A move out is locked until its batch is paid.
                </Info>
            </h2>
            <div className="card" data-testid="totals">
                {coins.map((coin) => (
                    <div className="row" key={coin.token} data-testid="vault-coin" data-coin={coin.label}>
                        <BridgeCoinName coin={coin} />
                        <div className="amt">
                            <span data-testid="reserve">
                                <CoinAmount units={coin.reserve} places={coin.places} />
                            </span>{" "}
                            <small>
                                locked{" "}
                                <span data-testid="locked">
                                    <CoinAmount units={coin.locked} places={coin.places} />
                                </span>
                            </small>
                        </div>
                    </div>
                ))}
            </div>
            <div className="kv">
                <span>Open batch</span>
                <b data-testid="open-batch">{bridge.batch === null ? "none" : `${bridge.batch}`}</b>
            </div>
        </>
    );
};
