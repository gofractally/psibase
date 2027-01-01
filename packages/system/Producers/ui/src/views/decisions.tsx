import type { ReactNode } from "react";

import { AccountList, AccountName, Button, Card, ChangeWords, Chip, Go, GoButton, Info, Reading, ReleaseName, Row, Soft, Table, Tally, Unread, View } from "@/components/parts";
import { decisionQuery } from "@/generated/decision.pql";
import { decisionsQuery } from "@/generated/decisions.pql";
import { releasesQuery } from "@/generated/releases.pql";
import { resultsQuery } from "@/generated/results.pql";
import { settingsQuery } from "@/generated/settings.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import type { Ctx, Note } from "@/lib/ctx";
import { KIND, OUTCOME, VOTE } from "@/lib/plugin";
import type { Change, Decision, Network, Release, Result, Settings } from "@/lib/types";
import { type Account, LIMITS, accountOf, atLeast, count, outcomeWords, placeOf, refusalWords, sameAccount, sameBytes, snapshotWords, versionOf, when } from "@/lib/words";

export const mine = (decision: Pick<Decision, "yes" | "no">, me: Account | null): "yes" | "no" | "" =>
    !me ? "" : decision.yes.some((voter) => sameAccount(voter, me)) ? "yes" : decision.no.some((voter) => sameAccount(voter, me)) ? "no" : "";

export const inOrder = (open: readonly Decision[], me: Account | null): Decision[] =>
    [...open].sort((a, b) => (mine(a, me) ? 1 : 0) - (mine(b, me) ? 1 : 0) || a.id - b.id);

export const snapshotAsLastDecided = (results: readonly Result[] | undefined): number | undefined => {
    const last = results?.find((result) => result.kind === KIND.SNAPSHOT_INTERVAL && result.outcome === OUTCOME.APPLIED);
    return last ? ((last.change as Change).seconds ?? 0) : undefined;
};

export const readyFor = (network: Network | undefined, needs: readonly number[]): Account[] =>
    (network?.producers ?? []).filter((seat) => seat.card && versionOf(seat.card.software) && atLeast(seat.card.software, needs)).map((seat) => seat.account);

export const Decisions = ({ c }: { c: Ctx }) => {
    const producer = c.me.producer;
    const open = useLiveQuery(c.plugin, "decisions", decisionsQuery, producer ? {} : undefined, c.user);
    const releases = useLiveQuery(c.plugin, "releases", releasesQuery, producer ? {} : undefined, c.user);
    if (!producer)
        return (
            <View id="decisions" title="Decisions">
                <Card id="for-producers">
                    Open decisions are for the producers. What they decided is under <Go to={{ view: "past" }}>Past</Go>.
                </Card>
            </View>
        );
    const me = accountOf(c.user);
    const list = open.data?.decisions ? inOrder(open.data.decisions, me) : undefined;
    const first = list?.find((decision) => !mine(decision, me));
    return (
        <View
            id="decisions"
            title="Decisions"
            step={
                <GoButton to={{ view: "propose" }} look={list && !first ? "main" : "second"} id="propose">
                    Propose a change
                </GoButton>
            }
        >
            {!list ? (
                open.error ? (
                    <Unread what="The open decisions" problem={refusalWords(open.error)} onRetry={open.retry} />
                ) : (
                    <Reading />
                )
            ) : list.length === 0 ? (
                <Card id="none-open">No decision is open.</Card>
            ) : (
                <Table head={["Change", "Votes", "You", ""]} id="decision-list">
                    {list.map((decision) => {
                        const voted = mine(decision, me);
                        return (
                            <Row
                                key={decision.id}
                                id="decision-row"
                                data={String(decision.id)}
                                cells={[
                                    <>
                                        <Go to={{ view: "decision", id: decision.id }} className="font-semibold hover:underline">
                                            <ChangeWords kind={decision.kind} change={decision.change} releases={releases.data?.releases ?? undefined} />
                                        </Go>
                                        <Soft>
                                            opened by <AccountName account={decision.proposer} /> · open until {when(decision.expires)}
                                        </Soft>
                                    </>,
                                    <Tally yes={decision.yes.length} needed={decision.needed} />,
                                    voted ? <Chip look={voted}>you voted {voted}</Chip> : <Chip look="warn">waits for you</Chip>,
                                    <GoButton to={{ view: "decision", id: decision.id }} look={decision === first ? "main" : "second"} id="open-decision">
                                        Open
                                    </GoButton>,
                                ]}
                            />
                        );
                    })}
                </Table>
            )}
        </View>
    );
};

