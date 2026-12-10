// THE BRIDGE'S FRONT PAGE, a network's own page, and "Add a network".
//
// The front page welcomes a person and shows what this network is
// connected to: one card for each other network, with what stands behind
// the connection and what has crossed. Everything shown of a network is
// what THIS network holds of it (the bridge's plugin's `networks`): its
// confirmed name, how far the connection is, the tokens and their totals.
// The address is this device's own record. NO PICTURE is fetched from
// another network: nothing confirms one, so a card's mark is made from
// the name.
//
// The words are in ../lib/portal-words.ts (one table); the addresses in
// ../lib/routes.ts. Links between the bridge's pages are plain links of
// this page's own origin: under the dock the frame moves within its app
// and the dock's address follows.
import type { ClientPluginState } from "@psibase/common-lib";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";

import { type Other, type Windows, otherWindow } from "@/lib/other";
import { type BridgePlugin, type Connected, type Network, type Offered, toPlugin } from "@/lib/plugin";
import * as W from "@/lib/portal-words";
import { ADD, HISTORY, SEND, addPath, networkPath } from "@/lib/routes";
import { newId, providerOf, readMessage } from "@/lib/talk";

import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/** This network's address as the person reached it: the bridge's host without its own name. */
export const thisDomain = (host: string) => host.split(".").slice(1).join(".");

/** Who is signed in: a name, "" for nobody, undefined while that is not known. */
const useUser = (plugin: BridgePlugin): string | undefined => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    useEffect(() => plugin.onState(setState), [plugin]);
    return state.status === "starting" ? undefined : (state.user ?? "");
};

/** The networks, read when the page opens, when who is signed in changes, and when the plugin says something changed. */
const useNetworks = (plugin: BridgePlugin, user: string | undefined) => {
    const [networks, setNetworks] = useState<Network[] | null>(null);
    const [failed, setFailed] = useState(false);
    const read = useCallback(() => {
        plugin
            .call("networks", {})
            .then((rows) => {
                setNetworks(rows);
                setFailed(false);
            })
            .catch(() => setFailed(true));
    }, [plugin]);
    useEffect(() => {
        if (user !== undefined) read();
    }, [user, read]);
    useEffect(() => plugin.on("transfers_changed", read), [plugin, read]);
    return { networks, failed };
};

const Shell = ({ children, back = false }: { children: ReactNode; back?: boolean }) => (
    <div className="bg-background text-foreground min-h-dvh">
        <main className="mx-auto w-full max-w-3xl space-y-5 p-3 [overflow-wrap:anywhere] sm:p-6" data-testid="portal">
            {back && (
                <p className="text-sm">
                    <a href="/" className="text-muted-foreground underline-offset-2 hover:underline" data-testid="back-home">
                        ‹ {W.BACK_TO_BRIDGE}
                    </a>
                </p>
            )}
            {children}
        </main>
    </div>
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
                <span className="text-muted-foreground mt-1 block text-sm" role="note" data-testid="help-text">
                    {children}
                </span>
            )}
        </>
    );
};

const Mark = ({ network }: { network: Network }) => (
    <span className="bg-muted flex size-11 shrink-0 items-center justify-center rounded-xl text-lg font-semibold" aria-hidden="true" data-testid="network-mark">
        {W.markOf(network)}
    </span>
);

/** What a network is, in three lines: its name, where this device reaches it, how far the connection is. */
const Identity = ({ network, large = false }: { network: Network; large?: boolean }) => (
    <div className="flex items-start gap-3">
        <Mark network={network} />
        <div className="min-w-0 flex-1 space-y-0.5">
            <p className={large ? "text-xl font-semibold" : "text-base font-semibold"} data-testid="network-name">
                {W.cardName(network)}
            </p>
            {W.reachedAt(network.provider) && network.name && (
                <p className="text-muted-foreground text-sm" data-testid="network-address">
                    {W.reachedAt(network.provider)}
                </p>
            )}
            <p className="text-sm" data-testid="network-status" data-status={network.status}>
                {W.statusOf(network)}
                <Help about="What this means">{W.statusHelp(network)}</Help>
            </p>
        </div>
    </div>
);

