import { type FormEvent, useCallback, useEffect, useId, useState } from "react";
import { Link } from "react-router-dom";

import { serversQuery } from "@/generated/servers.pql";
import { walletQuery } from "@/generated/wallet.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useSession } from "@/hooks/use-session";
import { BRING_IN_PHRASE, SHOW_PHRASE, refusalOf, serversNext, serversOwn, serversPick, walletOpen, walletRead, walletTicket } from "@/lib/plugin";
import { VAULT_READY, networkText, nodeQuiet, walletText } from "@/lib/words";

import { BeaconNodes } from "@/components/beacon-nodes";
import { NotAllowed } from "@/components/not-allowed";
import { Failed, Info, OwnTab } from "@/components/ui";
import { VaultNote } from "@/components/vault-note";

const NO_VARIABLES = {};

/**
 * SETTINGS: the Ethereum node the wallet asks, the beacon node a person's
 * own proof of a deposit asks (components/beacon-nodes.tsx), and the
 * wallet's keys. Everything shown is the answer of live queries of the
 * plugin (the nodes; the beacon nodes; the wallet, for the vault and the
 * wallets in it), and every choice is one of the plugin's intents: the
 * screen keeps none of them.
 *
 * A NODE'S STATE IS AS OF WHEN IT WAS LAST ASKED: nothing here asks a node
 * to see whether it answers. The vault is asked when the screen is opened
 * and when the person comes back to it (`wallet_open`), which is how the
 * wallets in it are listed.
 */
