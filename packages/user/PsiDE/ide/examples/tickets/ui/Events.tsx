import {
    ArrowLeft,
    ArrowUpRight,
    CalendarDays,
    MapPin,
    Search,
    Ticket,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";

import { Poster } from "./art";
import { brochureQuery } from "./generated/brochure.pql";
import { framed, register } from "./lib/home";
import {
    type Desk,
    type EventInfo,
    day,
    format,
    now,
    time,
    when,
} from "./lib/plugin";
import { go, useLive, useSession } from "./lib/session";
import { Markdown } from "./markdown";
import { payment } from "./Organize";
import { Prepare } from "./Wallet";

function Checkout({
    event: e,
    listing,
}: {
    event: EventInfo;
    listing?: Desk["listings"][number];
}) {
    const { desk, plugin, run } = useSession();
    const [prepare, toggle] = useState(framed);
    const offer = listing ?? e;
    const [picked, pick] = useState(offer.prices[0]?.token);
    const price =
        offer.prices.find((q) => q.token === picked) ?? offer.prices[0];
    const own = listing?.seller === desk.me;
    const checkout = () =>
        run(async () => {
            const id =
                listing?.id ??
                (crypto.getRandomValues(new Uint32Array(1))[0] || 1);
            const key = await register(id, prepare);
            await plugin.call("buy", {
                event: String(e.id),
                id,
                revision: String(offer.revision),
                resale: !!listing,
                ...payment(price),
                key,
            });
            go("mine");
        }, "Ticket purchased.");
    return (
        <div className="panel stack checkout">
            <strong>
                {listing
                    ? "Resale from @" + listing.seller
                    : "General admission"}
            </strong>
            <small>
                {listing
                    ? "NFT #" + listing.id
                    : (e.capacity - e.issued).toLocaleString() +
                      " of " +
                      e.capacity.toLocaleString() +
                      " left"}{" "}
                · One ticket
            </small>
            {offer.prices.map((q) => (
                <button
                    key={q.token}
                    className="quote alt"
                    aria-pressed={q.token === price.token}
                    onClick={() => pick(q.token)}
                >
                    <span>{format(q)}</span>
                    <small>Token #{q.token}</small>
                </button>
            ))}
            {own ? (
                <a href="#mine">Manage your listing</a>
            ) : !desk.me ? (
                <p>Sign in to buy.</p>
            ) : (
                <>
                    <Prepare enabled={prepare} set={toggle} />
                    <button onClick={checkout}>
                        <Ticket />
                        Buy for {format(price)}
                    </button>
                </>
            )}
        </div>
    );
}
function Detail({ event: e }: { event: EventInfo }) {
    const { plugin, desk } = useSession();
    const variables = useMemo(
        () => ({ id: e.id, revision: e.revision }),
        [e.id, e.revision],
    );
    const { data, error } = useLive(plugin, brochureQuery, variables);
    const until =
        day(e) === day(e, e.ends)
            ? time(e, e.ends)
            : day(e, e.ends) + " · " + time(e, e.ends);
    const listings = desk.listings.filter((l) => l.event === e.id);
    return (
        <>
            <a className="back" href="#events">
                <ArrowLeft />
                All events
            </a>
            <div className="detail">
                <section>
                    <Poster event={e} />
                    <h1>{e.title}</h1>
                    <p className="byline">
                        Presented by <b>@{e.organizer}</b>
                    </p>
                    <div className="stack facts">
                        <strong className="icon">
                            <CalendarDays />
                            {when(e)} – {until}
                        </strong>
                        <strong className="icon">
                            <MapPin />
                            {e.venue}
                        </strong>
                    </div>
                    {error ? (
                        <p role="alert">{error}</p>
                    ) : data?.brochure ? (
                        <Markdown text={data.brochure} />
                    ) : (
                        !data && <p>Opening brochure…</p>
                    )}
                </section>
                <aside>
                    {now() >= e.ends ? (
                        <div className="panel">Event ended</div>
                    ) : now() < e.sale ? (
                        <div className="panel stack">
                            <h2>On sale soon</h2>
                            {day(e, e.sale)} · {time(e, e.sale)}
                        </div>
                    ) : (
                        <>
                            {e.issued < e.capacity ? (
                                <Checkout event={e} />
                            ) : (
                                <div className="panel">
                                    Original tickets sold out
                                </div>
                            )}
                            {listings.map((l) => (
                                <Checkout
                                    key={l.id + ":" + l.revision}
                                    event={e}
                                    listing={l}
                                />
                            ))}
                        </>
                    )}
                </aside>
            </div>
        </>
    );
}
export function Events({ route }: { route?: string }) {
    const { desk } = useSession();
    const [query, type] = useState("");
    const [past, show] = useState(false);
    const [clock, tick] = useState(now);
    // Local sale labels change at boundaries. No query is reissued.
    useEffect(() => {
        const next = Math.min(
            ...desk.events
                .flatMap((e) => [e.sale, e.ends])
                .filter((n) => n > clock),
        );
        if (Number.isFinite(next)) {
            const timer = setTimeout(
                () => tick(now()),
                Math.min(
                    2147483647,
                    Math.max(30, next * 1000 - Date.now() + 30),
                ),
            );
            return () => clearTimeout(timer);
        }
    }, [desk.events, clock]);
    const focus = desk.events.find((e) => String(e.id) === route);
    if (focus) return <Detail key={route} event={focus} />;
    const matches = desk.events
        .filter(
            (e) =>
                e.ends <= clock === past &&
                [e.title, e.venue, e.organizer].some((v) =>
                    v.toLowerCase().includes(query.trim().toLowerCase()),
                ),
        )
        .sort((a, b) => (past ? -1 : 1) * (a.starts - b.starts));
    return (
        <>
            <div className="row intro">
                <h1>Explore events</h1>
                <label className="search">
                    <Search />
                    <input
                        type="search"
                        aria-label="Find an event"
                        placeholder="Event, venue or host"
                        value={query}
                        onChange={(ev) => type(ev.target.value)}
                    />
                </label>
            </div>
            <div className="row filters">
                <button
                    className="plain"
                    aria-pressed={!past}
                    onClick={() => show(false)}
                >
                    Upcoming
                </button>
                <button
                    className="plain"
                    aria-pressed={past}
                    onClick={() => show(true)}
                >
                    Past
                </button>
            </div>
            {matches.length ? (
                <div className="grid">
                    {matches.map((e) => {
                        const resale = desk.listings.some(
                            (l) => l.event === e.id,
                        );
                        return (
                            <a
                                key={String(e.id)}
                                href={"#event/" + e.id}
                                className="card hover"
                            >
                                <Poster event={e} />
                                <section className="stack">
                                    <strong className="date">{when(e)}</strong>
                                    <h2>{e.title}</h2>
                                    <p className="icon">
                                        <MapPin />
                                        {e.venue}
                                    </p>
                                    <small>By @{e.organizer}</small>
                                </section>
                                <section className="tear row">
                                    <strong>
                                        {past
                                            ? "Ended"
                                            : clock < e.sale
                                              ? "On sale " + day(e, e.sale)
                                              : e.issued >= e.capacity
                                                ? resale
                                                    ? "Resale available"
                                                    : "Sold out"
                                                : e.prices
                                                      .map(format)
                                                      .join(" or ")}
                                    </strong>
                                    <ArrowUpRight />
                                </section>
                            </a>
                        );
                    })}
                </div>
            ) : (
                <div className="empty">
                    <CalendarDays />
                    <h2>
                        {query
                            ? "No matches"
                            : past
                              ? "No past events"
                              : "No upcoming events"}
                    </h2>
                    <p>
                        {query
                            ? "Try a different venue, event or host."
                            : "Organizing something? Publish your event and open ticket sales."}
                    </p>
                    {!query && (
                        <a className="button" href="#organize/new">
                            Create event
                        </a>
                    )}
                </div>
            )}
        </>
    );
}
