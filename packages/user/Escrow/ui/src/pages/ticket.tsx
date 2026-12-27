import { Link, useParams } from "react-router-dom";

import { AccountName } from "@/components/account-name";
import { TicketCard } from "@/components/ticket-card";

import { useTicket } from "@/hooks/use-escrow";
import { type Ticket, amountText, ticketNumber } from "@/lib/deal";
import { type Line } from "@/lib/queries";

import { Button } from "@shared/shadcn/ui/button";

const STEPS: Record<string, string> = {
    open: "opened the deal",
    release: "released",
    refund: "refunded",
    dispute: "filed a dispute",
    resolve: "resolved the dispute",
    propose: "proposed a settlement",
    withdraw: "withdrew the proposal",
    accept: "accepted the settlement",
    claim: "claimed what was held",
    abandon: "closed the ticket (its token is cancelled)",
    reclaim: "took back what the seller did not collect",
    finish: "finished the ticket",
};

/** What a line of the history says, after who did it. */
const said = (line: Line, t: Ticket): React.ReactNode => {
    const amount = line.amount !== null ? amountText(line.amount, t) : null;
    if (line.stepName === null) {
        // A MOVEMENT THAT IS NO STEP: one of the parties moving its own
        // funds in or out of a row of the ticket.
        const out = line.from?.trustee === "escrow";
        return (
            <>
                {out ? "collected" : "added"} {amount} <span className="text-muted-foreground">({out ? "out of" : "into"} its {((out ? line.from : line.to)?.kind ?? 0) === 17 ? "released" : "held"} row; not a step of the deal)</span>
            </>
        );
    }
    const to = line.to && line.moved && line.stepName !== "open" ? line.to.beneficiary : null;
    return (
        <>
            {STEPS[line.stepName] ?? line.stepName}
            {amount && <> {amount}</>}
            {to && (
                <>
                    {" "}
                    to <AccountName name={to} />
                </>
            )}
            {line.proposer && line.proposalToSeller !== null && line.proposalToBuyer !== null && line.stepName === "propose" && (
                <>
                    : {amountText(line.proposalToSeller, t)} to the seller, {amountText(line.proposalToBuyer, t)} to the buyer
                </>
            )}
            {line.heldAfter !== null && <span className="text-muted-foreground"> (then held: {amountText(line.heldAfter, t)})</span>}
            {line.closed && <span className="text-muted-foreground"> · the ticket closed</span>}
        </>
    );
};

/** One ticket: what it is now, the steps the account may take, and its merged history. */
export const TicketPage = () => {
    const { id = "" } = useParams();
    const { data, isPending, error, refetch, isFetching } = useTicket(id);

    if (ticketNumber(id) === null) return <p data-testid="no-ticket">This is not a ticket&apos;s number.</p>;
    if (isPending) return <p className="text-muted-foreground">Reading the ticket…</p>;
    // A read that was refused is not asked for again by itself: the person asks.
    const again = (
        <Button variant="outline" size="sm" className="ml-2" data-testid="read-again" disabled={isFetching} onClick={() => void refetch()}>
            {isFetching ? "Checking…" : "Check"}
        </Button>
    );
    if (error)
        return /being built/.test(error.message) ? (
            <p className="text-muted-foreground" data-testid="indexing">
                The history is being indexed. {again}
            </p>
        ) : (
            <p className="text-destructive" data-testid="error">
                {error.message} {again}
            </p>
        );
    if (!data.ticket)
        return (
            <p data-testid="no-ticket">
                There is no such ticket, or it is not yours to read. <Link to="/" className="underline">Your deals</Link>
            </p>
        );
    const t = data.ticket;

    return (
        <div className="space-y-6">
            <TicketCard ticket={t} link={false} />
            <section className="space-y-2">
                <h2 className="text-lg font-semibold">History</h2>
                {data.history === null ? (
                    <p className="text-muted-foreground" data-testid="no-history">
                        The history is shown to the buyer and the seller, and to the agent once a dispute is filed.
                    </p>
                ) : data.history.edges.length === 0 ? (
                    <p className="text-muted-foreground" data-testid="no-history">Nothing is recorded yet.</p>
                ) : (
                    <ol className="space-y-2 text-sm" data-testid="history">
                        {data.history.edges.map(({ node }) => (
                            <li key={node.rowid} data-testid="line" data-step={node.stepName ?? "movement"} className="rounded-xl border p-3">
                                <div>
                                    <AccountName name={node.by} /> {said(node, t)}
                                </div>
                                {node.memo && (
                                    <div className="text-muted-foreground mt-1" data-testid="memo">
                                        “{node.memo}”
                                    </div>
                                )}
                            </li>
                        ))}
                    </ol>
                )}
                {data.history?.pageInfo.hasNextPage && <p className="text-muted-foreground text-xs">Only the first 50 lines are shown.</p>}
            </section>
        </div>
    );
};
