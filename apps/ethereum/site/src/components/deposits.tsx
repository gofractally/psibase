import type { OwnDeposits } from "@/hooks/use-own-deposits";
import { useSession } from "@/hooks/use-session";
import { MOVE_READY, momentText, moveState } from "@/lib/words";

import { NotAllowed } from "@/components/not-allowed";
import { Account, CoinAmount, Failed, Hex, Info } from "@/components/ui";

/** A coin of the bridge's, as far as a deposit's row names it. */
type Named = { token: number; label: string; places: number };

/**
 * THE DEPOSITS THE PERSON BRINGS OVER THEMSELVES: each one this wallet
 * sent, or the person named by its Ethereum transaction's hash. A row is
 * the plugin's: how far the deposit has come, and its sentence (when to
 * come back, what the press sends, why there is nothing to bring over).
 * "Bring it over" is offered where the plugin says the proof is ready, and
 * is the one press that publishes it. "Take off the list" is offered for
 * every deposit that is not being brought over now: the plugin's own rule
 * (`deposit_forget`), and no other is made here. Nothing here reads because time
 * passed: the list is as of the last read (the screen was opened, the
 * person came back, or "Read again" was pressed).
 *
 * Nothing is drawn where the person follows no deposit.
 */
export const Deposits = ({
    own,
    coins,
    nodes,
    onAllowed,
}: {
    own: OwnDeposits;
    /** The bridge's coins; a deposit of a coin not among them is shown by its token's number. */
    coins: readonly Named[];
    /** The nodes a read of these asks (beacon nodes; Ethereum nodes where the screen says nothing of them elsewhere), for what is not allowed among them. */
    nodes: readonly { host: string; allowed: boolean | null }[];
    onAllowed: () => void;
}) => {
    const { times } = useSession();
    const { moves } = own;
    if (!moves || moves.deposits.length === 0) return own.error ? <Failed words={own.error} onRead={own.retry} /> : null;
    return (
        <>
            {own.error && <Failed words={own.error} onRead={own.retry} />}
            <h2>
                <span>Moving in</span>
                <Info to="/about#own-proof" label="About bringing a deposit over">
                    Ethereum makes a deposit final about 15 minutes after it is in a block. Then you bring it over: one press publishes its proof here, and the bridge credits it. {moves.kept}
                </Info>
                <span className="asof" data-testid="moves-reading" aria-busy={moves.reading}>
                    {moves.reading ? "reading…" : ""}
                </span>
                <button type="button" className="b q aside" disabled={moves.reading} onClick={own.read} data-testid="moves-read">
                    Read again
                </button>
            </h2>
            {moves.said && (
                <p className="note" role="status" data-testid="moves-said">
                    {moves.said}
                </p>
            )}
            {own.refusal && (
                <p className="note bad" role="alert" data-testid="moves-refused">
                    {own.refusal}
                </p>
            )}
            <NotAllowed nodes={nodes} onAllowed={onAllowed} testId="moves-not-allowed" />
            <div className="card" data-testid="own-deposits">
                {moves.deposits.map((move) => {
                    const coin = coins.find((one) => one.token === move.token);
                    return (
                        <div className="flow" key={move.hash} data-testid="own-deposit" data-hash={move.hash} data-state={move.state}>
                            <div className="t">
                                <b data-testid="own-what">
                                    {move.token === 0 ? (
                                        "A deposit"
                                    ) : (
                                        <>
                                            Move in <CoinAmount units={move.units} places={coin?.places ?? null} /> {coin?.label ?? `token ${move.token}`}
                                        </>
                                    )}
                                </b>
                                <span className="state" data-testid="own-state">
                                    {moveState(move)}
                                </span>
                            </div>
                            {move.said && <small data-testid="own-said">{move.said}</small>}
                            <small>
                                {move.started ? "sent from here" : "named by its hash"} · {momentText(move.added, times)}
                                {move.account && (
                                    <span data-testid="own-account">
                                        {" "}
                                        · for <Account name={move.account} />
                                    </span>
                                )}
                            </small>
                            <small>
                                <Hex hex={move.hash} />
                            </small>
                            <div className="act">
                                {move.state === MOVE_READY && (
                                    <button type="button" className="b" disabled={move.bringing} onClick={() => own.bring(move.hash)} data-testid="bring-over">
                                        Bring it over
                                    </button>
                                )}
                                {!move.bringing && (
                                    <button type="button" className="b q" onClick={() => own.forget(move.hash)} data-testid="own-forget">
                                        Take off the list
                                    </button>
                                )}
                            </div>
                        </div>
                    );
                })}
            </div>
        </>
    );
};
