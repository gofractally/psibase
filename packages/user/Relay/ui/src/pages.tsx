// THE RELAY APP'S PAGES: the networks this one is connected to (cards),
// one network's page, and "Add a network" (address -> look up -> confirm
// -> Connect). Everything shown of a network is what THIS network holds
// of it, read through the relay app's plugin (./lib/relay.ts). Connect is
// the relay app's own transaction on its own page.
//
// The words are in ./lib/words.ts; the addresses in ./lib/routes.ts.
import { type ClientPluginState, type Standing, STANDING_MS, standing } from "@psibase/common-lib";
import { type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

import type { Found, Made, Network, Own, Profile, Relay, Since } from "@/lib/relay";
import { NoAnswer } from "@/lib/windows";
import { ADD, addressOf, networkPath, thisNetwork } from "@/lib/routes";
import * as W from "@/lib/words";

import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/** Who is signed in: a name, "" for nobody, undefined while that is not known. */
export const useUser = (relay: Relay): string | undefined => {
    const [state, setState] = useState<ClientPluginState>(() => relay.plugin.state());
    useEffect(() => relay.plugin.onState(setState), [relay]);
    return state.status === "starting" ? undefined : (state.user ?? "");
};

const useNetworks = (relay: Relay, user: string | undefined) => {
    const [networks, setNetworks] = useState<Network[] | null>(null);
    const [failed, setFailed] = useState(false);
    const read = useCallback(() => {
        relay
            .networks()
            .then((rows) => {
                setNetworks(rows);
                setFailed(false);
            })
            .catch(() => setFailed(true));
    }, [relay]);
    useEffect(() => {
        if (user !== undefined) read();
    }, [user, read]);
    return { networks, failed };
};

const Shell = ({ children, back = false }: { children: ReactNode; back?: boolean }) => (
    <main className="mx-auto w-full max-w-3xl space-y-5 p-3 [overflow-wrap:anywhere] sm:p-6" data-testid="relay">
        {back && (
            <p className="text-sm">
                <a href="/" className="text-muted-foreground underline-offset-2 hover:underline" data-testid="back-list">
                    ‹ {W.BACK}
                </a>
            </p>
        )}
        {children}
    </main>
);

/** A word of help behind an (i): shown on a press, and it stays until pressed again. */
const Help = ({ about, children }: { about: string; children: string }) => {
    const [open, setOpen] = useState(false);
    return (
        <>
            <button
                type="button"
                className="text-muted-foreground hover:text-foreground ml-1 inline-flex size-5 items-center justify-center rounded-full border text-xs"
                aria-label={about}
                aria-expanded={open}
                data-testid="help"
                onClick={() => setOpen((was) => !was)}
            >
                i
            </button>
            {open && (
                <span className="text-muted-foreground mt-1 block text-sm font-normal" role="note" data-testid="help-text">
                    {children}
                </span>
            )}
        </>
    );
};

/** A network's mark: its picture where the plugin answered one, else its first letter on a colour made from its id. */
export const Mark = ({ name, chain, picture = "", large = false }: { name: string; chain: string; picture?: string; large?: boolean }) =>
    picture ? (
        <img src={picture} alt="" className={`shrink-0 rounded-2xl object-cover ${large ? "size-14" : "size-11"}`} data-testid="network-picture" />
    ) : (
        <span
            className={`${W.hueOf(chain)} flex shrink-0 items-center justify-center rounded-2xl font-semibold text-white ${large ? "size-14 text-2xl" : "size-11 text-lg"}`}
            aria-hidden="true"
            data-testid="network-mark"
        >
            {name.slice(0, 1).toUpperCase() || "?"}
        </span>
    );

const TONES = {
    good: "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300",
    wait: "bg-amber-100 text-amber-900 dark:bg-amber-950 dark:text-amber-300",
} as const;
const StatusBadge = ({ network }: { network: Network }) => {
    const badge = W.badgeOf(network);
    return (
        <span className={`${TONES[badge.tone]} inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-xs font-medium`} data-testid="network-status" data-usable={network.usable ? "true" : "false"}>
            <span className="size-1.5 rounded-full bg-current" aria-hidden="true" />
            {badge.text}
        </span>
    );
};

/** A fact as a small tile: a label over a figure. */
const Tile = ({ label, children, name }: { label: string; children: ReactNode; name: string }) => (
    <div className="bg-muted/50 min-w-0 rounded-lg px-3 py-2" data-testid={`fact-${name}`}>
        <dt className="text-muted-foreground text-xs">{label}</dt>
        <dd className="text-sm font-medium">{children}</dd>
    </div>
);

const Identity = ({ network, large = false }: { network: Network; large?: boolean }) => (
    <div className="flex items-start gap-3">
        <Mark name={W.nameOf(network)} chain={network.chain} picture={network.picture} large={large} />
        <div className="min-w-0 flex-1 space-y-1">
            <p className="flex flex-wrap items-center gap-2">
                <span className={large ? "text-2xl font-semibold tracking-tight" : "text-base font-semibold"} data-testid="network-name">
                    {W.nameOf(network)}
                </span>
                <StatusBadge network={network} />
            </p>
            {/* (Displayed by its profile's name: the name it proved here, in an account's form, is said with it.) */}
            {network.displayName && network.name && network.displayName !== network.name && (
                <p className="text-muted-foreground font-mono text-xs" data-testid="network-proven-name">
                    {network.name}
                </p>
            )}
            {network.description && (
                <p className="text-muted-foreground text-sm" data-testid="network-description">
                    {network.description}
                </p>
            )}
            {!network.usable && (
                <p className="text-sm" data-testid="not-ready">
                    {W.NOT_READY_LINE}
                </p>
            )}
            {network.sameName && (
                <p className="text-sm font-medium text-amber-800 dark:text-amber-300" data-testid="same-name">
                    {W.SAME_NAME}
                </p>
            )}
        </div>
    </div>
);

const Facts = ({ network, since, now }: { network: Network; since: Since | null; now: number }) => (
    <dl className="grid grid-cols-2 gap-2 sm:grid-cols-4" data-testid="network-facts">
        <Tile label={W.LABELS.secured} name="secured">
            {W.securedOf(network)}
            <Help about="What this means">{W.securedHelp(network)}</Help>
        </Tile>
        <Tile label={W.LABELS.heard} name="heard">
            {W.heardOf(network, now)}
        </Tile>
        <Tile label={W.LABELS.connected} name="connected">
            {W.sinceOf(since) || "—"}
        </Tile>
        <Tile label={W.LABELS.address} name="address">
            {network.address || W.NO_ADDRESS}
        </Tile>
    </dl>
);

/**
 * THE NETWORK AS IT IS SHOWN, with what its profile document says. Where this network's own store holds the document
 * (`held`) the name and description are in the row already and the icon is read here for anybody: no call leaves
 * this network. Where it is not held, the document and the icon are asked for only for the person signed in (the
 * plugin reaches the other network only through that person's allowed hosts), quietly: what cannot be had leaves the
 * proven name and the neutral mark. `whole`: also what a network's own page shows (about, links).
 */
const useShown = (relay: Relay, network: Network | undefined, user: string | undefined, whole = false): { network: Network | undefined; profile: Profile | null } => {
    const [picture, setPicture] = useState("");
    const [profile, setProfile] = useState<Profile | null>(null);
    const [channel, hasProfile, held] = [network?.channel ?? "", !!network?.hasProfile, !!network?.held];
    useEffect(() => {
        setPicture("");
        setProfile(null);
        if (!channel || !hasProfile || user === undefined || (!held && !user)) return;
        let on = true;
        void relay.fetchPicture(channel).then((got) => on && setPicture(got));
        if (!held || whole) void relay.fetchProfile(channel).then((got) => on && setProfile(got));
        return () => {
            on = false;
        };
    }, [relay, user, channel, hasProfile, held, whole]);
    if (!network) return { network, profile };
    return { network: { ...network, picture: picture || network.picture, displayName: network.displayName || profile?.displayName || "", description: network.description || profile?.description || "" }, profile };
};

/** Where a card has no icon and somebody is signed in: what showing it takes, said on a press. */
const ShowIcon = ({ network }: { network: Network }) => {
    const [open, setOpen] = useState(false);
    return (
        <span className="text-sm">
            <button type="button" className="text-muted-foreground underline underline-offset-2" aria-expanded={open} data-testid="show-icon" onClick={() => setOpen((was) => !was)}>
                {W.SHOW_ICON}
            </button>
            {open && (
                <span className="text-muted-foreground mt-1 block" role="note" data-testid="show-icon-line">
                    {W.iconNeeds(network.address)}
                </span>
            )}
        </span>
    );
};

const useSince = (relay: Relay, channel: string | undefined) => {
    const [since, setSince] = useState<Since | null>(null);
    useEffect(() => {
        if (!channel) return;
        let on = true;
        relay
            .since(channel)
            .then((got) => on && setSince(got))
            .catch(() => undefined);
        return () => {
            on = false;
        };
    }, [relay, channel]);
    return since;
};

const Card = ({ relay, network: row, now, user }: { relay: Relay; network: Network; now: number; user: string | undefined }) => {
    const network = useShown(relay, row, user).network ?? row;
    const since = useSince(relay, network.channel);
    return (
        <li className="bg-card space-y-3 rounded-2xl border p-4 shadow-xs sm:p-5" data-testid="network-card" data-chain={network.chain}>
            <Identity network={network} />
            <Facts network={network} since={since} now={now} />
            <p className="flex flex-wrap items-start gap-x-4 gap-y-1 text-sm">
                <a href={networkPath(W.keyOf(network))} className="underline underline-offset-2" data-testid="card-details">
                    {W.DETAILS} ›
                </a>
                {user && network.hasProfile && !network.picture && !network.held && <ShowIcon network={network} />}
            </p>
        </li>
    );
};

/** THE NETWORKS. */
export const Networks = ({ relay, now = Date.now() / 1000 }: { relay: Relay; now?: number }) => {
    const user = useUser(relay);
    const { networks, failed } = useNetworks(relay, user);
    return (
        <Shell>
            <header className="flex flex-wrap items-end justify-between gap-3">
                <div>
                    <h1 className="text-2xl font-semibold tracking-tight" data-testid="title">
                        {W.TITLE}
                    </h1>
                    <p className="text-muted-foreground text-sm">{W.LEAD}</p>
                </div>
                <Button asChild>
                    <a href={ADD} data-testid="add-network">
                        {W.ADD_BUTTON}
                    </a>
                </Button>
            </header>
            <section data-testid="networks" data-loaded={networks || failed ? "true" : "false"}>
                {failed && (
                    <p role="alert" className="text-destructive text-sm" data-testid="networks-failed">
                        {W.COULD_NOT_READ}
                    </p>
                )}
                {networks && networks.length === 0 && (
                    <div className="bg-card space-y-3 rounded-2xl border border-dashed p-8 text-center" data-testid="no-networks">
                        <p className="text-lg font-semibold">{W.EMPTY_TITLE}</p>
                        <p className="text-muted-foreground text-sm">{W.EMPTY_LINE}</p>
                        <Button asChild>
                            <a href={ADD} data-testid="connect-first">
                                {W.ADD_BUTTON}
                            </a>
                        </Button>
                    </div>
                )}
                {networks && networks.length > 0 && (
                    <ul className="space-y-3">
                        {networks.map((network) => (
                            <Card key={network.chain} relay={relay} network={network} now={now} user={user} />
                        ))}
                    </ul>
                )}
            </section>
        </Shell>
    );
};

/** ONE NETWORK'S PAGE. */
export const NetworkPage = ({ relay, name, now = Date.now() / 1000 }: { relay: Relay; name: string; now?: number }) => {
    const user = useUser(relay);
    const { networks, failed } = useNetworks(relay, user);
    const { network, profile } = useShown(relay, networks ? W.find(networks, name) : undefined, user, true);
    const since = useSince(relay, network?.channel);
    return (
        <Shell back>
            <div data-testid="network-page" data-loaded={networks || failed ? "true" : "false"} className="space-y-4">
                {failed && (
                    <p role="alert" className="text-destructive text-sm">
                        {W.COULD_NOT_READ}
                    </p>
                )}
                {networks && !network && (
                    <p className="text-sm" data-testid="network-none">
                        {W.NOT_FOUND}
                    </p>
                )}
                {network && (
                    <>
                        <Identity network={network} large />
                        <Facts network={network} since={since} now={now} />
                        {/* WHAT ITS PROFILE SAYS BEYOND THE CARD: the other network's own words, set as text. A link is
                            shown with its address in full and is not made a link: nothing of the document is markup. */}
                        {profile?.about && (
                            <section className="bg-card space-y-2 rounded-2xl border p-4 sm:p-5" data-testid="network-about">
                                <h2 className="text-muted-foreground text-sm font-medium">{W.ABOUT}</h2>
                                <p className="whitespace-pre-line text-sm">{profile.about}</p>
                            </section>
                        )}
                        {profile && profile.links.length > 0 && (
                            <section className="bg-card space-y-2 rounded-2xl border p-4 sm:p-5" data-testid="network-links">
                                <h2 className="text-muted-foreground text-sm font-medium">{W.LINKS}</h2>
                                <ul className="space-y-1 text-sm">
                                    {profile.links.map((link, at) => (
                                        <li key={at} data-testid="network-link">
                                            {link.label && <span className="font-medium">{link.label}: </span>}
                                            <span className="font-mono">{link.url}</span>
                                        </li>
                                    ))}
                                </ul>
                            </section>
                        )}
                    </>
                )}
            </div>
        </Shell>
    );
};

// WHEN THE BUTTONS OF "ADD A NETWORK" TAKE A PRESS AT ALL (common-lib
// `standing`, gofractally/psibase#2945). As another app's request this page
// is shown in a window that is another page's to size, and that page makes
// it taller after the page is drawn; the page can be scrolled; and its own
// buttons come and go above and in place of each other (what was found,
// with Connect; then what was made, with "Connect there", "Back to ..."
// and "Keep its profile" where Connect stood). A press that was on its way
// then lands on whatever stands there now. So NO BUTTON THAT DOES
// SOMETHING FOR THE PERSON (those marked `data-answers`: Connect, Connect
// there, Keep, Back to the app that asked) takes a press until all of
// them have stood where they are, in a window of the same size and
// scroll, for the library's `STANDING_MS`; any move, and any of them coming or going,
// starts that again for all of them.

/**
 * ADD A NETWORK: its address, look it up, confirm, Connect. Connect is
 * the relay app's own transaction, signed once by the account signed in.
 * A person another app sent here (that app's `request`, kept by the
 * plugin) is returned to it when it is done.
 */
export const AddNetwork = ({
    relay,
    signIn,
    address: asked = "",
    request = "",
    asAccount = "",
    switchTo,
    host = window.location.host,
    framed = window.top !== window,
    go = (href: string) => window.location.assign(href),
}: {
    relay: Relay;
    signIn: () => void;
    address?: string;
    request?: string;
    /** The account another app's request was made as (a hint from the address), and how this app is opened as it. */
    asAccount?: string;
    switchTo?: (account: string) => void;
    host?: string;
    framed?: boolean;
    /** Returns the person to the page of the app that sent them. */
    go?: (href: string, app: string, path: string) => void;
}) => {
    const user = useUser(relay);
    /** The page's own box, and the watch of where its answering buttons stand; `live`: they have stood for the moment. */
    const pane = useRef<HTMLDivElement>(null);
    const stood = useRef<Standing | null>(null);
    const [live, setLive] = useState(false);
    useEffect(() => {
        const watch = standing(
            () => Array.from(pane.current?.querySelectorAll<HTMLElement>("[data-answers]") ?? []),
            STANDING_MS,
            // (Moved: held. Stood for the moment: live again, where nothing else holds them.)
            (edge) => setLive(edge === "still"),
        );
        stood.current = watch;
        return () => {
            stood.current = null;
            watch.stop();
        };
    }, []);
    // (Drawn: a look, from where the buttons now stand. One that has just come on screen has moved.)
    useLayoutEffect(() => stood.current?.look());
    /**
     * A PRESS on a button that does something: taken only if the buttons
     * have stood where they are for the moment, looked at here, at the
     * press, since a move can come in the same instant and before any
     * event of it. Otherwise they are drawn held, and nothing is done.
     */
    const pressed = (run: () => void) => () => {
        if (!stood.current?.still()) return setLive(false);
        run();
    };
    const [address, setAddress] = useState(asked);
    const [bad, setBad] = useState("");
    const [looking, setLooking] = useState(false);
    const [found, setFound] = useState<Found | null>(null);
    const [busy, setBusy] = useState(false);
    const [made, setMade] = useState<Made | null>(null);
    /** The other direction, in the same visit: this network's own word (read once Connect is done), and how far it is. */
    const [own, setOwn] = useState<Own | null>(null);
    const [there, setThere] = useState<"" | "busy" | "done">("");
    const [thereBad, setThereBad] = useState("");
    useEffect(() => {
        if (!made) return;
        let on = true;
        relay
            .own()
            .then((got) => on && setOwn(got))
            .catch(() => undefined);
        return () => {
            on = false;
        };
    }, [made, relay]);
    /** The network's profile kept here, in one press: "" not asked, then how far. */
    const [kept, setKept] = useState<"" | "busy" | "done">("");
    const [keptBad, setKeptBad] = useState("");
    const keep = () => {
        if (!made || kept === "busy") return;
        setKept("busy");
        setKeptBad("");
        relay
            .keep(made.channel)
            .then(() => setKept("done"))
            .catch((error: unknown) => {
                setKept("");
                setKeptBad(/^not-allowed/.test(String((error as Error)?.message ?? "")) && found ? W.cannotKeep(found.address) : W.plain(error));
            });
    };
    const connectThere = () => {
        if (!found || !own || there === "busy") return;
        setThere("busy");
        setThereBad("");
        relay
            .connectThere(found, own)
            .then(() => setThere("done"))
            .catch((error: unknown) => {
                setThere("");
                setThereBad(error instanceof NoAnswer ? (error.kind === "blocked" ? W.BLOCKED : error.kind === "closed" ? W.closedEarly(found.address) : W.plain(error)) : W.plain(error));
            });
    };
    /** The app that sent the person here, by its request. */
    const [from, setFrom] = useState<{ app: string } | null>(null);

    const lookUp = useCallback(
        (text: string) => {
            const to = addressOf(text);
            setFound(null);
            setMade(null);
            if (!to) return setBad(W.NOT_AN_ADDRESS);
            if (to === thisNetwork(host)) return setBad(W.OWN_ADDRESS);
            setBad("");
            setLooking(true);
            relay
                .lookUp(to)
                .then(setFound)
                .catch((error: unknown) =>
                    setBad(
                        error instanceof NoAnswer
                            ? error.kind === "blocked"
                                ? W.BLOCKED
                                : error.kind === "closed"
                                  ? W.closedEarly(to)
                                  : W.notFoundAt(to)
                            : W.plain(error),
                    ),
                )
                .finally(() => setLooking(false));
        },
        [relay, host],
    );
    // ANOTHER APP'S REQUEST: what it asked for is in relay's own record, by the id in this page's address. The
    // address is filled in; looking it up opens that network's window, which takes the person's press.
    useEffect(() => {
        if (user === undefined || !request) return;
        void relay.wanted(request).then((wanted) => {
            if (!wanted) return;
            setAddress(wanted.address);
            setFrom(wanted.app ? { app: wanted.app } : null);
        });
    }, [user === undefined, request, relay]); // eslint-disable-line react-hooks/exhaustive-deps

    const connect = () => {
        if (!found || busy) return;
        setBusy(true);
        setBad("");
        relay
            .connect(found)
            .then(setMade)
            .catch((error: unknown) => setBad(W.plain(error)))
            .finally(() => setBusy(false));
    };
    const goBack = () => {
        if (!from) return;
        // (The request is closed by the plugin, and the host returns the person; where it does not, the plugin says the path.)
        void relay
            .finish(request)
            .then((path) => path && go(`https://${from.app}.${thisNetwork(host)}${path}`, from.app, path))
            .catch((error: unknown) => setBad(W.plain(error)));
    };

    return (
        <Shell back>
            <div className="space-y-4" data-testid="add-page" ref={pane}>
                <h1 className="text-2xl font-semibold tracking-tight">{W.ADD_TITLE}</h1>
                {from && !made && !found?.connected && (
                    <p className="text-muted-foreground text-sm" data-testid="asked-by">
                        {W.askedBy(W.appName(from.app))}
                    </p>
                )}
                {user === "" ? (
                    // AN ACCOUNT CONNECTS A NETWORK, and another app's request is read as the account it was made as: first.
                    <p className="bg-card flex flex-wrap items-center gap-2 rounded-2xl border p-4 text-sm sm:p-5" data-testid="add-signed-out">
                        <Button type="button" onClick={signIn} data-testid="add-sign-in" data-dock-hide>
                            {W.SIGN_IN}
                        </Button>
                        {W.SIGN_IN_TO_ADD}
                    </p>
                ) : user && asAccount && asAccount !== user && !framed ? (
                    <p className="bg-card flex flex-wrap items-center gap-3 rounded-2xl border p-4 text-sm sm:p-5" data-testid="add-other-account">
                        {W.askedAs(asAccount, user)}
                        {switchTo && (
                            <Button type="button" onClick={() => switchTo(asAccount)} data-testid="add-switch">
                                {W.openAs(asAccount)}
                            </Button>
                        )}
                    </p>
                ) : user ? (
                    <form
                        className="bg-card space-y-2 rounded-2xl border p-4 sm:p-5"
                        data-testid="add-form"
                        onSubmit={(event) => {
                            event.preventDefault();
                            lookUp(address);
                        }}
                    >
                        <Label htmlFor="add-address">{W.ADDRESS_LABEL}</Label>
                        <div className="flex flex-wrap gap-2">
                            <Input
                                id="add-address"
                                className="max-w-sm"
                                value={address}
                                onChange={(event) => setAddress(event.target.value)}
                                placeholder={W.ADDRESS_PLACEHOLDER}
                                autoCapitalize="none"
                                autoComplete="off"
                                spellCheck={false}
                                data-testid="add-address"
                            />
                            <Button type="submit" variant={found ? "outline" : "default"} disabled={looking} data-testid="look-up">
                                {looking ? W.LOOKING : W.LOOK_UP}
                            </Button>
                        </div>
                        {looking && (
                            <p className="text-muted-foreground text-sm" role="status" data-testid="add-looking">
                                {framed ? W.openInBar(addressOf(address) ?? address) : W.opening(addressOf(address) ?? address)}
                            </p>
                        )}
                        {bad && (
                            <p role="alert" className="text-destructive text-sm" data-testid="add-bad">
                                {bad}
                            </p>
                        )}
                    </form>
                ) : null}

                {found && !made && (
                    <section className="bg-card space-y-4 rounded-2xl border p-4 sm:p-5" data-testid="add-found">
                        <h2 className="text-muted-foreground text-sm font-medium">
                            {W.FOUND_TITLE}
                            <Help about="Before you connect">{W.FOUND_HELP}</Help>
                        </h2>
                        <div className="flex items-start gap-3">
                            <Mark name={W.foundName(found)} chain={found.chain} large />
                            <div className="min-w-0 space-y-0.5">
                                <p className="text-xl font-semibold" data-testid="found-name">
                                    {W.foundName(found)}
                                </p>
                                <p className="font-mono text-sm" data-testid="found-address">
                                    {found.address}
                                </p>
                                <p className="text-muted-foreground text-sm" data-testid="found-secured">
                                    {W.securedOf(found)}
                                </p>
                            </div>
                        </div>
                        {found.thisNetwork || found.connected ? (
                            <p className="flex flex-wrap items-center gap-3 text-sm font-medium" data-testid="found-known">
                                {found.thisNetwork ? W.ITSELF : W.ALREADY}
                                {found.connected && from && (
                                    <Button type="button" size="sm" onClick={pressed(goBack)} disabled={!live} data-answers="" data-testid="go-back">
                                        {W.backTo(W.appName(from.app))}
                                    </Button>
                                )}
                            </p>
                        ) : (
                            <Button type="button" size="lg" onClick={pressed(connect)} disabled={busy || !live} data-answers="" data-testid="connect">
                                {busy ? W.CONNECTING : W.CONNECT}
                            </Button>
                        )}
                    </section>
                )}

                {made && (
                    <section className="space-y-3 rounded-2xl border border-emerald-300 bg-emerald-50 p-4 sm:p-5 dark:border-emerald-900 dark:bg-emerald-950" data-testid="add-done" data-usable={made.usable ? "true" : "false"}>
                        <p className="text-base font-semibold" role="status" data-testid="done-text">
                            {there === "done" ? W.bothWays(made.name || found?.address || "") : made.usable ? W.connectedNow(made.name || found?.address || "") : W.connectedNotReady(made.name || found?.address || "")}
                        </p>
                        <p className="flex flex-wrap items-center gap-3">
                            {/* BOTH SIDES IN ONE VISIT: that network's window, where the person (with an account there) presses Connect. */}
                            {found && there !== "done" && (
                                <Button type="button" variant={from ? "outline" : "default"} onClick={pressed(connectThere)} disabled={!own || there === "busy" || !live} data-answers="" data-testid="connect-there">
                                    {there === "busy" ? W.CONNECTING_THERE : W.connectThere(made.name || found.address)}
                                </Button>
                            )}
                            {from && (
                                <Button type="button" variant={there === "done" ? "default" : "outline"} onClick={pressed(goBack)} disabled={!live} data-answers="" data-testid="go-back">
                                    {W.backTo(W.appName(from.app))}
                                </Button>
                            )}
                            <a href="/" className="text-sm underline underline-offset-2" data-testid="see-all">
                                {W.SEE_ALL}
                            </a>
                        </p>
                        {/* ITS PROFILE KEPT HERE, in one press: then everyone on this network sees its name, description and icon. */}
                        {found && made.hasProfile && (
                            <p className="flex flex-wrap items-center gap-3 text-sm" data-testid="keep-profile">
                                {kept === "done" ? (
                                    <span role="status" data-testid="kept">
                                        {W.KEPT}
                                    </span>
                                ) : (
                                    <>
                                        <Button type="button" variant="outline" size="sm" onClick={pressed(keep)} disabled={kept === "busy" || !live} data-answers="" data-testid="keep">
                                            {kept === "busy" ? W.KEEPING : W.keepProfile(made.name || found.address)}
                                        </Button>
                                        <span className="text-muted-foreground">{W.KEEP_LINE}</span>
                                    </>
                                )}
                            </p>
                        )}
                        {keptBad && (
                            <p role="alert" className="text-destructive text-sm" data-testid="keep-bad">
                                {keptBad}
                            </p>
                        )}
                        {thereBad && (
                            <p role="alert" className="text-destructive text-sm" data-testid="there-bad">
                                {thereBad}
                            </p>
                        )}
                        {found && there !== "done" && (
                            <p className="text-sm" data-testid="other-way">
                                {W.otherWay(made.name || found.address)}{" "}
                                {/* (That network's own Add page, this network's address filled in: a tab of its own; the dock opens it.) */}
                                <a href={`https://relay.${found.address}/add?${new URLSearchParams({ address: thisNetwork(host) })}`} target="_blank" rel="noreferrer" className="underline underline-offset-2" data-testid="other-way-link">
                                    {W.otherWayLink(found.address)} ›
                                </a>
                            </p>
                        )}
                    </section>
                )}
            </div>
        </Shell>
    );
};