export const SettingsScreen = () => {
    const { plugin, account, signIn, onFront, vaultPages, times } = useSession();
    const shown = useLiveQuery(plugin, "servers", serversQuery, account ? NO_VARIABLES : undefined, account ?? null);
    const keys = useLiveQuery(plugin, "wallet", walletQuery, account ? NO_VARIABLES : undefined, account ?? null);
    const id = useId();
    // What is typed as the person's own node; undefined: as the plugin holds it.
    const [typed, setTyped] = useState<string>();
    // Why the plugin did not do what was asked, in its words.
    const [refusal, setRefusal] = useState<string>();
    // A ticket the plugin gave for the vault's own page, until the person goes there or comes back.
    const [ticket, setTicket] = useState<{ kind: "export" | "import"; ticket: string }>();

    const done = useCallback((call: Promise<unknown>) => {
        setRefusal(undefined);
        return call.catch((error) => setRefusal(refusalOf(error)));
    }, []);
    const arrive = useCallback(() => {
        if (!account) return;
        setTicket(undefined);
        void done(walletOpen(plugin, account));
    }, [plugin, account, done]);
    useEffect(() => {
        arrive();
        return onFront(arrive);
    }, [arrive, onFront]);

    if (account === null)
        return (
            <>
                <div className="card">
                    <div className="row" data-testid="sign-in">
                        <div className="nm">Sign in to choose the Ethereum node your wallet asks, and to see its keys.</div>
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
                <AboutLink />
            </>
        );
    if (!shown.data || !account)
        return shown.error ? (
            <Failed words={shown.error} onRead={shown.retry} />
        ) : (
            <p className="quiet" aria-busy="true">
                Reading your settings…
            </p>
        );
    const servers = shown.data.servers;
    const wallet = keys.data?.wallet;
    if (!servers)
        return (
            <>
                {shown.error ? (
                    <Failed words={shown.error} onRead={shown.retry} />
                ) : (
                    <p className="note" data-testid="no-wallet">
                        The bridge is not set up on this network, and it is the bridge that says which Ethereum network your wallet is on.
                    </p>
                )}
                <AboutLink />
            </>
        );

    const own = typed ?? (servers.own ? `https://${servers.own}` : "");
    const save = (event: FormEvent) => {
        event.preventDefault();
        void done(serversOwn(plugin, account, own.trim()).then(() => setTyped(undefined)));
    };
    const askTicket = (kind: "export" | "import") => {
        setTicket(undefined);
        void done(walletTicket(plugin, account, kind === "export" ? SHOW_PHRASE : BRING_IN_PHRASE).then((said) => setTicket({ kind, ticket: said })));
    };
    const ready = wallet?.vault === VAULT_READY;

    return (
        <>
            {shown.error && <Failed words={shown.error} onRead={shown.retry} />}
            <h2>
                <span>Ethereum node</span>
                <Info to="/about#nodes" label="About the Ethereum node">
                    Where what you hold is read and what you send goes out. It sees your address. It cannot move your coins.
                </Info>
                <span className="aside" data-testid="network">
                    {networkText(servers.chainId)}
                </span>
            </h2>
            {refusal && (
                <p className="note bad" role="alert" data-testid="settings-refused">
                    {refusal}
                </p>
            )}
            <div className="card" role="radiogroup" aria-label="The node asked first" data-testid="nodes">
                {servers.servers.map((node) => (
                    <label className="row pick" key={node.address} data-testid="node" data-address={node.address} data-allowed={`${node.allowed}`} data-answering={`${node.answering}`}>
                        <input type="radio" name={`${id}-node`} checked={node.picked} onChange={() => void done(serversPick(plugin, account, node.address))} />
                        <div className="nm">
                            <b className="hex">{node.address}</b>
                            <span className="chip">{node.own ? "your own" : "built in"}</span>
                            <small data-testid="node-said">{node.said || nodeQuiet(node, times)}</small>
                        </div>
                    </label>
                ))}
                {servers.servers.length === 0 && (
                    <div className="row">
                        <div className="nm">
                            <small data-testid="no-nodes">No node is built in for {networkText(servers.chainId)}. Give your own.</small>
                        </div>
                    </div>
                )}
            </div>
            <NotAllowed nodes={servers.servers} onAllowed={() => void done(walletRead(plugin, account))} />
            <form onSubmit={save} data-testid="own">
                <label htmlFor={`${id}-own`}>Your own</label>
                <input
                    id={`${id}-own`}
                    inputMode="url"
                    autoComplete="off"
                    autoCapitalize="off"
                    spellCheck={false}
                    placeholder="https://…"
                    value={own}
                    onChange={(event) => setTyped(event.target.value)}
                    data-testid="own-address"
                />
                <div className="bar">
                    <button type="submit" className="b q" data-testid="own-save">
                        Use it
                    </button>
                    {servers.own && (
                        <button type="button" className="b q" onClick={() => void done(serversOwn(plugin, account, "").then(() => setTyped(undefined)))} data-testid="own-remove">
                            Remove it
                        </button>
                    )}
                </div>
            </form>
            <label className="tog">
                <input type="checkbox" checked={servers.next} onChange={() => void done(serversNext(plugin, account, !servers.next))} data-testid="next" />
                <span>Use the next one when one stops answering</span>
            </label>

            <BeaconNodes account={account} />

            <h2>
                <span>Keys</span>
                <Info to="/about#keys" label="About the keys">
                    In your vault on this device. The recovery words are shown and typed only on the vault&apos;s own page, never here.
                </Info>
            </h2>
            {keys.error && <Failed words={keys.error} onRead={keys.retry} />}
            {wallet && <VaultNote wallet={wallet} from="/settings" onAsk={arrive} />}
            <div className="card" role="radiogroup" aria-label="The wallet shown" data-testid="wallets">
                {wallet?.wallets.map((name) => (
                    <label className="row pick" key={name} data-testid="wallet-name" data-name={name}>
                        <input type="radio" name={`${id}-wallet`} checked={name === wallet.shown} onChange={() => void done(walletOpen(plugin, account, name, 0))} />
                        <div className="nm">
                            <b>{walletText(name)}</b>
                            {name === wallet.shown && (
                                <small data-testid="wallet-addresses">
                                    {wallet.addresses.length} {wallet.addresses.length === 1 ? "address" : "addresses"}
                                </small>
                            )}
                        </div>
                    </label>
                ))}
                {!wallet?.wallets.length && (
                    <div className="row">
                        <div className="nm">
                            <small data-testid="no-wallets">The wallets in your vault show here once it is open.</small>
                        </div>
                    </div>
                )}
            </div>
            <div className="bar">
                <button type="button" className="b q" disabled={!ready} onClick={() => wallet && void done(walletOpen(plugin, account, wallet.shown, 1))} data-testid="more-addresses">
                    Another address
                </button>
                <button type="button" className="b q" disabled={!ready} onClick={() => askTicket("export")} data-testid="show-phrase">
                    Show the recovery phrase
                </button>
                <button type="button" className="b q" disabled={!ready} onClick={() => askTicket("import")} data-testid="bring-phrase">
                    Bring in a phrase
                </button>
            </div>
            {ticket && (
                <div className="note" role="status" data-testid="vault-page" data-kind={ticket.kind}>
                    <span>{ticket.kind === "export" ? "Your vault's own page shows it, after your passkey." : "Your vault's own page takes it in. Nothing is typed here."}</span>
                    <OwnTab href={vaultPages.ticket(account, ticket.kind, ticket.ticket, "/settings")} testId="open-vault-page">
                        Open the vault&apos;s page
                    </OwnTab>
                </div>
            )}
            <AboutLink />
        </>
    );
};

/** About is not one of the page's places any more: it is reached from here, and from every "i". */
const AboutLink = () => (
    <div className="bar">
        <Link className="b q" to="/about" data-testid="open-about">
            About the bridge and the wallet
        </Link>
    </div>
);