const sendTo = (network: Network) => `${SEND}?to=${encodeURIComponent(`@${network.provider}`)}`;

const Card = ({ network }: { network: Network }) => (
    <li className="bg-card space-y-3 rounded-xl border p-4 sm:p-5" data-testid="network-card" data-chain={network.chain}>
        <Identity network={network} />
        {network.same_name && (
            <p className="text-sm font-medium" data-testid="same-name">
                {W.SAME_NAME_WARNING}
            </p>
        )}
        {network.tokens.length > 0 && (
            <ul className="space-y-1 text-sm" data-testid="network-tokens">
                {network.tokens.slice(0, 4).map((token) => (
                    <li key={token.token} data-testid="network-token">
                        {W.tokenLine(token)}
                    </li>
                ))}
            </ul>
        )}
        <p className="text-muted-foreground text-sm" data-testid="network-transfers">
            {W.transfersLine(network)}
        </p>
        <div className="flex flex-wrap items-center gap-3">
            {W.canSend(network) && network.provider && (
                <Button asChild size="sm">
                    <a href={sendTo(network)} data-testid="card-send">
                        {W.SEND_BUTTON}
                    </a>
                </Button>
            )}
            <a href={networkPath(W.networkKey(network))} className="text-sm underline underline-offset-2" data-testid="card-details">
                {W.DETAILS} ›
            </a>
        </div>
    </li>
);

/** THE FRONT PAGE. */
export const Portal = ({ plugin, signIn, host = window.location.host }: { plugin: BridgePlugin; signIn: () => void; host?: string }) => {
    const user = useUser(plugin);
    const { networks, failed } = useNetworks(plugin, user);
    const [copied, setCopied] = useState(false);
    const address = user ? W.addressOf(user, thisDomain(host)) : "";
    const copy = () => {
        void navigator.clipboard?.writeText(address).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 2000);
        });
    };
    return (
        <Shell>
            <header className="flex flex-wrap items-start justify-between gap-3">
                <div className="space-y-1">
                    <h1 className="text-2xl font-semibold tracking-tight" data-testid="welcome">
                        {W.WELCOME}
                    </h1>
                    <p className="text-muted-foreground" data-testid="welcome-line">
                        {W.WELCOME_LINE}
                    </p>
                </div>
                <nav className="flex gap-2" aria-label="Bridge">
                    <Button asChild variant="outline" size="sm">
                        <a href={HISTORY} data-testid="to-history">
                            {W.HISTORY_BUTTON}
                        </a>
                    </Button>
                    <Button asChild size="sm">
                        <a href={SEND} data-testid="to-send">
                            {W.SEND_BUTTON}
                        </a>
                    </Button>
                </nav>
            </header>

            <section className="bg-card space-y-2 rounded-xl border p-4 sm:p-5" aria-label={W.YOUR_ADDRESS} data-testid="your-address">
                {user ? (
                    <>
                        <p className="text-muted-foreground text-sm">{W.YOUR_ADDRESS}</p>
                        <p className="flex flex-wrap items-center gap-3">
                            <span className="font-mono text-base font-medium" data-testid="address">
                                {address}
                            </span>
                            <Button type="button" variant="outline" size="sm" onClick={copy} data-testid="copy-address">
                                {copied ? W.COPIED : W.COPY}
                            </Button>
                        </p>
                        <p className="text-muted-foreground text-sm">{W.ADDRESS_HELP}</p>
                    </>
                ) : user === "" ? (
                    <p className="flex flex-wrap items-center gap-3 text-sm">
                        <Button type="button" size="sm" onClick={signIn} data-testid="portal-sign-in" data-dock-hide>
                            {W.SIGN_IN}
                        </Button>
                        {W.SIGN_IN_FOR_ADDRESS}
                    </p>
                ) : null}
            </section>

            <section className="space-y-3" aria-labelledby="networks-title" data-testid="networks" data-loaded={networks || failed ? "true" : "false"}>
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <h2 id="networks-title" className="text-lg font-semibold" data-testid="networks-title">
                        {W.connectedTitle(networks?.length ?? 0)}
                    </h2>
                    <Button asChild variant="outline" size="sm">
                        <a href={ADD} data-testid="add-network">
                            {W.ADD_BUTTON}
                        </a>
                    </Button>
                </div>
                {failed && (
                    <p role="alert" className="text-destructive text-sm" data-testid="networks-failed">
                        {W.COULD_NOT_READ}
                    </p>
                )}
                {networks && networks.length === 0 && (
                    <p className="bg-card rounded-xl border p-5 text-sm" data-testid="no-networks">
                        {W.NONE_YET}{" "}
                        <a href={ADD} className="underline underline-offset-2" data-testid="connect-first">
                            {W.CONNECT_FIRST}
                        </a>
                        .
                    </p>
                )}
                {networks && networks.length > 0 && (
                    <ul className="space-y-3">
                        {networks.map((network) => (
                            <Card key={network.chain} network={network} />
                        ))}
                    </ul>
                )}
            </section>
        </Shell>
    );
};

