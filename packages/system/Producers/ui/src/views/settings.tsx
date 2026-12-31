import { useState } from "react";

import { AccountName, Button, Card, Field, GoButton, Heading, Info, Reading, Row, Soft, Table, Unread, View } from "@/components/parts";
import { decisionsQuery } from "@/generated/decisions.pql";
import { frozenQuery } from "@/generated/frozen.pql";
import { resultsQuery } from "@/generated/results.pql";
import { settingsQuery } from "@/generated/settings.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import type { Ctx } from "@/lib/ctx";
import { KIND, OUTCOME } from "@/lib/plugin";
import type { Route } from "@/lib/routes";
import type { Change, Decision, Result } from "@/lib/types";
import { type Account, LIMITS, accountOf, count, nameOf, refusalWords, sameAccount, snapshotWords } from "@/lib/words";

import { snapshotAsLastDecided } from "./decisions";

const FORM = {
    bft: "BFT: the chain stays right even if fewer than a third of the producers lie or fail.",
    cft: "CFT: the chain keeps going while more than half the producers are up; it assumes none of them lies.",
};

export const frozenByKeptDecisions = (results: readonly Result[]): Account[] => {
    const settled: Account[] = [];
    const frozen: Account[] = [];
    for (const result of results) {
        const account = (result.change as Change).account;
        if (!account || result.outcome !== OUTCOME.APPLIED || (result.kind !== KIND.FREEZE && result.kind !== KIND.UNFREEZE)) continue;
        if (settled.some((one) => sameAccount(one, account))) continue;
        settled.push(account);
        if (result.kind === KIND.FREEZE) frozen.push(account);
    }
    return frozen;
};

const FrozenRow = ({ c, account }: { c: Ctx; account: Account }) => {
    const held = useLiveQuery(c.plugin, "frozen", frozenQuery, { account }, c.user);
    if (!held.data?.frozen) return null;
    const name = nameOf(account);
    return (
        <Row
            id="frozen-row"
            data={name}
            cells={[
                <AccountName account={account} to={{ view: "service", account: name }} />,
                "frozen",
                c.me.producer ? (
                    <GoButton to={{ view: "propose", kind: "unfreeze", what: name }} id="to-unfreeze">
                        Propose to unfreeze
                    </GoButton>
                ) : (
                    ""
                ),
            ]}
        />
    );
};

export const SettingsView = ({ c }: { c: Ctx }) => {
    const producer = c.me.producer;
    const read = useLiveQuery(c.plugin, "settings", settingsQuery, {}, c.user);
    const results = useLiveQuery(c.plugin, "results", resultsQuery, {}, c.user);
    const open = useLiveQuery(c.plugin, "decisions", decisionsQuery, producer ? {} : undefined, c.user);
    const [account, setAccount] = useState("");
    const settings = read.data?.settings;
    const network = c.network;
    const change = (to: Route) =>
        producer ? (
            <GoButton to={to} id="change">
                Change
            </GoButton>
        ) : (
            ""
        );
    const deciding = (is: (decision: Decision) => boolean) => {
        const decision = open.data?.decisions?.find(is);
        return decision ? (
            <>
                {" "}
                <GoButton to={{ view: "decision", id: decision.id }} look="link" id="deciding">
                    deciding
                </GoButton>
            </>
        ) : null;
    };
    const snapshot = snapshotAsLastDecided(results.data?.results ?? undefined);
    const frozen = results.data?.results ? frozenByKeptDecisions(results.data.results) : undefined;
    return (
        <View
            id="settings"
            title={
                <>
                    Settings
                    <Info tip="What the chain holds every producer and every transaction to. Each is changed by a decision of the producers; nothing here is set by one person." section="kinds" />
                </>
            }
        >
            {!settings || !network ? (
                read.error ? (
                    <Unread what="The settings" problem={refusalWords(read.error)} onRetry={read.retry} />
                ) : (
                    <Reading />
                )
            ) : (
                <>
                    <Heading>Network</Heading>
                    <Table id="network-settings">
                        <Row
                            id="setting-form"
                            cells={[
                                <>
                                    Form
                                    <Info tip={network.bft ? FORM.bft : FORM.cft} section="form" />
                                </>,
                                <>
                                    {network.bft ? "BFT" : "CFT"}
                                    {deciding((decision) => decision.kind === KIND.SET)}
                                </>,
                                change({ view: "propose", kind: "set" }),
                            ]}
                        />
                        <Row
                            id="setting-most"
                            cells={[
                                "Most producers",
                                <>
                                    {count(settings.maxProducers.value)}
                                    {deciding((decision) => decision.kind === KIND.MAX_PRODUCERS)}
                                </>,
                                change({ view: "propose", kind: "most" }),
                            ]}
                        />
                        <Row
                            id="setting-snapshots"
                            cells={[
                                <>
                                    Snapshots
                                    <Info tip="A snapshot is a point a new node can start from without replaying the whole history. Shown as the producers last decided it, while that decision is among the last that are kept." section="kinds" />
                                </>,
                                <>
                                    {snapshot === undefined ? <span className="text-muted-foreground">not among the last decisions kept</span> : `${snapshotWords(snapshot)} (as last decided)`}
                                    {deciding((decision) => decision.kind === KIND.SNAPSHOT_INTERVAL)}
                                </>,
                                change({ view: "propose", kind: "snapshots" }),
                            ]}
                        />
                    </Table>
                    <Heading>Limits</Heading>
                    <Table id="limit-settings">
                        {LIMITS.map((limit) => (
                            <Row
                                key={limit.name}
                                id="setting-limit"
                                data={limit.name}
                                cells={[
                                    <>
                                        {limit.label}
                                        <Info tip={limit.tip} section="limits" />
                                    </>,
                                    <>
                                        {limit.says(settings[limit.setting].value)}
                                        {deciding((decision) => decision.kind === limit.kind)}
                                    </>,
                                    change({ view: "propose", kind: "limit", what: limit.name }),
                                ]}
                            />
                        ))}
                    </Table>
                </>
            )}
            <Heading>
                Frozen accounts
                <Info tip="Nobody can act as a frozen account until the producers unfreeze it. Listed here: the accounts frozen by one of the last 32 decisions. Any account can be asked about by its name." section="kinds" />
            </Heading>
            {frozen && frozen.length > 0 ? (
                <Table id="frozen-list">
                    {frozen.map((one) => (
                        <FrozenRow key={String(one.value)} c={c} account={one} />
                    ))}
                </Table>
            ) : frozen ? (
                <Card id="none-frozen">None of the last decisions that are kept froze an account.</Card>
            ) : results.error ? (
                <Unread what="The last decisions" problem={refusalWords(results.error)} onRetry={results.retry} />
            ) : (
                <Reading />
            )}
            <div className="flex flex-wrap items-end gap-2.5">
                <Field id="frozen-account" label="Is an account frozen?" hint="account name" value={account} onChange={setAccount} />
                <Button onPress={() => c.go({ view: "service", account: account.trim() })} disabled={!accountOf(account)} id="look-up">
                    Look up
                </Button>
            </div>
            {producer ? null : <Soft>Only a producer in force proposes a change.</Soft>}
        </View>
    );
};