const changes = (kind: number, change: Change, network: Network | undefined, settings: Settings | undefined, results: readonly Result[] | undefined): ReactNode[][] => {
    const set = network?.producers.map((seat) => seat.account) ?? [];
    const form = network ? (network.bft ? "BFT" : "CFT") : "";
    const names = (accounts: readonly Account[]) => <AccountList accounts={accounts} />;
    const limit = LIMITS.find((one) => one.kind === kind);
    if (limit) return [[limit.label, settings ? limit.says(settings[limit.setting].value) : "", limit.says(change[limit.member] ?? 0)]];
    switch (kind) {
        case KIND.ADMIT:
            return change.account ? [["Producers", names(set), names([...set, change.account])]] : [];
        case KIND.REMOVE:
            return change.account ? [["Producers", names(set), names(set.filter((account) => !sameAccount(account, change.account!)))]] : [];
        case KIND.SET:
            return [
                ["Form", form, change.bft ? "BFT" : "CFT"],
                ["Producers", names(set), names(change.producers ?? [])],
            ];
        case KIND.MAX_PRODUCERS:
            return [["Most producers", network ? count(network.maxProducers) : "", count(change.most ?? 0)]];
        case KIND.SNAPSHOT_INTERVAL: {
            const last = snapshotAsLastDecided(results);
            return [["Snapshots", last === undefined ? "" : `${snapshotWords(last)} (as last decided)`, snapshotWords(change.seconds ?? 0)]];
        }
        case KIND.FREEZE:
            return change.account ? [[<AccountName account={change.account} />, "", "frozen: nobody can act as it"]] : [];
        case KIND.UNFREEZE:
            return change.account ? [[<AccountName account={change.account} />, "frozen", "given back"]] : [];
        default:
            return [];
    }
};

const ReleaseCard = ({ id, releases, network }: { id: Uint8Array; releases: readonly Release[] | undefined; network: Network | undefined }) => {
    const release = releases?.find((one) => sameBytes(one.id, id));
    if (!release) return null;
    const ready = release.node ? readyFor(network, release.node) : [];
    return (
        <Card id="release-card">
            <b>
                <ReleaseName id={release.id} releases={releases} />
            </b>{" "}
            <Go to={{ view: "release", place: placeOf(release.id) }}>What it changes</Go>
            <Soft>
                Named by <AccountName account={release.by} /> on {when(release.named)} · {release.accounts.length === 1 ? "1 account" : `${release.accounts.length} accounts`}
            </Soft>
            {release.node ? (
                <Soft id="release-needs">
                    Needs node software {versionOf(release.node)} or later: {ready.length} of {network?.producers.length ?? 0} producers say theirs is (<AccountList accounts={ready} />).
                    <Info tip="Each producer states the software its node runs, on its own page. An upgrade that newer nodes are needed for should wait until enough of them say so." section="upgrade" />
                </Soft>
            ) : null}
        </Card>
    );
};

export const DecisionState = ({ c, id }: { c: Ctx; id: number }) => {
    const open = useLiveQuery(c.plugin, "decisions", decisionsQuery, c.me.producer ? {} : undefined, c.user);
    const results = useLiveQuery(c.plugin, "results", resultsQuery, {}, c.user);
    const decision = open.data?.decisions?.find((one) => one.id === id);
    const result = results.data?.results?.find((one) => one.id === id);
    if (decision)
        return (
            <span data-testid="decision-state">
                Decision {id} is open: {decision.yes.length} of the {decision.needed} needed so far.
            </span>
        );
    if (result)
        return (
            <span data-testid="decision-state">
                Decision {id} is closed: {outcomeWords(result.outcome)}, with {result.yes} yes and {result.no} no.
            </span>
        );
    return null;
};