/** A NETWORK'S OWN PAGE: what its card has, and every token with its totals. */
export const NetworkPage = ({ plugin, name }: { plugin: BridgePlugin; name: string }) => {
    const user = useUser(plugin);
    const { networks, failed } = useNetworks(plugin, user);
    const network = networks ? W.findNetwork(networks, name) : undefined;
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
                        {network.same_name && (
                            <p className="rounded-lg border p-3 text-sm font-medium" data-testid="same-name">
                                {W.SAME_NAME_WARNING}
                            </p>
                        )}
                        <ul className="text-muted-foreground space-y-1 text-sm" data-testid="network-facts">
                            {W.confirmedOn(network) && <li>{W.confirmedOn(network)}</li>}
                            <li>{W.followed(network.changes)}</li>
                            {W.lastUpdate(network) && <li data-testid="last-update">{W.lastUpdate(network)}</li>}
                            {!network.provider && <li>{W.NO_ADDRESS_HERE}</li>}
                            <li>{W.transfersLine(network)}</li>
                        </ul>
                        {W.canSend(network) && network.provider && (
                            <Button asChild size="sm">
                                <a href={sendTo(network)} data-testid="network-send">
                                    {W.SEND_BUTTON}
                                </a>
                            </Button>
                        )}
                        {network.status === "proposed" && network.provider && (
                            <p className="text-sm" data-testid="what-next">
                                {W.WHAT_NEXT(network.provider)}
                            </p>
                        )}
                        {network.tokens.length > 0 && (
                            <div className="overflow-x-auto rounded-xl border">
                                <table className="w-full text-left text-sm" data-testid="token-table">
                                    <thead className="text-muted-foreground">
                                        <tr>
                                            {Object.values(W.TABLE).map((head) => (
                                                <th key={head} scope="col" className="p-3 font-medium">
                                                    {head}
                                                </th>
                                            ))}
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {network.tokens.map((token) => (
                                            <tr key={token.token} className="border-t align-top" data-testid="token-row" data-token={String(token.token)}>
                                                <th scope="row" className="p-3 font-medium">
                                                    {token.token_name}
                                                </th>
                                                <td className="p-3">{W.directionOf(token)}</td>
                                                <td className="p-3">{W.issuerThere(token)}</td>
                                                <td className="p-3">{W.standingOf(token)}</td>
                                                <td className="p-3">
                                                    {W.movedOf(token)}
                                                    {W.todayLine(token) && <span className="text-muted-foreground block">{W.todayLine(token)}</span>}
                                                </td>
                                                <td className="p-3">{W.transfersOf(token)}</td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        )}
                    </>
                )}
            </div>
        </Shell>
    );
};

