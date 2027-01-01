import { type ReactNode, useState } from "react";

import { AccountName, Button, Card, Chip, GoButton, Heading, Info, KeyText, Reading, Row, Soft, Table, Unread, View } from "@/components/parts";
import { candidateQuery } from "@/generated/candidate.pql";
import { candidatesQuery } from "@/generated/candidates.pql";
import { candidatesAfterQuery } from "@/generated/candidatesAfter.pql";
import { decisionsQuery } from "@/generated/decisions.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import type { Ctx, Note } from "@/lib/ctx";
import { KIND } from "@/lib/plugin";
import type { Candidate, Card as Says, Change, Network } from "@/lib/types";
import { type Account, accountOf, nameOf, refusalWords, sameAccount, sameBytes, versionOf } from "@/lib/words";

const RunBy = ({ card }: { card: Says | null | undefined }) =>
    card && (card.operator || card.country) ? (
        <>
            {card.operator}
            {card.country ? <Soft>{card.country}</Soft> : null}
        </>
    ) : (
        <span className="text-muted-foreground">–</span>
    );

const BLOCK_KEY = "A short form of the key this producer signs blocks with. The key signs blocks and nothing else; votes come from the producer's account.";

export const InForce = ({ network, offers }: { network: Network; offers: readonly Candidate[] | undefined }) =>
    network.producers.length === 0 ? (
        <Card id="no-producers">No producer is in force yet.</Card>
    ) : (
    <Table
        id="in-force"
        head={[
            "Producer",
            "Run by",
            <>
                Hosts at
                <Info tip="The web address this producer's node answers at. Each producer sets its own." section="own" />
            </>,
            <>
                Block key
                <Info tip={BLOCK_KEY} section="keys" />
            </>,
            "Node",
        ]}
    >
        {network.producers.map((seat) => (
            <Row
                key={String(seat.account.value)}
                id="producer-row"
                data={nameOf(seat.account)}
                cells={[
                    <AccountName account={seat.account} to={{ view: "producer", account: nameOf(seat.account) }} />,
                    <RunBy card={seat.card} />,
                    offers?.find((offer) => sameAccount(offer.account, seat.account))?.endpoint ?? "",
                    <KeyText id={seat.keyId} keyBytes={seat.key} />,
                    versionOf(seat.card?.software),
                ]}
            />
        ))}
    </Table>
    );

const OfferRows = ({ offers }: { offers: readonly Candidate[] }) => (
    <>
        {offers.map((offer) => (
            <Row
                key={String(offer.account.value)}
                id="offer-row"
                data={nameOf(offer.account)}
                cells={[
                    <AccountName account={offer.account} to={{ view: "producer", account: nameOf(offer.account) }} />,
                    <RunBy card={offer.card} />,
                    offer.endpoint,
                    <>
                        <KeyText id={offer.keyId} keyBytes={offer.key} /> {offer.proven ? <Chip look="yes">proven</Chip> : <Chip look="warn">not proven</Chip>}
                    </>,
                    <GoButton to={{ view: "producer", account: nameOf(offer.account) }} id="open-offer">
                        Open
                    </GoButton>,
                ]}
            />
        ))}
    </>
);

const MoreOffers = ({ c, after }: { c: Ctx; after: Account }) => {
    const page = useLiveQuery(c.plugin, "candidatesAfter", candidatesAfterQuery, { after }, c.user);
    const [more, setMore] = useState(false);
    const read = page.data?.candidates;
    if (!read)
        return (
            <tr>
                <td colSpan={5} className="px-3 py-2">
                    {page.error ? <Unread what="More offers" problem={refusalWords(page.error)} onRetry={page.retry} /> : <Reading />}
                </td>
            </tr>
        );
    return (
        <>
            <OfferRows offers={read.candidates.filter((offer) => !offer.producer)} />
            {read.next ? more ? <MoreOffers c={c} after={read.next} /> : <ShowMore onPress={() => setMore(true)} /> : null}
        </>
    );
};

const ShowMore = ({ onPress }: { onPress: () => void }) => (
    <tr>
        <td colSpan={5} className="px-3 py-2">
            <Button onPress={onPress} id="more-offers">
                Show more
            </Button>
        </td>
    </tr>
);

export const Producers = ({ c }: { c: Ctx }) => {
    const first = useLiveQuery(c.plugin, "candidates", candidatesQuery, {}, c.user);
    const [more, setMore] = useState(false);
    const page = first.data?.candidates;
    const offered = page?.candidates.filter((offer) => !offer.producer);
    return (
        <View
            id="producers"
            title="Producers"
            step={
                c.me.producer || c.me.candidate ? (
                    <GoButton to={{ view: "node" }} id="my-node">
                        My node
                    </GoButton>
                ) : (
                    <GoButton to={{ view: "node" }} look="main" id="offer-a-node">
                        Offer a node
                    </GoButton>
                )
            }
        >
            <Heading>In force</Heading>
            {c.network ? <InForce network={c.network} offers={page?.candidates} /> : <Reading />}
            <Heading>
                Offered nodes
                <Info tip="Anyone may offer a node. An offer shows its address and a key the node has shown it holds. The producers decide who joins." section="own" />
            </Heading>
            {!page ? (
                first.error ? (
                    <Unread what="The offered nodes" problem={refusalWords(first.error)} onRetry={first.retry} />
                ) : (
                    <Reading />
                )
            ) : offered!.length === 0 && !page.next ? (
                <Card id="no-offers">No node is offered.</Card>
            ) : (
                <Table id="offers" head={["Account", "Run by", "Hosts at", "Block key", ""]}>
                    <OfferRows offers={offered!} />
                    {page.next ? more ? <MoreOffers c={c} after={page.next} /> : <ShowMore onPress={() => setMore(true)} /> : null}
                </Table>
            )}
        </View>
    );
};

