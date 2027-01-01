import { useEffect } from "react";

import { Card, ChangeWords, Chip, Go, GoButton, Heading, Info, Reading, Row, Soft, Table, Unread, View } from "@/components/parts";
import { releasesQuery } from "@/generated/releases.pql";
import { resultsQuery } from "@/generated/results.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import type { Ctx, Note } from "@/lib/ctx";
import { KIND, OUTCOME } from "@/lib/plugin";
import { count, outcomeWords, refusalWords, when } from "@/lib/words";

import { DecisionState } from "./decisions";

export const Past = ({ c }: { c: Ctx }) => {
    const results = useLiveQuery(c.plugin, "results", resultsQuery, {}, c.user);
    const releases = useLiveQuery(c.plugin, "releases", releasesQuery, {}, c.user);
    const list = results.data?.results;
    return (
        <View
            id="past"
            title={
                <>
                    Past decisions
                    <Info tip="The last 32 are kept, with how each ended and the count. Names of who voted are not kept after a decision closes." section="life" />
                </>
            }
        >
            {!list ? (
                results.error ? (
                    <Unread what="The last decisions" problem={refusalWords(results.error)} onRetry={results.retry} />
                ) : (
                    <Reading />
                )
            ) : list.length === 0 ? (
                <Card id="nothing-decided">Nothing has been decided yet.</Card>
            ) : (
                <Table id="past-list" head={["#", "Change", "Ended", "Yes", "No", "Block", "When"]}>
                    {list.map((result) => (
                        <Row
                            key={result.id}
                            id="past-row"
                            data={String(result.id)}
                            cells={[
                                result.id,
                                <>
                                    <ChangeWords kind={result.kind} change={result.change} releases={releases.data?.releases ?? undefined} />
                                    {(result.kind === KIND.UPGRADE || result.kind === KIND.GO_BACK) && result.outcome === OUTCOME.APPLIED ? (
                                        <>
                                            {" "}
                                            <Go to={{ view: "upgrade", result: result.id }}>what each account ran before</Go>
                                        </>
                                    ) : null}
                                </>,
                                <Chip look={result.outcome === OUTCOME.APPLIED ? "yes" : result.outcome === OUTCOME.REFUSED ? "no" : "plain"}>{outcomeWords(result.outcome)}</Chip>,
                                result.yes,
                                result.no,
                                count(result.block),
                                when(result.at),
                            ]}
                        />
                    ))}
                </Table>
            )}
        </View>
    );
};

export const Repair = ({ c }: { c: Ctx }) => {
    const producer = c.me.producer;
    const forProducers = <Soft>For the producers.</Soft>;
    return (
        <View id="repair" title="When something is wrong">
            <Card id="repair-stopped">
                <b>A producer has stopped or cannot be reached</b>
                <Soft>The others remove it. Its votes stop counting when the change takes over.</Soft>
                <div className="mt-2">{producer ? <GoButton to={{ view: "propose", kind: "remove" }}>Propose to remove a producer</GoButton> : forProducers}</div>
            </Card>
            <Card id="repair-key">
                <b>A producer lost its block key, or thinks it was copied</b>
                <Soft>That producer makes a new key on its node and puts it in force itself. No vote, at most once a day.</Soft>
                <div className="mt-2">
                    <GoButton to={{ view: "node", part: "key" }}>My block key</GoButton>
                </div>
            </Card>
            <Card id="repair-upgrade">
                <b>An upgrade went wrong</b>
                <Soft>
                    Propose to go back from it. It is one decision, like the upgrade was, and its accounts go back together.
                    <Info tip="Going back reads what each account ran before from the upgrade's own record, which is kept for the last eight upgrades." section="upgrade" />
                </Soft>
                <div className="mt-2">
                    <GoButton to={{ view: "releases" }}>Upgrades made</GoButton>
                </div>
            </Card>
            <Card id="repair-account">
                <b>An account is doing harm</b>
                <Soft>Nobody can act as a frozen account until the producers unfreeze it.</Soft>
                <div className="mt-2">{producer ? <GoButton to={{ view: "propose", kind: "freeze" }}>Propose to freeze an account</GoButton> : forProducers}</div>
            </Card>
            <Card id="repair-chain">
                <b>The chain has stopped</b>
                <Info tip="Votes are transactions. If too few producers are up to make blocks, no vote can be counted, so this app cannot mend a stopped chain." section="stopped" />
                <Soft>Nothing on this page works without new blocks. Enough producers must bring their nodes back, each from its node's own admin page.</Soft>
            </Card>
        </View>
    );
};

