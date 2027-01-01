import type { ReactNode } from "react";

import { AccountList, AccountName, ChangeWords, GoButton, Heading, Info, Reading, Soft, Step, Tile, Tiles, View } from "@/components/parts";
import { candidatesQuery } from "@/generated/candidates.pql";
import { decisionsQuery } from "@/generated/decisions.pql";
import { releasesQuery } from "@/generated/releases.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import type { Ctx } from "@/lib/ctx";
import { accountOf, count, nameOf, when } from "@/lib/words";

import { inOrder, mine } from "./decisions";
import { InForce } from "./producers";

const FORM = {
    bft: "BFT: the chain stays right even if fewer than a third of the producers lie or fail.",
    cft: "CFT: the chain keeps going while more than half the producers are up; it assumes none of them lies.",
};

export const Overview = ({ c }: { c: Ctx }) => {
    const producer = c.me.producer;
    const open = useLiveQuery(c.plugin, "decisions", decisionsQuery, producer ? {} : undefined, c.user);
    const offers = useLiveQuery(c.plugin, "candidates", candidatesQuery, {}, c.user);
    const releases = useLiveQuery(c.plugin, "releases", releasesQuery, producer ? {} : undefined, c.user);
    const network = c.network;
    if (!network)
        return (
            <View id="overview" title="Producers">
                <Reading />
            </View>
        );
    const me = accountOf(c.user);
    const decisions = open.data?.decisions ?? undefined;
    const waiting = decisions ? inOrder(decisions, me).filter((decision) => !mine(decision, me)) : [];
    const offered = offers.data?.candidates?.candidates.filter((offer) => !offer.producer) ?? [];
    const pending = network.pending;

    let next: ReactNode;
    if (producer && waiting.length > 0) {
        const first = waiting[0];
        next = (
            <Step
                look="wait"
                id="next-vote"
                step={
                    <GoButton to={{ view: "decision", id: first.id }} look="main" id="next-open">
                        Open
                    </GoButton>
                }
            >
                <Soft>Waiting for your vote{waiting.length > 1 ? ` · ${waiting.length} in all` : ""}</Soft>
                <b>
                    <ChangeWords kind={first.kind} change={first.change} releases={releases.data?.releases ?? undefined} />
                </b>
                <Soft>
                    opened by <AccountName account={first.proposer} /> · open until {when(first.expires)}
                </Soft>
            </Step>
        );
    } else if (producer && network.producers.length === 1 && !pending) {
        next = offered.length ? (
            <Step
                look="next"
                id="next-offer"
                step={
                    <GoButton to={{ view: "producer", account: nameOf(offered[0].account) }} look="main" id="next-open">
                        Open
                    </GoButton>
                }
            >
                <b>
                    <AccountName account={offered[0].account} /> has offered a node.
                </b>
                <Soft>You are the only producer, so your yes decides at once.</Soft>
            </Step>
        ) : (
            <Step id="next-alone">
                <b>You are the only producer.</b>
                <Soft>To add a second one, its operator opens Producers in Home and chooses “Offer a node”. It then appears here at once.</Soft>
            </Step>
        );
    } else if (producer) {
        next = (
            <Step
                id="next-nothing"
                step={
                    <GoButton to={{ view: "propose" }} id="next-propose">
                        Propose a change
                    </GoButton>
                }
            >
                Nothing waits for you.
            </Step>
        );
    } else if (c.me.candidate) {
        next = (
            <Step
                id="next-offered"
                step={
                    <GoButton to={{ view: "node" }} id="next-my-node">
                        My node
                    </GoButton>
                }
            >
                <b>Your node is offered.</b>
                <Soft>The producers decide who joins.</Soft>
            </Step>
        );
    } else {
        next = (
            <Step
                look="next"
                id="next-offer-a-node"
                step={
                    <GoButton to={{ view: "node" }} look="main" id="offer-a-node">
                        Offer a node
                    </GoButton>
                }
            >
                <b>Run a node for this network?</b>
                <Soft>Offer it here. The producers decide who joins.</Soft>
            </Step>
        );
    }

    return (
        <View id="overview" title="Producers">
            <Tiles>
                <Tile id="tile-producers" name="Producers" value={network.producers.length} under={`at most ${count(network.maxProducers)}`} />
                <Tile
                    id="tile-form"
                    name={
                        <>
                            Form
                            <Info tip={network.bft ? FORM.bft : FORM.cft} section="form" />
                        </>
                    }
                    value={network.bft ? "BFT" : "CFT"}
                />
                <Tile
                    id="tile-needed"
                    name={
                        <>
                            A change needs
                            <Info tip="Each producer's account has one vote. The vote that reaches this number makes the change in that same moment." section="votes" />
                        </>
                    }
                    value={network.producers.length ? `${network.needed} of ${network.producers.length}` : "–"}
                    under="votes of producers"
                />
                <Tile
                    id="tile-open"
                    name="Open decisions"
                    value={producer ? (decisions ? decisions.length : "…") : "–"}
                    under={producer ? (waiting.length ? `${waiting.length} ${waiting.length === 1 ? "waits" : "wait"} for you` : "none waits for you") : "for the producers"}
                />
            </Tiles>
            {pending ? (
                <Step id="pending-set">
                    <b>Decided:</b> {pending.bft ? "BFT" : "CFT"} with <AccountList accounts={pending.producers.map((seat) => seat.account)} />.{" "}
                    <span className="text-muted-foreground">Takes over when block {count(pending.sinceBlock)} is final.</span>
                    <Info tip="A new set of producers takes over only once the block that decided it can no longer be undone. Until then the old set signs blocks and votes." section="takes-over" />
                </Step>
            ) : null}
            {next}
            <Heading>In force</Heading>
            <InForce network={network} offers={offers.data?.candidates?.candidates} />
        </View>
    );
};