const Line = ({ name, children }: { name: ReactNode; children: ReactNode }) => <Row cells={[<span className="text-muted-foreground">{name}</span>, children]} />;

export const ProducerView = ({ c, account }: { c: Ctx; account: string }) => {
    const asked = accountOf(account);
    const offer = useLiveQuery(c.plugin, "candidate", candidateQuery, asked ? { account: asked } : undefined, c.user);
    const open = useLiveQuery(c.plugin, "decisions", decisionsQuery, c.me.producer ? {} : undefined, c.user);
    const under = { label: "Producers", to: { view: "producers" } as const };
    const title = <AccountName account={account} />;
    if (!asked)
        return (
            <View id="producer" title={account} under={under}>
                <Card id="no-account">That is not an account's name.</Card>
            </View>
        );
    if (!offer.data || !c.network)
        return (
            <View id="producer" title={title} under={under}>
                {offer.error ? <Unread what="This account's node" problem={refusalWords(offer.error)} onRetry={offer.retry} /> : <Reading />}
            </View>
        );
    const candidate = offer.data.candidate;
    const seat = c.network.producers.find((one) => sameAccount(one.account, asked));
    if (!candidate && !seat)
        return (
            <View id="producer" title={title} under={under}>
                <Card id="no-node">This account has not offered a node.</Card>
            </View>
        );
    const card = candidate?.card ?? seat?.card ?? null;
    const own = account === c.user;
    const about = open.data?.decisions?.find((decision) => (decision.kind === KIND.ADMIT || decision.kind === KIND.REMOVE) && sameAccount((decision.change as Change).account ?? { value: 0n }, asked));
    const here = { view: "producer", account } as const;
    const propose = (kind: number, words: ReactNode) =>
        c.send(
            () =>
                c.plugin.call("propose_account", { kind, account }).then(
                    (id): Note => ({ ok: true, title: "Proposed", lines: [words], next: id === null ? { label: "Decisions", to: { view: "decisions" } } : { label: "Open the decision", to: { view: "decision", id } }, decision: id ?? undefined }),
                ),
            here,
        );
    let step: ReactNode = null;
    if (own)
        step = (
            <GoButton to={{ view: "node" }} look="main" id="my-node">
                My node
            </GoButton>
        );
    else if (about)
        step = (
            <GoButton to={{ view: "decision", id: about.id }} look="main" id="open-decision">
                Open the decision
            </GoButton>
        );
    else if (c.me.producer && !seat && candidate)
        step = candidate.proven ? (
            <Button
                look="main"
                disabled={c.busy}
                id="propose-admit"
                onPress={() =>
                    propose(
                        KIND.ADMIT,
                        <>
                            Admit <AccountName account={account} /> as a producer
                        </>,
                    )
                }
            >
                Propose to admit
            </Button>
        ) : (
            <Chip look="warn" id="not-proven">
                its key is not proven yet
            </Chip>
        );
    else if (c.me.producer && seat)
        step = (
            <Button
                look="no"
                disabled={c.busy}
                id="propose-remove"
                onPress={() =>
                    propose(
                        KIND.REMOVE,
                        <>
                            Remove <AccountName account={account} /> from the producers
                        </>,
                    )
                }
            >
                Propose to remove
            </Button>
        );
    const another = seat && candidate && candidate.key.length > 0 && !sameBytes(candidate.keyId, seat.keyId);
    return (
        <View
            id="producer"
            under={under}
            step={step}
            title={
                <>
                    {title} <Chip look={seat ? "yes" : "plain"}>{seat ? "producer in force" : "offered node"}</Chip>
                </>
            }
        >
            <Table id="node-says">
                <Line name="Run by">{[card?.operator, card?.country].filter(Boolean).join(", ")}</Line>
                <Line name="Site">{card?.site}</Line>
                <Line name="Reach the operator">{card?.contact}</Line>
                <Line name="Hosts at">{candidate?.endpoint}</Line>
                <Line name="Other nodes connect to">{card?.peer}</Line>
                <Line name="Node software">{versionOf(card?.software)}</Line>
                {seat ? (
                    <Line
                        name={
                            <>
                                Block key in force
                                <Info tip={BLOCK_KEY} section="keys" />
                            </>
                        }
                    >
                        <KeyText id={seat.keyId} keyBytes={seat.key} />
                    </Line>
                ) : null}
                {candidate && (!seat || another) ? (
                    <Line name={seat ? "New key, registered" : "Block key"}>
                        <KeyText id={candidate.keyId} keyBytes={candidate.key} /> {candidate.proven ? <Chip look="yes">proven</Chip> : <Chip look="warn">not proven</Chip>}
                    </Line>
                ) : null}
            </Table>
            <Soft>What an account says of its node is its own word: nothing of it is checked.</Soft>
        </View>
    );
};
