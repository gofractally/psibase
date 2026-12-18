import { Link } from "react-router-dom";

import { TicketCard } from "@/components/ticket-card";

import { useShown, useTickets, useWaiting } from "@/hooks/use-escrow";
import { type Ticket, ticketName } from "@/lib/deal";

const PARTS = [
    { role: "buyer", title: "As the buyer" },
    { role: "seller", title: "As the seller" },
    { role: "agent", title: "As the agent" },
];

/** The signed-in account's open deals, by its part in them, and what waits for it to collect. */
export const DealsPage = () => {
    const { user } = useShown();
    const tickets = useTickets();
    const waiting = useWaiting();

    if (tickets.isPending) return <p className="text-muted-foreground">Reading your deals…</p>;
    if (tickets.error) return <p className="text-destructive" data-testid="error">{tickets.error.message}</p>;

    const all: Ticket[] = tickets.data.edges.map((e) => e.node);
    const open = new Set(all.map((t) => t.id));
    // What waits under a ticket that is over (a refund that closed it):
    // not in the list of open tickets, and still the account's to collect.
    const over = (waiting.data?.rows ?? []).filter((row) => !open.has(row.ticket));

    return (
        <div className="space-y-6" data-testid="deals">
            {all.length === 0 && over.length === 0 && (
                <p className="text-muted-foreground" data-testid="no-deals">
                    You have no open deals. <Link to="/new" className="underline">Open one</Link> as a buyer, or wait for one that names you.
                </p>
            )}
            {PARTS.map(({ role, title }) => {
                const mine = all.filter((t) => t.roles.includes(role));
                if (mine.length === 0) return null;
                return (
                    <section key={role} data-testid={`as-${role}`} className="space-y-3">
                        <h2 className="text-lg font-semibold">{title}</h2>
                        {mine.map((t) => (
                            <TicketCard key={t.id} ticket={t} />
                        ))}
                    </section>
                );
            })}
            {over.length > 0 && (
                <section data-testid="waiting" className="space-y-2">
                    <h2 className="text-lg font-semibold">Waiting for you to collect, from deals that are over</h2>
                    <ul className="space-y-1 text-sm">
                        {over.map((row) => (
                            <li key={`${row.tokenId}-${row.ticket}`}>
                                <Link to={`/ticket/${row.ticket}`} className="font-mono underline" data-testid="waiting-link">
                                    {ticketName(row.ticket)}
                                </Link>{" "}
                                (token {row.tokenId})
                            </li>
                        ))}
                    </ul>
                </section>
            )}
            {(tickets.data.pageInfo.hasNextPage || waiting.data?.more) && (
                <p className="text-muted-foreground text-xs">Only the first 50 are listed, {user}.</p>
            )}
        </div>
    );
};
