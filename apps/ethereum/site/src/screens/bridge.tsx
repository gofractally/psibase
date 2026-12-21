import { useState } from "react";

import { mineQuery } from "@/generated/mine.pql";
import { publicQuery } from "@/generated/public.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useSession } from "@/hooks/use-session";
import { cancelMoveOut, moveOut, refusalOf } from "@/lib/plugin";
import { APP, DEPOSIT_STATE, TOKEN, withdrawalState } from "@/lib/words";

import { BatchSheet } from "@/components/batch";
import { MoveIn } from "@/components/move-in";
import { MoveOut } from "@/components/move-out";
import { Account, Address, Amount, Failed, Info, NotLive } from "@/components/ui";

const NO_VARIABLES = {};

/**
 * THE BRIDGE: what it holds for the signed-in account, what of the
 * account's is under way, and what is in the vault. Everything shown is the
 * answer of two live queries (what is everybody's, and what is the
 * account's own); the screen reads nothing, and what changes on it changed
 * in an answer.
 */
export const BridgeScreen = () => {
    const { plugin, account, signIn } = useSession();
    const shown = useLiveQuery(plugin, "public", publicQuery, NO_VARIABLES, null);
    const own = useLiveQuery(plugin, "mine", mineQuery, account ? NO_VARIABLES : undefined, account ?? null);
    const [open, setOpen] = useState<"in" | "out">();
    const [batchOpen, setBatchOpen] = useState<bigint>();
    // A move out the plugin was asked for: whether it has answered, and why it did not do it.
    const [asked, setAsked] = useState<{ busy: boolean; refusal?: string }>({ busy: false });
    // Why a cancel was not done, in the plugin's words.
    const [notCancelled, setNotCancelled] = useState<string>();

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
    const batches = shown.data.batches ?? [];
    const mine = own.data?.mine;

    const ask = (address: string, units: bigint) => {
        if (!account) return;
        setAsked({ busy: true });
        moveOut(plugin, account, address, units).then(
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
                        <div className="nm">Sign in to see what the bridge holds for you, and to move ETH in or out.</div>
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
                    <div className="card">
                        <div className="row" data-testid="held">
                            <div className="nm">
                                <b>{TOKEN}</b>
                                <span className="chip">token</span>
                                <small>Ether, held by the {APP} bridge</small>
                            </div>
                            <div className="amt" data-testid="held-amount">
                                {mine ? <Amount units={mine.held} /> : "…"}
                            </div>
                        </div>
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
                        </div>
                    )}
                    {!bridge.paused && open === "in" && <MoveIn account={account} feeBps={bridge.feeBps} onClose={() => setOpen(undefined)} />}
                    {!bridge.paused && open === "out" && (
                        <MoveOut fee={bridge.withdrawalFee} signers={bridge.signers.length} busy={asked.busy} refusal={asked.refusal} onAsk={ask} onClose={() => setOpen(undefined)} />
                    )}
                    {open !== "out" && asked.refusal && (
                        <p className="note bad" role="alert" data-testid="not-moved-out">
                            Not moved out: {asked.refusal}
                        </p>
                    )}
                    <h2>Under way</h2>
                    {notCancelled && (
                        <p className="note bad" role="alert" data-testid="not-cancelled">
                            Not cancelled: {notCancelled}
                        </p>
                    )}
                    <div className="card" data-testid="under-way">
                        {mine?.withdrawals.map((withdrawal, at) => {
                            const state = withdrawalState(withdrawal, batches, bridge.signers.length);
                            const batch = withdrawal.batch;
                            const shownBatch = batch !== null && batchOpen === batch;
                            return (
                                <div className="flow" key={`${withdrawal.id}-${at}`} data-testid="withdrawal" data-request={`${withdrawal.id}`} data-pending={withdrawal.pending ? "" : undefined}>
                                    <div className="t">
                                        <b>
                                            Move out <Amount units={withdrawal.amount} /> {TOKEN}
                                        </b>
                                        <span className="state">
                                            {batch === null ? (
                                                <span data-testid="state">{state}</span>
                                            ) : (
                                                <button type="button" className="b q" aria-expanded={shownBatch} onClick={() => setBatchOpen(shownBatch ? undefined : batch)} data-testid="state">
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
                                        to <Address digits={withdrawal.address} /> · fee <Amount units={withdrawal.fee} />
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
                                        Move in <Amount units={deposit.amount} /> {TOKEN}
                                    </b>
                                    <span className="state" data-testid="state">
                                        {DEPOSIT_STATE}
                                    </span>
                                </div>
                                <small>
                                    <Amount units={deposit.credited} /> after the fee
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
                </>
            )}
            <h2>
                <span>In the vault on Ethereum</span>
                <Info to="/about#terms" label="About the vault">
                    What the vault holds for everybody. A move out is locked until its batch is paid.
                </Info>
            </h2>
            <div className="stat" data-testid="totals">
                <div>
                    <small>In the vault</small>
                    <b data-testid="reserve">
                        <Amount units={bridge.reserve} />
                    </b>
                </div>
                <div>
                    <small>Locked for moves out</small>
                    <b data-testid="locked">
                        <Amount units={bridge.locked} />
                    </b>
                </div>
                <div>
                    <small>Open batch</small>
                    <b data-testid="open-batch">{bridge.batch === null ? "none" : `${bridge.batch}`}</b>
                </div>
            </div>
        </>
    );
};
