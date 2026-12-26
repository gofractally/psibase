import { type FormEvent, useId, useState } from "react";

import { beaconsQuery } from "@/generated/beacons.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useSession } from "@/hooks/use-session";
import { beaconsNext, beaconsOwn, beaconsPick, depositRead, refusalOf } from "@/lib/plugin";
import { networkText, nodeQuiet } from "@/lib/words";

import { NotAllowed } from "@/components/not-allowed";
import { Failed, Info } from "@/components/ui";

const NO_VARIABLES = {};

/**
 * THE BEACON NODES, in Settings: the second kind of host outside the
 * network this app asks. A beacon node is asked what Ethereum has made
 * final when the person brings a deposit over themselves; an Ethereum node
 * proves no finality, so the two lists are apart. As the list of Ethereum
 * nodes: the ones the app names and the person's own, which is asked
 * first, whether the next is asked, and each node's state AS IT WAS WHEN
 * LAST ASKED, in the plugin's words (not allowed; not answering, and why).
 * Nothing here asks a node to see whether it answers. Every choice is an
 * intent of the plugin's; allowing a host is Home's to ask.
 */
export const BeaconNodes = ({ account }: { account: string }) => {
    const { plugin, times } = useSession();
    const shown = useLiveQuery(plugin, "beacons", beaconsQuery, NO_VARIABLES, account);
    const id = useId();
    // What is typed as the person's own beacon node; undefined: as the plugin holds it.
    const [typed, setTyped] = useState<string>();
    const [refusal, setRefusal] = useState<string>();
    const done = (call: Promise<unknown>) => {
        setRefusal(undefined);
        return call.catch((error) => setRefusal(refusalOf(error)));
    };
    const beacons = shown.data?.beacons;
    if (!beacons) return shown.error ? <Failed words={shown.error} onRead={shown.retry} /> : null;
    const own = typed ?? (beacons.own ? `https://${beacons.own}` : "");
    const save = (event: FormEvent) => {
        event.preventDefault();
        void done(beaconsOwn(plugin, account, own.trim()).then(() => setTyped(undefined)));
    };
    return (
        <>
            {shown.error && <Failed words={shown.error} onRead={shown.retry} />}
            <h2>
                <span>Beacon node</span>
                <Info to="/about#beacons" label="About the beacon node">
                    Asked what Ethereum has made final, when you bring a deposit over yourself. It is not told your account or your deposit; like any server you reach, it sees your device&apos;s internet address. What it answers is checked here and by this network.
                </Info>
            </h2>
            {refusal && (
                <p className="note bad" role="alert" data-testid="beacons-refused">
                    {refusal}
                </p>
            )}
            <div className="card" role="radiogroup" aria-label="The beacon node asked first" data-testid="beacons">
                {beacons.servers.map((node) => (
                    <label className="row pick" key={node.address} data-testid="beacon" data-address={node.address} data-allowed={`${node.allowed}`} data-answering={`${node.answering}`}>
                        <input type="radio" name={`${id}-beacon`} checked={node.picked} onChange={() => void done(beaconsPick(plugin, account, node.address))} />
                        <div className="nm">
                            <b className="hex">{node.address}</b>
                            <span className="chip">{node.own ? "your own" : "built in"}</span>
                            <small data-testid="beacon-said">{node.said || nodeQuiet(node, times)}</small>
                        </div>
                    </label>
                ))}
                {beacons.servers.length === 0 && (
                    <div className="row">
                        <div className="nm">
                            <small data-testid="no-beacons">No beacon node is built in for {networkText(beacons.chainId)}. Give your own.</small>
                        </div>
                    </div>
                )}
            </div>
            <NotAllowed nodes={beacons.servers} onAllowed={() => void done(depositRead(plugin, account))} testId="beacons-not-allowed" />
            <form onSubmit={save} data-testid="beacon-own">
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
                    data-testid="beacon-own-address"
                />
                <div className="bar">
                    <button type="submit" className="b q" data-testid="beacon-own-save">
                        Use it
                    </button>
                    {beacons.own && (
                        <button type="button" className="b q" onClick={() => void done(beaconsOwn(plugin, account, "").then(() => setTyped(undefined)))} data-testid="beacon-own-remove">
                            Remove it
                        </button>
                    )}
                </div>
            </form>
            <label className="tog">
                <input type="checkbox" checked={beacons.next} onChange={() => void done(beaconsNext(plugin, account, !beacons.next))} data-testid="beacon-next" />
                <span>Use the next one when one stops answering</span>
            </label>
        </>
    );
};