export const DecisionView = ({ c, id }: { c: Ctx; id: number }) => {
    const producer = c.me.producer;
    const all = useLiveQuery(c.plugin, "decisions", decisionsQuery, producer ? {} : undefined, c.user);
    const one = useLiveQuery(c.plugin, "decision", decisionQuery, producer ? undefined : { id }, c.user);
    const results = useLiveQuery(c.plugin, "results", resultsQuery, {}, c.user);
    const releases = useLiveQuery(c.plugin, "releases", releasesQuery, {}, c.user);
    const settings = useLiveQuery(c.plugin, "settings", settingsQuery, {}, c.user);
    const read = producer ? all : one;
    const decision: Decision | null | undefined = producer ? (all.data?.decisions ? (all.data.decisions.find((open) => open.id === id) ?? null) : undefined) : one.data ? one.data.decision : undefined;
    const under = { label: "Decisions", to: { view: "decisions" } as const };

    const result = results.data?.results?.find((closed) => closed.id === id);
    if (!producer && one.data && one.data.decision === null && one.error && !result)
        return (
            <View id="decision" title={`Decision ${id}`} under={under}>
                <Card id="for-producers">
                    Open decisions are for the producers, and for the account one would admit. What they decided is under <Go to={{ view: "past" }}>Past</Go>.
                </Card>
            </View>
        );
    if (decision === undefined)
        return (
            <View id="decision" title={`Decision ${id}`} under={under}>
                {read.error ? <Unread what="This decision" problem={refusalWords(read.error)} onRetry={read.retry} /> : <Reading />}
            </View>
        );
    if (decision === null) {
        return result ? (
            <View id="decision" title={<ChangeWords kind={result.kind} change={result.change} releases={releases.data?.releases ?? undefined} />} under={under}>
                <Card id="closed">
                    This decision is closed: <b>{outcomeWords(result.outcome)}</b>, with {result.yes} yes and {result.no} no, at block {count(result.block)} ({when(result.at)}).
                </Card>
                <p className="mt-3 text-sm">
                    <Go to={{ view: "past" }}>Past decisions</Go>
                </p>
            </View>
        ) : (
            <View id="decision" title="No such decision is open" under={under}>
                <Card id="no-such">
                    No decision of the number {id} is open, and none is among the last that are kept. <Go to={{ view: "past" }}>Past decisions</Go>
                </Card>
            </View>
        );
    }

    const me = accountOf(c.user);
    const voted = mine(decision, me);
    const set = c.network?.producers.map((seat) => seat.account) ?? [];
    const notYet = set.filter((account) => !decision.yes.some((voter) => sameAccount(voter, account)) && !decision.no.some((voter) => sameAccount(voter, account)));
    const holds = decision.yes.length >= decision.needed;
    const decides = voted !== "yes" && decision.yes.length + 1 >= decision.needed;
    const change: Change = decision.change;
    const rows = changes(decision.kind, change, c.network, settings.data?.settings ?? undefined, results.data?.results ?? undefined);
    const here = { view: "decision", id } as const;
    const words = <ChangeWords kind={decision.kind} change={decision.change} releases={releases.data?.releases ?? undefined} />;
    const said = (title: string): Note => ({ ok: true, title, lines: [words], next: { label: "Open the decision", to: here }, decision: id });
    const vote = (vote: number, title: string) => c.send(() => c.plugin.call("vote", { id, vote }).then(() => said(title)), here);

    return (
        <View id="decision" title={words} under={{ label: `Decisions / ${id}`, to: { view: "decisions" } }}>
            {rows.length ? (
                <Table head={["What changes", "Now", "After"]} id="what-changes">
                    {rows.map((row, at) => (
                        <Row key={at} cells={row} />
                    ))}
                </Table>
            ) : null}
            {decision.kind === KIND.UPGRADE && change.release ? <ReleaseCard id={change.release} releases={releases.data?.releases ?? undefined} network={c.network} /> : null}
            {decision.kind === KIND.GO_BACK ? (
                <Card id="go-back-card">
                    Every account of that upgrade goes back to what it ran before. <Go to={{ view: "upgrade", result: change.result ?? 0 }}>What each account ran before</Go>
                </Card>
            ) : null}
            <Card id="votes">
                <Tally yes={decision.yes.length} needed={decision.needed} producers={c.network?.producers.length} />
                <div className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-sm">
                    <span data-testid="voted-yes">
                        <Chip look="yes">yes</Chip> <AccountList accounts={decision.yes} />
                    </span>
                    <span data-testid="voted-no">
                        <Chip look="no">no</Chip> <AccountList accounts={decision.no} />
                    </span>
                    <span data-testid="voted-not">
                        <Chip>not yet</Chip> <AccountList accounts={notYet} />
                    </span>
                </div>
                <Soft id="opened">
                    Opened by <AccountName account={decision.proposer} /> on {when(decision.proposed)} · open until {when(decision.expires)}
                    <Info tip="A decision that is not carried within 7 days closes by itself. One that can no longer reach the number closes at once." section="life" />
                </Soft>
            </Card>
            {producer ? (
                <>
                    <div className="mt-3.5 flex flex-wrap items-center gap-2.5">
                        {voted === "yes" ? (
                            <Chip look="yes" id="you-voted">
                                you voted yes
                            </Chip>
                        ) : (
                            <Button look="main" onPress={() => vote(VOTE.YES, "Your yes is counted")} disabled={c.busy} id="vote-yes">
                                Vote yes{decides ? " and make the change" : ""}
                            </Button>
                        )}
                        {voted === "no" ? (
                            <Chip look="no" id="you-voted">
                                you voted no
                            </Chip>
                        ) : (
                            <Button look="no" onPress={() => vote(VOTE.NO, "Your no is counted")} disabled={c.busy} id="vote-no">
                                Vote no
                            </Button>
                        )}
                        {voted ? (
                            <Button look="link" onPress={() => vote(VOTE.NONE, "Your vote is taken back")} disabled={c.busy} id="vote-none">
                                take my vote back
                            </Button>
                        ) : null}
                        {holds ? (
                            <Button look={voted === "yes" ? "main" : "second"} onPress={() => vote(voted === "yes" ? VOTE.YES : voted === "no" ? VOTE.NO : VOTE.NONE, "Counted again")} disabled={c.busy} id="count-again">
                                Count again
                            </Button>
                        ) : null}
                        <span className="flex-1" />
                        {me && sameAccount(decision.proposer, me) ? (
                            <Button
                                look="link"
                                onPress={() => c.send(() => c.plugin.call("withdraw", { id }).then((): Note => ({ ok: true, title: "Closed", lines: [words, "You took it back."], next: { label: "Decisions", to: { view: "decisions" } } })), here)}
                                disabled={c.busy}
                                id="withdraw"
                            >
                                close this decision (it is yours)
                            </Button>
                        ) : null}
                    </div>
                    {holds ? (
                        <Soft id="holds-the-number">
                            The producers in force changed while this was open, and it now holds the number. Nothing counts a decision at that moment; any producer can have it counted.
                            <Info tip="A decision is counted when a vote arrives. If the set of producers changes and an open decision already holds the number under the new set, it waits until a producer in force has it counted." section="life" />
                        </Soft>
                    ) : decides ? (
                        <Soft id="would-decide">
                            Yours would be vote {decision.yes.length + 1} of the {decision.needed} needed: the change is made as you vote.
                        </Soft>
                    ) : null}
                </>
            ) : (
                <p className="text-muted-foreground mt-3.5 text-sm" data-testid="only-producers-vote">
                    Only the producers vote.
                </p>
            )}
        </View>
    );
};
