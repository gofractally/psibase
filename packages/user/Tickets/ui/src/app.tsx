import type { Answer } from "./lib/live";
import type { Desk, TicketsPlugin } from "./lib/plugin";

import {
    CalendarDays,
    CalendarPlus,
    ScanLine,
    Ticket,
    UserCircle2,
    X,
} from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import { Events } from "./events";
import { type DeskData, deskQuery } from "./generated/desk.pql";
import { Context, useLive, why } from "./lib/session";
import { Organize } from "./organize";
import { Usher } from "./scan";
import { Wallet } from "./wallet";

type Props = { plugin: TicketsPlugin; signIn: () => void };
const tabs = [
    ["events", "Events", CalendarDays],
    ["mine", "My tickets", Ticket],
    ["organize", "Organize", CalendarPlus],
    ["check", "Check in", ScanLine],
] as const;
function Header({
    me,
    route,
    signIn,
}: {
    me?: string;
    route: string;
    signIn: () => void;
}) {
    return (
        <header data-docked={window.parent !== window || undefined}>
            <div className="wrap">
                <a className="brand" href="#events">
                    <img
                        alt=""
                        width="40"
                        height="40"
                        src="/appstore/img/icon.svg"
                    />
                    Tickets
                </a>
                <nav>
                    {tabs.map(([to, label, Icon]) => (
                        <a
                            key={to}
                            aria-current={
                                (route === "event" ? "events" : route) === to
                                    ? "page"
                                    : undefined
                            }
                            href={"#" + to}
                        >
                            <Icon />
                            {label}
                        </a>
                    ))}
                </nav>
                <button className="plain user" onClick={signIn}>
                    <UserCircle2 />
                    {me ? "@" + me : "Sign in"}
                </button>
            </div>
        </header>
    );
}

const path = () => location.hash.slice(1) || "events";
export function Page({
    plugin,
    signIn,
    desk,
    block,
    pending,
    more,
    error,
}: Props & {
    desk: Desk;
    block: number;
    pending: boolean;
    more?: () => void;
    error?: string;
}) {
    const [route, select] = useState(path);
    const [busy, setBusy] = useState(false);
    const [notice, say] = useState<{ text: string; error?: boolean }>();
    const active = useRef(false);
    useLayoutEffect(() => {
        const change = () => {
            select(path());
            window.scrollTo(0, 0);
        };
        window.addEventListener("hashchange", change);
        return () => window.removeEventListener("hashchange", change);
    }, []);
    const run = async (task: () => Promise<unknown>, success?: string) => {
        if (!desk.me) return signIn();
        if (active.current || pending) return;
        active.current = true;
        setBusy(true);
        say(undefined);
        try {
            await task();
            if (success) say({ text: success });
        } catch (err) {
            say({ text: why(err), error: true });
        } finally {
            active.current = false;
            setBusy(false);
        }
    };
    useEffect(() => {
        if (notice && !notice.error) {
            const timer = setTimeout(() => say(undefined), 4500);
            return () => clearTimeout(timer);
        }
    }, [notice]);
    const [tab, id] = route.split("/");
    const needs = !desk.me && ["organize", "mine", "check"].includes(tab);
    return (
        <Context.Provider value={{ desk, plugin, block, pending, run }}>
            <Header route={tab} signIn={signIn} me={desk.me} />
            <main className="wrap" inert={busy || pending}>
                {error && <p role="alert">{error}</p>}
                {needs ? (
                    <div className="empty">
                        <Ticket />
                        <h2>Sign in to Tickets</h2>
                        <button onClick={signIn}>Sign in</button>
                    </div>
                ) : tab === "organize" ? (
                    <Organize route={id} />
                ) : tab === "check" ? (
                    <Usher route={id} />
                ) : tab === "mine" ? null : (
                    <Events route={id} />
                )}
                {desk.me && <Wallet active={tab === "mine"} />}
                {more && (
                    <button className="alt load" onClick={more}>
                        Load more
                    </button>
                )}
            </main>
            {(busy || pending || notice) && (
                <div
                    className={"notice" + (notice?.error ? " bad" : "")}
                    role={notice?.error ? "alert" : "status"}
                >
                    {busy
                        ? "Waiting for confirmation…"
                        : pending
                          ? "Confirming changes…"
                          : notice?.text}
                    {notice && !busy && !pending && (
                        <button
                            className="plain"
                            aria-label="Dismiss"
                            onClick={() => say(undefined)}
                        >
                            <X />
                        </button>
                    )}
                </div>
            )}
        </Context.Provider>
    );
}

const cursor = (page: Desk) => {
    const ends: bigint[] = [];
    for (const rows of [page.events, page.tickets, page.listings])
        if (rows.length === 64) ends.push(BigInt(rows[63].id));
    for (const rows of [page.stats, page.ushers])
        if (rows.length === 64) ends.push(rows[63].event);
    return ends.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0))[0];
};
function merge(first: Desk, next: Desk, after: bigint): Desk {
    return {
        me: first.me,
        events: [...first.events.filter((e) => e.id <= after), ...next.events],
        listings: [
            ...first.listings.filter((l) => l.id <= after),
            ...next.listings,
        ],
        tickets: [
            ...first.tickets.filter((t) => t.id <= after),
            ...next.tickets,
        ],
        stats: [...first.stats.filter((s) => s.event <= after), ...next.stats],
        ushers: [
            ...first.ushers.filter((u) => u.event <= after),
            ...next.ushers,
        ],
    };
}
function Window({
    plugin,
    signIn,
    after,
    previous,
}: Props & { after?: bigint; previous?: Answer<DeskData> }) {
    const variables = useMemo(() => ({ after }), [after]);
    const value = useLive(plugin, deskQuery, variables);
    const [more, expand] = useState(false);
    const current = value.data?.desk;
    const desk = useMemo(
        () =>
            current && previous?.data && after !== undefined
                ? merge(previous.data.desk, current, after)
                : current,
        [current, previous, after],
    );
    if (!desk || !current)
        return (
            <>
                <Header route="" signIn={signIn} />
                <main className="wrap">
                    <div className="empty">
                        <Ticket />
                        <h2>
                            {value.error
                                ? "Couldn’t open Tickets"
                                : "Opening Tickets…"}
                        </h2>
                        <p>{value.error}</p>
                        {value.error && (
                            <button onClick={signIn}>Sign in</button>
                        )}
                    </div>
                </main>
            </>
        );
    const next = cursor(current);
    const pending = value.pending || !!previous?.pending;
    if (more && next !== undefined && next > (after ?? 0n))
        return (
            <Window
                plugin={plugin}
                signIn={signIn}
                after={next}
                previous={{ ...value, pending, data: { desk } }}
            />
        );
    return (
        <Page
            key={desk.me}
            plugin={plugin}
            signIn={signIn}
            desk={desk}
            block={value.block}
            pending={pending}
            error={value.error}
            more={next === undefined ? undefined : () => expand(true)}
        />
    );
}
export function App(props: Props) {
    return <Window {...props} />;
}