export const Done = ({ c, note }: { c: Ctx; note: Note | undefined }) => {
    const go = c.go;
    useEffect(() => {
        if (!note) go({ view: "overview" });
    }, [note, go]);
    if (!note) return null;
    return (
        <section className="mx-auto my-10 max-w-xl text-center" data-testid="view-done" data-view="done" data-ok={note.ok ? "yes" : "no"}>
            <div className="text-4xl" aria-hidden>
                {note.ok ? "✓" : "✕"}
            </div>
            <h1 className="mt-2 text-[22px] font-semibold" data-testid="title">
                {note.title}
            </h1>
            {note.lines.map((line, at) => (
                <p key={at} className="text-muted-foreground mt-2 text-sm" data-testid="done-line">
                    {line}
                </p>
            ))}
            {note.ok && note.decision !== undefined ? (
                <p className="text-muted-foreground mt-2 text-sm">
                    <DecisionState c={c} id={note.decision} />
                </p>
            ) : null}
            <p className="mt-5">
                <GoButton to={note.next.to} look="main" id="done-next">
                    {note.next.label}
                </GoButton>
            </p>
        </section>
    );
};

const SECTIONS: { id: string; title: string; says: string[] }[] = [
    {
        id: "form",
        title: "CFT and BFT",
        says: [
            "CFT: the chain keeps going while more than half the producers are up. It assumes none of them lies.",
            "BFT: the chain stays right even if fewer than a third of the producers lie or fail.",
            "The form is part of the set of producers, and changes with it by one decision.",
        ],
    },
    {
        id: "votes",
        title: "Votes",
        says: [
            "Each producer's account has one vote. A producer votes signed in as its account; the key its node signs blocks with votes on nothing.",
            "The vote that reaches the number needed makes the change in that same moment. Where the change cannot be made then, the vote is refused and says why.",
            "Votes are counted of the producers in force at the moment of counting.",
        ],
    },
    {
        id: "life",
        title: "A decision's life",
        says: [
            "One decision is one change. Proposing counts as the proposer's yes; proposing a change that is already open adds a yes to it.",
            "A decision is open for 7 days. One that can no longer reach the number closes at once; its proposer can take it back.",
            "The last 32 decisions are kept with how each ended and the count, without names.",
        ],
    },
    {
        id: "takes-over",
        title: "When a new set takes over",
        says: ["A new set of producers takes over only once the block that decided it can no longer be undone. Until then the old set signs blocks and votes."],
    },
    {
        id: "own",
        title: "What an account does alone",
        says: [
            "Anyone may offer a node: its address, and a key the node has shown it holds. The producers decide who joins.",
            "An account changes where its node hosts and what it says of it at any time, with no vote. What it says is its own word.",
        ],
    },
    {
        id: "keys",
        title: "Block keys",
        says: [
            "A node signs blocks with a key it holds. The key signs blocks and nothing else.",
            "A key is never typed here: the node gives one text that carries the key and the proof that it holds it. A key is shown as twelve signs, enough to tell two keys apart by eye.",
            "A producer replaces its own key alone, at most once a day.",
        ],
    },
    {
        id: "kinds",
        title: "What a decision changes",
        says: ["The producers and their form, the most producers, how often a snapshot is made, the limits below, the code and pages of system accounts (an upgrade), and whether an account is frozen."],
    },
    {
        id: "limits",
        title: "Limits",
        says: ["Each limit has a least and a most that a decision may set. A value outside them is refused when it is proposed."],
    },
    {
        id: "upgrade",
        title: "Upgrades",
        says: [
            "A release names, for each system account in it, the folder the account would run. A producer names a release, and one decision moves every account in it together.",
            "A vote is for exactly the release's id. Going back from an upgrade is one decision too.",
        ],
    },
    {
        id: "stopped",
        title: "A stopped chain",
        says: ["Votes are transactions. If too few producers are up to make blocks, no vote can be counted, and this app cannot mend it."],
    },
];

export const About = ({ section }: { section?: string }) => {
    useEffect(() => {
        if (section) document.getElementById(`about-${section}`)?.scrollIntoView?.();
    }, [section]);
    return (
        <View id="about" title="How this works">
            <div className="max-w-3xl text-sm">
                {SECTIONS.map((one) => (
                    <div key={one.id} id={`about-${one.id}`} data-testid="about-section" data-section={one.id}>
                        <Heading>{one.title}</Heading>
                        {one.says.map((line, at) => (
                            <p key={at} className="mt-1.5">
                                {line}
                            </p>
                        ))}
                    </div>
                ))}
            </div>
        </View>
    );
};

export const ABOUT_SECTIONS: readonly string[] = SECTIONS.map((one) => one.id);
