import { useQuery } from "@tanstack/react-query";
import { CircleCheck, Hourglass } from "lucide-react";
import { useState } from "react";

import { InfoNote, Notice, PartHeading, Row } from "@/components/ui";

import { useBridge } from "@/hooks/use-bridge";
import { useOwnProofs } from "@/hooks/use-own-proofs";
import { useRelay } from "@/hooks/use-relay";
import { useWallet } from "@/hooks/use-wallet";
import { NETWORKS } from "@/lib/bitcoin/networks";
import { bridgeNetworkName } from "@/lib/bridge";
import { bridgePlugin } from "@/lib/bridge-plugin";
import { isMock } from "@/lib/keys-select";
import { MAX_HEADERS, backgroundText, missingHeaders } from "@/lib/proofs";
import { type Relay, blockProofText, headersKept, provableText, shortId } from "@/lib/relay";
import { dateTime, relativeTime } from "@/lib/words";

import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Switch } from "@shared/shadcn/ui/switch";

import { NoAccount } from "./home";

const headingClass = "text-muted-foreground text-xs font-semibold uppercase tracking-wider";

/**
 * YOUR PART: what the signed-in account brings here itself. Its own
 * deposits' proofs and its signed payments out (sent to Bitcoin, then
 * proven): each at a press on the Bridge screen, or by the page without
 * asking where the person switched that on here (hooks/use-own-proofs);
 * and, for whoever wants the relay current, the Bitcoin headers it lacks,
 * at a press. Bitcoin's newest block is asked of the wallet's own server,
 * as the wallet asks it everything else of Bitcoin.
 */
const YourPart = ({ relay }: { relay: Relay }) => {
    const { status, network, endpoints, proofs: source } = useWallet();
    const bridge = useBridge();
    const own = useOwnProofs();
    const account = status?.account ?? null;
    const tip = useQuery({
        queryKey: ["btc", "tip", network.id, endpoints],
        queryFn: () => source.tipHeight(),
        enabled: bridge.sameNetwork,
        staleTime: 20_000,
        refetchInterval: 60_000,
        retry: 1,
    });
    const [bringing, setBringing] = useState(false);
    const [said, setSaid] = useState<{ failed: boolean; text: string }>();
    const behind = tip.data === undefined ? undefined : Math.max(tip.data - relay.height, 0);

    // The headers the relay lacks, up to Bitcoin's newest block: one transaction's worth.
    const bring = async () => {
        if (tip.data === undefined) return;
        setSaid(undefined);
        setBringing(true);
        try {
            const missing = await missingHeaders(source, relay, tip.data);
            if ("wait" in missing) setSaid({ failed: true, text: missing.wait });
            else if (missing.headers.length === 0) setSaid({ failed: false, text: "The relay has every block your server has." });
            else setSaid({ failed: false, text: `${await bridgePlugin().callAs(account, "bring_headers", { headers: missing.headers })}.` });
        } catch (e) {
            setSaid({ failed: true, text: e instanceof Error ? e.message : String(e) });
        } finally {
            setBringing(false);
        }
    };

    return (
        <div data-testid="your-part">
            <div className="mt-8 flex items-center gap-1.5">
                <h3 className={headingClass}>Your part</h3>
                <InfoNote label="About your part" more="/about#relay" testId="your-part-info">
                    <p>
                        When a deposit of yours is deep enough on Bitcoin, you prove it here yourself, with any headers the
                        relay lacks, in one transaction signed as you. A payment out you start from here as soon as the
                        bridge allows (its batch is made), and once two signers have signed you send it to Bitcoin and prove
                        it the same way. None of it waits for anybody&apos;s relayer.
                    </p>
                    <p>
                        Each waits for your press on the Bridge screen, and each transaction uses your fuel. Switched on,
                        this page sends your proofs itself as soon as it can, without asking each time, while it is open.
                    </p>
                    <p>
                        Starting a payment out is separate: allow it, and this app starts each when its time comes, while it
                        is open. Home asks you once, tells you of each one sent, and keeps the setting (Background
                        transactions).
                    </p>
                    <p>Headers and proofs are read from your wallet&apos;s Bitcoin servers, and every one is checked on the chain.</p>
                </InfoNote>
            </div>
            <div className="mt-2 max-w-xl divide-y">
                <div className="flex items-center justify-between gap-4 py-2.5 text-sm">
                    <label htmlFor="own-proofs" className="text-muted-foreground">
                        Send my proofs without asking
                        <span className="block text-xs" data-testid="own-proofs-says">
                            {own.own ? "On: sent as soon as each can be made, while this page is open, on your fuel." : "Off: each waits for your press."}
                        </span>
                    </label>
                    <Switch id="own-proofs" checked={own.own} onCheckedChange={own.setOwn} data-testid="own-proofs" />
                </div>
                <div className="flex items-center justify-between gap-4 py-2.5 text-sm">
                    <span className="text-muted-foreground">
                        Start my payments out when they are due
                        <span className="block text-xs" data-testid="background-says">
                            {backgroundText(own.background, own.allowed)}
                        </span>
                    </span>
                    {!own.background && (
                        <Button variant="outline" size="sm" className="h-7 rounded-lg" onClick={own.allow} data-testid="allow-background">
                            Allow
                        </Button>
                    )}
                </div>
                {bridge.sameNetwork ? (
                    <>
                        <Row label="Bitcoin, as your server says">
                            <span data-testid="bitcoin-tip">
                                {tip.data !== undefined ? `block ${tip.data.toLocaleString("en")}` : tip.isError ? "could not be read" : "…"}
                            </span>
                        </Row>
                        <Row label="The relay">
                            <span data-testid="relay-behind">
                                {behind === undefined ? "…" : behind === 0 ? "has every block" : `${behind.toLocaleString("en")} block${behind === 1 ? "" : "s"} behind`}
                            </span>
                        </Row>
                    </>
                ) : (
                    <p className="text-muted-foreground py-2.5 text-sm" data-testid="your-part-other-network">
                        Your wallet is looking at {network.name}. Switch it to {bridge.network ? NETWORKS[bridge.network].name : bridgeNetworkName(relay.network)} to
                        bring headers or proofs.
                    </p>
                )}
            </div>
            {behind !== undefined && behind > 0 && (
                <Button variant="outline" className="mt-3 rounded-xl" onClick={() => void bring()} disabled={bringing} data-testid="bring-headers">
                    {bringing ? "Bringing…" : `Bring ${Math.min(behind, MAX_HEADERS)} header${Math.min(behind, MAX_HEADERS) === 1 ? "" : "s"}`}
                </Button>
            )}
            {said && (
                <Notice tone={said.failed ? "error" : "info"} className="mt-3 max-w-xl">
                    <span data-testid="bring-said">{said.text}</span>
                </Notice>
            )}
        </div>
    );
};

