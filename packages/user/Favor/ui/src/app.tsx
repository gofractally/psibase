// Favor's page: a view of Favor's client plugin (/client/client-plugin.wasm).
//
// PEOPLE-CENTRED. It opens on the people you have a tie with, in every
// denomination at once: a denomination is a label on a figure, never a
// choice that could hide somebody (an invite's favor is in PSI, and both
// people see each other the moment it is accepted). A person's page has
// the same figures, what was recorded with them and the actions. History,
// Requests and Settings are the other three places.
//
// IN THE DOCK (home.<network>) the page draws no header: the dock's bar
// says which app this is and who is signed in. The four places are a side
// list in a wide window and a 49 pt tab bar at the bottom of a phone. At
// Favor's own address there is a small header with the way to sign in.
import { type ReactNode, useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";

import { EndForm, ExtendForm, RecordForm, RequestForm, ReturnForm, Share, type Shared } from "./forms";
import { readRequestLink } from "./links";
import { Model, type Remembered, type Snapshot } from "./model";
import { MARK_WORDS, type PersonRow, historyWith, peopleOf } from "./people";
import type { FavorPlugin } from "./plugin";
import type { Entry, Tie } from "./record";
import { Face, Figures, ICONS, Sheet, Switch, Who } from "./ui";
import { NOT_READY, REQUEST_STATE_WORDS, isZero, kindName, passingOf, requestLine, requestState, standingOf, tell, whenOf, why } from "./words";
import { leaveField } from "./quiet";

/** What the page needs of the dock (common-lib's `dock`); the tests give another. */
export type DockLike = {
    framed: boolean;
    open(app: string, path?: string): void;
    onRoute(handler: (path: string) => void): void;
    /** Whether the page is shown to the person now: the dock's word in the dock, the document's at Favor's own address. */
    visible(): boolean;
    /** `work` every `ms` while the page is shown; once at once when it is shown again. Returns how to stop. */
    every(ms: number, work: () => void): () => void;
};

type Place = "people" | "history" | "requests" | "settings";
const PLACES: { place: Place; path: string; label: string }[] = [
    { place: "people", path: "/", label: "People" },
    { place: "history", path: "/history", label: "History" },
    { place: "requests", path: "/requests", label: "Requests" },
    { place: "settings", path: "/settings", label: "Settings" },
];

export type Route = { place: Place; person?: string };
/** Where a path of this app is: `/`, `/person/<account>`, `/history`, `/requests`, `/settings`. Anything else: People. */
export const routeOf = (pathname: string): Route => {
    const person = /^\/person\/((?=[a-z0-9-]{1,24}(?:\/|$))[a-z0-9]+(?:-[a-z0-9]+)*)\/?$/.exec(pathname)?.[1];
    if (person) return { place: "people", person };
    const place = PLACES.find(({ path }) => path !== "/" && (pathname === path || pathname === `${path}/`))?.place;
    return { place: place ?? "people" };
};
export const pathOf = (route: Route): string => (route.person ? `/person/${route.person}` : (PLACES.find(({ place }) => place === route.place)?.path ?? "/"));

type Open =
    | { form: "extend"; peer?: string; unit?: number | null }
    | { form: "record"; peer?: string; unit?: number; amount?: bigint; secret?: string }
    | { form: "return"; tie: Tie }
    | { form: "end"; tie: Tie }
    | { form: "request" }
    | { form: "share"; request: Shared };

type Screen = { model: Model; snapshot: Snapshot; open: (what: Open) => void; go: (route: Route) => void; dock: DockLike };

// ---- People ----

/** The one quiet line about names and pictures, where Profiles said no. Never a wall, never a second question by itself. */
const ProfilesLine = ({ model, snapshot, dock }: Pick<Screen, "model" | "snapshot" | "dock">) => {
    const said = snapshot.profiles;
    // NOT ASKED YET ON THIS DEVICE: offered. The press is what asks Profiles, which may then ask the person.
    if (said.state === "offer")
        return (
            <p className="quiet line" data-testid="profiles-line">
                People are shown by their account names.{" "}
                <button type="button" className="btn plain" onClick={() => model.showProfiles()} data-testid="profiles-show">
                    Show names and pictures
                </button>
            </p>
        );
    if (said.state !== "refused") return null;
    return (
        <p className="quiet line" data-testid="profiles-line">
            {said.again ? "Profiles still does not let Favor read names and pictures. You can change that in Profiles." : "Names and pictures are not shown: Profiles has not let Favor read them."}{" "}
            {said.again && dock.framed ? (
                <button type="button" className="btn plain" onClick={() => dock.open("profiles", "/")} data-testid="profiles-open">
                    Open Profiles
                </button>
            ) : (
                <button type="button" className="btn plain" onClick={() => model.askProfilesAgain()} data-testid="profiles-again">
                    Ask again
                </button>
            )}
        </p>
    );
};

const Mark = ({ row }: { row: PersonRow }) =>
    row.mark ? (
        <span className="chip" data-testid="mark">
            {MARK_WORDS[row.mark]}
        </span>
    ) : null;

const PersonCard = ({ row, snapshot, go }: { row: PersonRow; snapshot: Snapshot; go: Screen["go"] }) => (
    <li className="card person" data-testid={`person-${row.account}`}>
        <a
            className="person-head"
            href={pathOf({ place: "people", person: row.account })}
            onClick={(event) => {
                if (event.metaKey || event.ctrlKey || event.shiftKey) return;
                event.preventDefault();
                go({ place: "people", person: row.account });
            }}
            data-testid="person-open"
        >
            <Face account={row.account} person={snapshot.known[row.account]} size={44} />
            <Who account={row.account} person={snapshot.known[row.account]} />
            <Mark row={row} />
            <span className="chevron" aria-hidden>
                ›
            </span>
        </a>
        {row.ties.map((tie) => (
            <div className="tie" key={tie.unit} data-testid={`tie-${tie.peer}-${tie.letters}`}>
                {row.ties.length > 1 && <h3 className="symbol">{tie.letters}</h3>}
                <Figures tie={tie} />
            </div>
        ))}
    </li>
);

const People = ({ model, snapshot, open, go, dock }: Screen) => {
    const rows = useMemo(() => peopleOf(snapshot.ties ?? [], snapshot.history.rows), [snapshot.ties, snapshot.history.rows]);
    return (
        <section data-testid="people">
            <div className="head">
                <div>
                    <h1>People</h1>
                    <p className="dim">Favors shown and good will, with everyone you have a tie with.</p>
                </div>
                <div className="actions">
                    <button type="button" className="btn primary" onClick={() => open({ form: "extend" })} data-testid="home-extend">
                        Extend good will
                    </button>
                    <button type="button" className="btn" onClick={() => open({ form: "record" })} data-testid="home-record">
                        Record a favor
                    </button>
                </div>
            </div>
            {snapshot.failure && (
                <p className="problem" role="alert">
                    {snapshot.failure}{" "}
                    <button type="button" className="btn plain" onClick={() => void model.refresh()}>
                        Try again
                    </button>
                </p>
            )}
            <ProfilesLine model={model} snapshot={snapshot} dock={dock} />
            {snapshot.ties === null && !snapshot.failure && <p className="dim">Reading…</p>}
            {snapshot.ties !== null && rows.length === 0 && (
                <div className="card empty" data-testid="empty">
                    <h2>Nobody yet</h2>
                    <p>
                        Favor is a record two people keep of the favors they have shown each other. It is not a claim on anybody: favors should simply balance out over time.
                    </p>
                    <p>Begin by extending good will to someone you know, by their account name. They will see you here at once.</p>
                    <button type="button" className="btn primary" onClick={() => open({ form: "extend" })} data-testid="empty-extend">
                        Extend good will to someone
                    </button>
                </div>
            )}
            <ul className="people">
                {rows.map((row) => (
                    <PersonCard key={row.account} row={row} snapshot={snapshot} go={go} />
                ))}
            </ul>
            {snapshot.tiesMore && (
                <button type="button" className="btn wide" onClick={() => void model.morePeople()} data-testid="people-more">
                    Show more people
                </button>
            )}
        </section>
    );
};

// ---- History ----

const EntryRow = ({ entry }: { entry: Entry }) => {
    const told = tell(entry);
    return (
        <li className="entry" data-testid="history-entry" data-kind={kindName(entry.kind)} data-id={String(entry.id)}>
            <div>
                <span className="entry-title">
                    {told.title}
                    {told.mark && (
                        <span className="chip" data-testid="entry-mark">
                            {told.mark}
                        </span>
                    )}
                </span>
                {told.detail && <small>{told.detail}</small>}
                {entry.memo && told.mark === "" && <small className="memo">“{entry.memo}”</small>}
                <small>{whenOf(entry.time)}</small>
            </div>
            <span className="amount">{told.amount}</span>
        </li>
    );
};

const HistoryList = ({ model, snapshot, entries, none }: Pick<Screen, "model" | "snapshot"> & { entries: Entry[]; none: string }) => (
    <>
        {entries.length === 0 && snapshot.ties !== null && <p className="dim">{none}</p>}
        <ul className="card entries">
            {entries.map((entry) => (
                <EntryRow key={String(entry.id)} entry={entry} />
            ))}
        </ul>
        {snapshot.history.failure && (
            <p className="problem" role="alert">
                {snapshot.history.failure}
            </p>
        )}
        {snapshot.history.more && (
            <button type="button" className="btn wide" disabled={snapshot.history.busy} onClick={() => void model.moreHistory()} data-testid="history-more">
                {snapshot.history.busy ? "Reading…" : "Load more"}
            </button>
        )}
    </>
);

const History = ({ model, snapshot }: Screen) => (
    <section data-testid="history">
        <div className="head">
            <div>
                <h1>History</h1>
                <p className="dim">Everything recorded for you, the newest first.</p>
            </div>
        </div>
        <HistoryList model={model} snapshot={snapshot} entries={snapshot.history.rows} none="Nothing has been recorded yet." />
    </section>
);

// ---- One person ----

const TieCard = ({ tie, snapshot, open }: { tie: Tie; snapshot: Snapshot; open: Screen["open"] }) => {
    const ready = snapshot.settings?.routing_ready !== false;
    const extends_ = !isZero(tie.you_extend);
    return (
        <div className="card tie-card" data-testid={`tie-${tie.peer}-${tie.letters}`}>
            <h2 className="symbol">{tie.letters}</h2>
            <p className="standing" data-testid="standing">
                {standingOf(tie)}
            </p>
            <Figures tie={tie} big />
            {passingOf(tie).map((line) => (
                <p className="dim small" key={line}>
                    {line}
                </p>
            ))}
            <div className="actions">
                <button type="button" className="btn primary" onClick={() => open({ form: "extend", peer: tie.peer, unit: tie.unit })} data-testid="tie-extend">
                    {extends_ ? "Change good will" : "Extend good will"}
                </button>
                <button type="button" className="btn" disabled={!ready} onClick={() => open({ form: "record", peer: tie.peer, unit: tie.unit })} data-testid="tie-record">
                    Record a favor @{tie.peer} showed you
                </button>
                {!isZero(tie.shown_by_you) && (
                    <button type="button" className="btn" onClick={() => open({ form: "return", tie })} data-testid="tie-return">
                        Record a favor @{tie.peer} returned
                    </button>
                )}
                {extends_ && (
                    <button type="button" className="btn plain" onClick={() => open({ form: "end", tie })} data-testid="tie-end">
                        End good will
                    </button>
                )}
            </div>
        </div>
    );
};

const PersonPage = ({ account, model, snapshot, open, go }: Screen & { account: string }) => {
    const row = useMemo(() => peopleOf(snapshot.ties ?? [], snapshot.history.rows).find((row) => row.account === account), [snapshot.ties, snapshot.history.rows, account]);
    // THERE IS NO INDEX OF HISTORY BY PERSON: the plugin's history is everything recorded for you, the newest
    // first, a page at a time. What is shown here is the entries about this person among the pages read so far;
    // "Load more" reads the next page of everything and the filter is applied again.
    const entries = useMemo(() => historyWith(snapshot.history.rows, account), [snapshot.history.rows, account]);
    const person = snapshot.known[account];
    const ready = snapshot.settings?.routing_ready !== false;
    return (
        <section data-testid="person-page" data-account={account}>
            <a
                className="btn plain back"
                href="/"
                onClick={(event) => {
                    event.preventDefault();
                    go({ place: "people" });
                }}
                data-testid="back"
            >
                ‹ People
            </a>
            <div className="person-top">
                <Face account={account} person={person} size={72} />
                <div>
                    <h1>{person?.display_name || `@${account}`}</h1>
                    {person?.display_name && <p className="dim">@{account}</p>}
                    {row && <Mark row={row} />}
                </div>
            </div>
            {!ready && (
                <p className="quiet line" data-testid="not-ready">
                    {NOT_READY}.
                </p>
            )}
            {snapshot.ties !== null && !row && (
                <div className="card empty">
                    <p>You have no tie with @{account} yet.</p>
                    <div className="actions">
                        <button type="button" className="btn primary" onClick={() => open({ form: "extend", peer: account })} data-testid="tie-extend">
                            Extend good will
                        </button>
                        <button type="button" className="btn" disabled={!ready} onClick={() => open({ form: "record", peer: account })} data-testid="tie-record">
                            Record a favor @{account} showed you
                        </button>
                    </div>
                </div>
            )}
            {row?.ties.map((tie) => <TieCard key={tie.unit} tie={tie} snapshot={snapshot} open={open} />)}
            {row && (
                <button type="button" className="btn plain" onClick={() => open({ form: "extend", peer: account, unit: null })} data-testid="person-extend-other">
                    Extend good will in another denomination
                </button>
            )}
            <h2 className="section">History with @{account}</h2>
            <HistoryList model={model} snapshot={snapshot} entries={entries} none={snapshot.history.more ? "Nothing with them among the entries read so far." : "Nothing has been recorded with them yet."} />
        </section>
    );
};

// ---- Requests ----

const Requests = ({ model, snapshot, open }: Screen) => {
    const now = snapshot.settings?.server_time ?? Math.floor(Date.now() / 1000);
    const [failure, setFailure] = useState("");
    const [revoking, setRevoking] = useState("");
    const revoke = async (hash: string) => {
        setRevoking(hash);
        setFailure("");
        try {
            await model.revokeRequest(hash);
        } catch (error) {
            setFailure(why(error));
        }
        setRevoking("");
    };
    return (
        <section data-testid="requests">
            <div className="head">
                <div>
                    <h1>Requests</h1>
                    <p className="dim">Ask someone to record a favor you showed them. Each request records once.</p>
                </div>
                <div className="actions">
                    <button type="button" className="btn primary" onClick={() => open({ form: "request" })} data-testid="request-new">
                        New request
                    </button>
                </div>
            </div>
            {failure && (
                <p className="problem" role="alert">
                    {failure}
                </p>
            )}
            {snapshot.ties !== null && snapshot.requests.rows.length === 0 && <p className="dim">You have made no requests.</p>}
            <ul className="card entries">
                {snapshot.requests.rows.map((request) => {
                    const state = requestState(request, now);
                    const secret = request.secret;
                    return (
                        <li className="entry request" key={request.hash} data-testid="request-row" data-state={state} data-hash={request.hash}>
                            <div>
                                <span className="entry-title">
                                    {requestLine(request)}
                                    <span className={`chip ${state}`} data-testid="request-state">
                                        {REQUEST_STATE_WORDS[state]}
                                    </span>
                                </span>
                                <small>{state === "open" ? `Good until ${whenOf(request.expires_at)}` : `Was good until ${whenOf(request.expires_at)}`}</small>
                                {state === "open" && !secret && <small>Its secret is kept on the device that made it.</small>}
                            </div>
                            <span className="actions">
                                {state === "open" && secret && (
                                    <button type="button" className="btn" onClick={() => open({ form: "share", request: { unit: request.unit, amount: request.amount, secret, expires_at: request.expires_at } })} data-testid="request-share">
                                        Share
                                    </button>
                                )}
                                {/* (One that ran out stays listed until it is withdrawn: the plugin's `revoke_request` takes it as it takes one that can still be used.) */}
                                <button type="button" className="btn plain" disabled={revoking === request.hash} onClick={() => void revoke(request.hash)} data-testid="request-revoke">
                                    {revoking === request.hash ? "Revoking…" : "Revoke"}
                                </button>
                            </span>
                        </li>
                    );
                })}
            </ul>
            {snapshot.requests.more && (
                <button type="button" className="btn wide" disabled={snapshot.requests.busy} onClick={() => void model.moreRequests()}>
                    {snapshot.requests.busy ? "Reading…" : "Load more"}
                </button>
            )}
        </section>
    );
};

// ---- Settings ----

const SettingsScreen = ({ model, snapshot, say }: Screen & { say: (text: string) => void }) => {
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState("");
    const settings = snapshot.settings;
    const set = async (on: boolean) => {
        setBusy(true);
        setFailure("");
        try {
            say((await model.setReceiving(on)).text);
        } catch (error) {
            setFailure(why(error));
        }
        setBusy(false);
    };
    return (
        <section data-testid="settings">
            <div className="head">
                <div>
                    <h1>Settings</h1>
                </div>
            </div>
            {settings && !settings.routing_ready && (
                <p className="quiet line" data-testid="not-ready">
                    {NOT_READY}. Extending good will, favors returned and requests work.
                </p>
            )}
            <div className="card">
                {settings ? (
                    <Switch
                        on={settings.request_only}
                        onChange={(on) => void set(on)}
                        disabled={busy}
                        label="Only favors I asked to be recorded"
                        hint={settings.request_only ? "A favor you showed somebody is recorded only against a request of yours." : "Anybody who has a way to you can record a favor you showed them. Turn this on to have favors recorded only against a request of yours."}
                        testid="request-only"
                    />
                ) : (
                    <p className="dim">Reading…</p>
                )}
            </div>
            {failure && (
                <p className="problem" role="alert">
                    {failure}
                </p>
            )}
            <div className="card about">
                <h2>What a favor is</h2>
                <p>A favor is a non-binding accounting of good will or favors done. Two people keep a record of what they have done for each other, in a unit they choose. Nothing here is a claim on anybody, and no token moves.</p>
                <p>Favors should balance out. Good will is how much favor you are willing to show someone before any comes back; each person sets only their own.</p>
            </div>
        </section>
    );
};

// ---- The shell ----

const Nav = ({ here, go, className, testid }: { here: Place; go: Screen["go"]; className: string; testid: string }) => (
    <nav aria-label="Favor" className={className} data-testid={testid}>
        {PLACES.map(({ place, path, label }) => (
            <a
                key={place}
                href={path}
                aria-current={here === place ? "page" : undefined}
                data-testid={`nav-${place}`}
                onClick={(event) => {
                    if (event.metaKey || event.ctrlKey || event.shiftKey) return;
                    event.preventDefault();
                    go({ place });
                }}
            >
                {ICONS[place]}
                <span>{label}</span>
            </a>
        ))}
    </nav>
);

/**
 * THE SHEET THAT IS DRAWN: the one asked for, while somebody is signed in (as before) and once the plugin's units
 * are read. A form needs the units (a unit is typed by its letters and looked up among them; an amount is read by
 * the unit's places), and a request's link asks for one with the page, before anything is read: it is drawn when
 * they are.
 */
export const sheetDrawn = <T,>(snapshot: Pick<Snapshot, "user" | "units">, sheet: T | null): T | null => (snapshot.user && snapshot.units.length ? sheet : null);

export type AppProps = {
    plugin: FavorPlugin;
    dock: DockLike;
    /** This page is the top of its own tab (Favor's own address): it draws its small header. In the dock: none. */
    ownTab: boolean;
    /** The way to sign in at Favor's own address (common-lib `account.signIn`). */
    signIn: () => void;
    /** For the tests: a model made already. */
    model?: Model;
};

/** `Remembered`, kept in this browser for Favor's own origin: one small entry for each account. */
const onThisDevice: Remembered = {
    get: (user) => {
        try {
            return localStorage.getItem(`favor.profiles.${user}`) === "1";
        } catch {
            return false;
        }
    },
    set: (user, answered) => {
        try {
            if (answered) localStorage.setItem(`favor.profiles.${user}`, "1");
            else localStorage.removeItem(`favor.profiles.${user}`);
        } catch {
            // (No storage here: asked for by a press each time.)
        }
    },
};

export const App = ({ plugin, dock, ownTab, signIn, model: given }: AppProps) => {
    const model = useMemo(() => given ?? new Model(plugin, onThisDevice, () => dock.visible()), [given, plugin, dock]);
    const snapshot = useSyncExternalStore(model.subscribe, model.get, model.get);
    const [route, setRoute] = useState<Route>(() => routeOf(typeof window === "undefined" ? "/" : window.location.pathname));
    const [sheet, setSheet] = useState<Open | null>(null);
    const [notice, setNotice] = useState("");

    useEffect(() => model.start(), [model]);

    // Somebody else may have recorded something: read again when the page is looked at again, and now and then while it is.
    // SHOWN OR NOT IS THE DOCK'S WORD (`dock.every`, `dock.visible`), not the document's: behind another app of the
    // dock the document still says "visible", and this page read the chain every 30 seconds for nobody.
    useEffect(() => {
        const again = () => void model.refresh(true);
        const stop = dock.every(30000, again);
        const focused = () => dock.visible() && again();
        window.addEventListener("focus", focused);
        return () => {
            stop();
            window.removeEventListener("focus", focused);
        };
    }, [model, dock]);

    const go = useCallback((to: Route) => {
        leaveField();
        const path = pathOf(to);
        if (path !== window.location.pathname) window.history.pushState(null, "", path);
        setRoute(to);
        window.scrollTo(0, 0);
    }, []);
    useEffect(() => {
        const back = () => setRoute(routeOf(window.location.pathname));
        window.addEventListener("popstate", back);
        // A route the dock names (its Back, a link from another app): taken without a reload.
        dock.onRoute((path) => {
            const to = new URL(path, window.location.origin);
            window.history.pushState(null, "", `${to.pathname}${to.hash}`);
            setRoute(routeOf(to.pathname));
        });
        return () => window.removeEventListener("popstate", back);
    }, [dock]);

    // A request's link: "Record a favor @x showed you", filled in. The secret is taken out of the address at once.
    useEffect(() => {
        const asked = readRequestLink(window.location.hash);
        if (!asked) return;
        window.history.replaceState(null, "", window.location.pathname);
        setSheet({ form: "record", peer: asked.from, unit: asked.unit, amount: asked.amount, secret: asked.secret });
    }, []);

    useEffect(() => {
        if (!notice) return;
        const timer = setTimeout(() => setNotice(""), 6000);
        return () => clearTimeout(timer);
    }, [notice]);

    // (A sheet's field is left before the sheet goes: a list a browser drew under it goes with the focus.)
    const close = useCallback(() => {
        leaveField();
        setSheet(null);
    }, []);
    const done = useCallback((text: string) => {
        leaveField();
        setSheet(null);
        setNotice(text);
    }, []);

    const screen: Screen = { model, snapshot, open: setSheet, go, dock };
    const form = { model, snapshot, onClose: close, onDone: done };
    const sheetNow = sheetDrawn(snapshot, sheet);
    let body: ReactNode;
    if (snapshot.user === undefined) body = <p className="dim">Reading…</p>;
    else if (!snapshot.user)
        body = (
            <div className="card empty" data-testid="signed-out">
                <h2>Favor</h2>
                <p>Sign in to see the favors you have given and been shown.</p>
                {ownTab ? (
                    <button type="button" className="btn primary" onClick={signIn} data-testid="sign-in">
                        Sign in
                    </button>
                ) : (
                    <p className="dim">Sign in at the top right.</p>
                )}
            </div>
        );
    else if (route.person) body = <PersonPage account={route.person} {...screen} />;
    else if (route.place === "history") body = <History {...screen} />;
    else if (route.place === "requests") body = <Requests {...screen} />;
    else if (route.place === "settings") body = <SettingsScreen {...screen} say={setNotice} />;
    else body = <People {...screen} />;

    return (
        <div className="shell" data-own-header={ownTab ? "1" : undefined}>
            {ownTab && (
                <header className="own-header">
                    <b>Favor</b>
                    {snapshot.user ? (
                        <span className="dim">@{snapshot.user}</span>
                    ) : snapshot.user === "" ? (
                        <button type="button" className="btn" onClick={signIn}>
                            Sign in
                        </button>
                    ) : null}
                </header>
            )}
            <div className="columns">
                <aside className="side" data-testid="sidebar">
                    <div className="side-title">Favor</div>
                    <Nav here={route.place} go={go} className="side-nav" testid="sidenav" />
                </aside>
                <main>{body}</main>
            </div>
            <Nav here={route.place} go={go} className="tabbar" testid="tabbar" />
            {notice && (
                <p className="notice" role="status" data-testid="notice" onClick={() => setNotice("")}>
                    {notice}
                </p>
            )}
            {sheetNow?.form === "extend" && <ExtendForm {...form} peer={sheetNow.peer} unit={sheetNow.unit} />}
            {sheetNow?.form === "record" && <RecordForm {...form} peer={sheetNow.peer} unit={sheetNow.unit} amount={sheetNow.amount} secret={sheetNow.secret} />}
            {sheetNow?.form === "return" && <ReturnForm {...form} tie={sheetNow.tie} />}
            {sheetNow?.form === "end" && <EndForm {...form} tie={sheetNow.tie} />}
            {sheetNow?.form === "request" && <RequestForm model={model} snapshot={snapshot} onClose={close} />}
            {sheetNow?.form === "share" && (
                <Sheet title="Share this request" onClose={close} testid="sheet-share">
                    <Share user={snapshot.user ?? ""} request={sheetNow.request} />
                </Sheet>
            )}
        </div>
    );
};