type Found = { domain: string; claim: Uint8Array; nameProof: Uint8Array; offered: Offered };

/**
 * ADD A NETWORK, in three steps: where it is; whether it is the one
 * meant; connect. The other network is asked which it is through its own
 * bridge's window (the dock opens it where this page is framed), which
 * hands over what this network's relay then checks. ONE transaction here,
 * the signed-in account's; its actions are the relay app's own.
 */
export const AddNetwork = ({
    plugin,
    windows,
    signIn,
    framed = window.top !== window,
    domain: asked = "",
    host = window.location.host,
}: {
    plugin: BridgePlugin;
    windows: Windows;
    signIn: () => void;
    framed?: boolean;
    domain?: string;
    host?: string;
}) => {
    const user = useUser(plugin);
    const [domain, setDomain] = useState(asked);
    const [said, setSaid] = useState<{ text: string; bad: boolean } | null>(null);
    const [found, setFound] = useState<Found | null>(null);
    const [busy, setBusy] = useState(false);
    const [done, setDone] = useState<Connected | null>(null);
    const other = useRef<Other | null>(null);
    useEffect(() => {
        const made = otherWindow(windows);
        other.current = made;
        return () => made.stop();
    }, [windows]);

    const lookUp = () => {
        const to = providerOf(domain);
        setFound(null);
        setDone(null);
        if (!to) return setSaid({ text: W.NOT_AN_ADDRESS, bad: true });
        if (to === thisDomain(host)) return setSaid({ text: W.OWN_ADDRESS, bad: true });
        const window_ = other.current;
        if (!window_) return;
        if (!window_.open(to, undefined, () => setSaid({ text: W.windowGone(to), bad: true }))) return setSaid({ text: W.NO_WINDOW, bad: true });
        const question = { bridge: 1 as const, type: "network" as const, id: newId() };
        if (!readMessage(question)) return;
        setSaid({ text: framed ? `${W.openInBarToLookUp(to)} ${W.lookingUp(to)}` : W.lookingUp(to), bad: false });
        window_.which(question, (offer) => {
            // (Bytes, as the other network's window handed them over; text only at the plugin's door.)
            const [claim, nameProof] = [offer.claim, offer.name];
            plugin
                .call("offered", { claim: toPlugin(claim) })
                .then((offered) => {
                    // (What it says its id is and what its proof is of must agree: one network, not two.)
                    if (offered.chain !== offer.chain) return setSaid({ text: W.noAnswer(to), bad: true });
                    setFound({ domain: to, claim, nameProof, offered });
                    setSaid(null);
                })
                .catch((error: unknown) => setSaid({ text: (error as Error)?.message ?? W.noAnswer(to), bad: true }));
        });
    };

    const connect = () => {
        if (!found || busy) return;
        setBusy(true);
        setSaid(null);
        plugin
            .call("connect", { claim: toPlugin(found.claim), name_proof: toPlugin(found.nameProof), provider: found.domain })
            .then(setDone)
            .catch((error: unknown) => {
                const text = (error as Error)?.message ?? "";
                // (A relay app that cannot do this yet answers that it has no such call: said plainly.)
                setSaid({ text: /register_from|no such|unknown method|not found/i.test(text) ? W.CANNOT_CONNECT_YET : text.replace(/^[a-z-]+: /, ""), bad: true });
            })
            .finally(() => setBusy(false));
    };

    const known = found ? W.alreadyKnown(found.offered) : "";
    return (
        <Shell back>
            <div className="space-y-5" data-testid="add-page">
                <header className="space-y-1">
                    <h1 className="text-2xl font-semibold tracking-tight">{W.ADD_TITLE}</h1>
                    <p className="text-muted-foreground">{W.ADD_INTRO}</p>
                </header>

                <section className="bg-card space-y-3 rounded-xl border p-4 sm:p-5" data-testid="add-step-1">
                    <h2 className="text-base font-semibold">{W.STEP_1}</h2>
                    <form
                        className="space-y-2"
                        onSubmit={(event) => {
                            event.preventDefault();
                            lookUp();
                        }}
                    >
                        <Label htmlFor="add-domain">{W.DOMAIN_LABEL}</Label>
                        <div className="flex flex-wrap gap-2">
                            <Input
                                id="add-domain"
                                className="max-w-sm"
                                value={domain}
                                onChange={(event) => setDomain(event.target.value)}
                                placeholder={W.DOMAIN_PLACEHOLDER}
                                autoCapitalize="none"
                                autoComplete="off"
                                spellCheck={false}
                                data-testid="add-domain"
                            />
                            <Button type="submit" data-testid="look-up">
                                {W.LOOK_UP}
                            </Button>
                        </div>
                        <p className="text-muted-foreground text-sm">{W.DOMAIN_HELP}</p>
                    </form>
                    {said && (
                        <p role={said.bad ? "alert" : "status"} className={said.bad ? "text-destructive text-sm" : "text-sm text-emerald-700 dark:text-emerald-400"} data-testid="add-said" data-bad={said.bad ? "true" : "false"}>
                            {said.text}
                        </p>
                    )}
                </section>

                {found && !done && (
                    <section className="bg-card space-y-3 rounded-xl border p-4 sm:p-5" data-testid="add-step-2">
                        <h2 className="text-base font-semibold">{W.STEP_2}</h2>
                        <p className="text-xl font-semibold" data-testid="found-domain">
                            {found.domain}
                        </p>
                        <ul className="space-y-1 text-sm" data-testid="found-facts">
                            <li>{W.nameSaid(found.offered.name_here)}</li>
                            <li>{found.offered.any_one_producer ? W.SECURED.one : W.SECURED.many}</li>
                            <li>{W.changedSince(found.offered.changes)}</li>
                        </ul>
                        {known ? (
                            <p className="text-sm font-medium" data-testid="found-known">
                                {known}
                            </p>
                        ) : (
                            <>
                                <ul className="text-muted-foreground list-disc space-y-1 pl-5 text-sm" data-testid="found-checks">
                                    {W.CHECKS(found.domain).map((line) => (
                                        <li key={line}>{line}</li>
                                    ))}
                                </ul>
                                <h2 className="text-base font-semibold">{W.STEP_3}</h2>
                                {user ? (
                                    <Button type="button" onClick={connect} disabled={busy} data-testid="connect">
                                        {busy ? W.CONNECTING : W.CONNECT}
                                    </Button>
                                ) : (
                                    <p className="flex flex-wrap items-center gap-3 text-sm">
                                        <Button type="button" size="sm" onClick={signIn} data-testid="add-sign-in">
                                            {W.SIGN_IN}
                                        </Button>
                                        {W.SIGN_IN_TO_CONNECT}
                                    </p>
                                )}
                            </>
                        )}
                    </section>
                )}

                {done && found && (
                    <section className="bg-card space-y-3 rounded-xl border p-4 sm:p-5" data-testid="add-done">
                        <p className="text-sm font-medium text-emerald-700 dark:text-emerald-400" role="status" data-testid="connected-text">
                            {done.text}
                        </p>
                        <p className="text-muted-foreground text-sm">{W.WHAT_NEXT(found.domain)}</p>
                        <p className="flex flex-wrap items-center gap-4 text-sm">
                            {/* (The same three steps on that network, with this network's address filled in: a tab of its own.) */}
                            <a href={`https://bridge.${found.domain}${addPath(thisDomain(host))}`} target="_blank" rel="noreferrer" className="underline underline-offset-2" data-testid="finish-there">
                                {W.finishOn(found.domain)} ›
                            </a>
                            <a href="/" className="underline underline-offset-2" data-testid="see-it">
                                {W.SEE_IT}
                            </a>
                        </p>
                    </section>
                )}
            </div>
        </Shell>
    );
};