/**
 * THE RELAY SCREEN: the Bitcoin block headers this network has, as they
 * arrive, and which of them a proof may name. A deposit or a payout counts
 * here only by a proof against one of these headers, so this is what the
 * bridge knows of Bitcoin, and all it knows.
 *
 * Everything on it is ONE live query's answer (src/queries/relay.graphql):
 * the relay's own app says each block as the relay takes it, this app's
 * plugin hands it on, and the screen reads nothing and asks nothing again.
 */
export const RelayPage = () => {
    const bridge = useBridge();
    const { relay, answered, error, retry } = useRelay();
    const ready = bridge.overview?.bridge.ready;
    if (isMock()) return <NoAccount />;
    return (
        <section aria-labelledby="relay-heading" data-testid="relay-screen" className="px-5 pb-12 pt-6 lg:px-8">
            <PartHeading
                id="relay-heading"
                title="Relay"
                lede="the Bitcoin block headers this network has"
                info={
                    <InfoNote label="About the relay" more="/about#relay" testId="relay-info">
                        <p>
                            The relay keeps every Bitcoin block header from its trusted block on, and checks each one&apos;s
                            proof of work. A deposit or a payout counts here once a proof shows it in a block that is deep
                            enough.
                        </p>
                        <p>Anyone may bring a header or a proof; nobody&apos;s word is taken for either.</p>
                    </InfoNote>
                }
            />

            {error && !relay ? (
                <Notice
                    tone="error"
                    title="The relay could not be shown"
                    className="mt-4 max-w-xl"
                    action={
                        <Button variant="outline" onClick={retry} data-testid="relay-retry">
                            Try again
                        </Button>
                    }
                >
                    {error}
                </Notice>
            ) : ready === false ? (
                <p className="text-muted-foreground mt-4 text-sm" data-testid="relay-not-set-up">
                    The bridge is not set up on this network yet.
                </p>
            ) : !relay ? (
                <p className="text-muted-foreground mt-4 text-sm" aria-busy={!answered} data-testid="relay-waiting">
                    Waiting for the relay…
                </p>
            ) : (
                <>
                    <div className="mt-4 flex flex-wrap items-baseline gap-x-3 gap-y-1">
                        <span className="text-muted-foreground text-sm">Bitcoin block</span>
                        <span className="figures text-4xl font-semibold tracking-tight" data-testid="relay-height">
                            {relay.height.toLocaleString("en")}
                        </span>
                        <span className="text-muted-foreground text-sm" data-testid="relay-when">
                            {relay.time ? relativeTime(relay.time) : ""} on {bridgeNetworkName(relay.network)}
                        </span>
                        <span
                            className={cn(
                                "inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-xs font-medium",
                                relay.current ? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-300" : "bg-muted text-muted-foreground",
                            )}
                            data-testid="relay-current"
                            title={
                                relay.current
                                    ? "Each block is shown as the relay takes it."
                                    : "This is as of when the relay was last read: new blocks are not arriving here by themselves."
                            }
                        >
                            <span aria-hidden className={cn("size-1.5 rounded-full", relay.current ? "bg-emerald-500" : "bg-muted-foreground")} />
                            {relay.current ? "Live" : "As last read"}
                        </span>
                    </div>

                    {relay.paused && (
                        <Notice tone="warn" title="The relay is stopped" className="mt-4 max-w-xl">
                            {relay.reason || "No header is taken and no proof counts until it runs again."}
                        </Notice>
                    )}

                    <div className="mt-4 max-w-xl divide-y" data-testid="relay-figures">
                        <Row label="A proof may name">
                            <span data-testid="relay-provable">{provableText(relay)}</span>
                        </Row>
                        <Row label="Confirmations a proof needs">{relay.required}</Row>
                        <Row label="Headers kept">
                            <span data-testid="relay-kept">
                                {headersKept(relay).toLocaleString("en")}, from block {relay.first.toLocaleString("en")}
                            </span>
                        </Row>
                    </div>

                    <YourPart relay={relay} />

                    <h3 className={`${headingClass} mt-8`}>
                        Headers{" "}
                        <span className="ml-1 font-normal normal-case tracking-normal">
                            {relay.blocks.length < headersKept(relay) ? `the newest ${relay.blocks.length}` : "newest first"}
                        </span>
                    </h3>
                    {relay.blocks.length === 0 ? (
                        <p className="text-muted-foreground mt-2 text-sm">No header yet.</p>
                    ) : (
                        <ul className="mt-2 max-w-3xl divide-y" data-testid="relay-blocks">
                            {relay.blocks.map((block) => (
                                <li
                                    key={block.id}
                                    className="grid grid-cols-[5.5rem_1fr] items-baseline gap-x-4 gap-y-0.5 py-2.5 text-sm sm:grid-cols-[5.5rem_13rem_1fr_auto]"
                                    data-testid="relay-block"
                                    data-height={block.height}
                                    data-provable={block.provable}
                                >
                                    <span className="figures font-medium">{block.height.toLocaleString("en")}</span>
                                    <span className="text-muted-foreground font-mono text-[13px]" title={block.id}>
                                        {shortId(block.id)}
                                    </span>
                                    <span className="text-muted-foreground col-start-2 sm:col-start-auto" title={dateTime(block.time)}>
                                        {relativeTime(block.time)}
                                    </span>
                                    <span
                                        className={cn(
                                            "col-start-2 inline-flex items-center gap-1.5 sm:col-start-auto sm:justify-self-end",
                                            block.provable ? "text-emerald-700 dark:text-emerald-300" : "text-muted-foreground",
                                        )}
                                    >
                                        {block.provable ? <CircleCheck className="size-4 shrink-0" /> : <Hourglass className="size-4 shrink-0" />}
                                        {blockProofText(block, relay)}
                                    </span>
                                </li>
                            ))}
                        </ul>
                    )}
                </>
            )}
        </section>
    );
};
