import { type ReactNode, useState } from "react";

import { AccountList, AccountName, Button, Card, ChangeWords, Chip, Field, Go, GoButton, Heading, Info, Reading, ReleaseName, Row, Soft, Table, Unread, View } from "@/components/parts";
import { decisionsQuery } from "@/generated/decisions.pql";
import { frozenQuery } from "@/generated/frozen.pql";
import { releasesQuery } from "@/generated/releases.pql";
import { resultsQuery } from "@/generated/results.pql";
import { runningQuery } from "@/generated/running.pql";
import { upgradeQuery } from "@/generated/upgrade.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import type { Ctx, Note } from "@/lib/ctx";
import { KIND, OUTCOME } from "@/lib/plugin";
import type { AccountRelease, Change } from "@/lib/types";
import { accountOf, fingerprint, nameOf, placeOf, refusalWords, sameBytes, versionOf, when } from "@/lib/words";

import { readyFor } from "./decisions";

const Signs = ({ of }: { of: Uint8Array }) => <span className="font-mono text-[13px] tracking-wide whitespace-nowrap">{fingerprint(of)}</span>;

const FOLDER = "A short form of the hash that names the whole folder: its code and its pages. Two nodes that show the same signs for an account run the same code and pages.";

const Code = ({ code }: { code: AccountRelease["code"] }) =>
    code.length === 0 ? (
        <span className="text-muted-foreground">no code</span>
    ) : (
        <>
            {code.map((file) => (
                <div key={`${file.sub}:${file.name}`}>
                    {file.name}
                    {file.sub ? ` (sub-account ${file.sub})` : ""} <Signs of={file.hash} />
                </div>
            ))}
        </>
    );

export const Releases = ({ c }: { c: Ctx }) => {
    const named = useLiveQuery(c.plugin, "releases", releasesQuery, {}, c.user);
    const results = useLiveQuery(c.plugin, "results", resultsQuery, {}, c.user);
    const [account, setAccount] = useState("");
    const list = named.data?.releases;
    const made = results.data?.results?.filter((result) => (result.kind === KIND.UPGRADE || result.kind === KIND.GO_BACK) && result.outcome === OUTCOME.APPLIED);
    return (
        <View
            id="releases"
            title={
                <>
                    Releases
                    <Info tip="A release names, for each system account in it, the folder that account would run: its code and its pages. A producer names a release; the producers then decide, and one decision moves every account in it together." section="upgrade" />
                </>
            }
        >
            {!list ? (
                named.error ? (
                    <Unread what="The named releases" problem={refusalWords(named.error)} onRetry={named.retry} />
                ) : (
                    <Reading />
                )
            ) : list.length === 0 ? (
                <Card id="no-releases">No release is named.</Card>
            ) : (
                <Table id="release-list" head={["Release", "Named by", "Accounts", "Needs node", "", ""]}>
                    {list.map((release) => (
                        <Row
                            key={placeOf(release.id)}
                            id="release-row"
                            data={placeOf(release.id)}
                            cells={[
                                <b>
                                    <ReleaseName id={release.id} releases={list} />
                                </b>,
                                <>
                                    <AccountName account={release.by} />
                                    <Soft>{when(release.named)}</Soft>
                                </>,
                                release.accounts.length,
                                release.node ? versionOf(release.node) : "",
                                release.until === null ? <Chip look="warn">deciding</Chip> : <Soft>named until {when(release.until)}</Soft>,
                                <GoButton to={{ view: "release", place: placeOf(release.id) }} id="open-release">
                                    Open
                                </GoButton>,
                            ]}
                        />
                    ))}
                </Table>
            )}
            <Soft id="naming-not-here">This page lists the releases that are named. It does not name one yet.</Soft>

            <Heading>
                Upgrades made
                <Info tip="Going back reads what each account ran before from the upgrade's own record, which is kept for the last eight upgrades." section="upgrade" />
            </Heading>
            {!made ? (
                results.error ? (
                    <Unread what="The last decisions" problem={refusalWords(results.error)} onRetry={results.retry} />
                ) : (
                    <Reading />
                )
            ) : made.length === 0 ? (
                <Card id="no-upgrades">No upgrade is among the last decisions that are kept.</Card>
            ) : (
                <Table id="upgrade-list">
                    {made.map((result) => (
                        <Row
                            key={result.id}
                            id="upgrade-row"
                            data={String(result.id)}
                            cells={[
                                <>
                                    <ChangeWords kind={result.kind} change={result.change} releases={list ?? undefined} />
                                    <Soft>
                                        decision {result.id} · {when(result.at)}
                                    </Soft>
                                </>,
                                <GoButton to={{ view: "upgrade", result: result.id }} id="open-upgrade">
                                    Open
                                </GoButton>,
                            ]}
                        />
                    ))}
                </Table>
            )}

            <Heading>What one account runs</Heading>
            <div className="flex flex-wrap items-end gap-2.5">
                <Field id="service-account" label="Account" hint="account name" value={account} onChange={setAccount} />
                <Button onPress={() => c.go({ view: "service", account: account.trim() })} disabled={!accountOf(account)} id="show-service">
                    Show
                </Button>
            </div>
        </View>
    );
};

export const ReleaseView = ({ c, place }: { c: Ctx; place: string }) => {
    const named = useLiveQuery(c.plugin, "releases", releasesQuery, {}, c.user);
    const open = useLiveQuery(c.plugin, "decisions", decisionsQuery, c.me.producer ? {} : undefined, c.user);
    const under = { label: "Releases", to: { view: "releases" } as const };
    const list = named.data?.releases;
    if (!list)
        return (
            <View id="release" title="Release" under={under}>
                {named.error ? <Unread what="This release" problem={refusalWords(named.error)} onRetry={named.retry} /> : <Reading />}
            </View>
        );
    const release = list.find((one) => placeOf(one.id) === place);
    if (!release)
        return (
            <View id="release" title="Release" under={under}>
                <Card id="no-release">No release of that name is named now: it was decided, or its time passed, or it never was.</Card>
            </View>
        );
    const about = open.data?.decisions?.find((decision) => decision.kind === KIND.UPGRADE && sameBytes((decision.change as Change).release ?? new Uint8Array(), release.id));
    const ready = release.node ? readyFor(c.network, release.node) : [];
    const here = { view: "release", place } as const;
    const words = (
        <>
            Upgrade to the release <ReleaseName id={release.id} releases={list} />
        </>
    );
    const propose = () =>
        c.send(
            () =>
                c.plugin.call("propose_upgrade", { release: release.id }).then(
                    (id): Note => ({ ok: true, title: "Proposed", lines: [words], next: id === null ? { label: "Decisions", to: { view: "decisions" } } : { label: "Open the decision", to: { view: "decision", id } }, decision: id ?? undefined }),
                ),
            here,
        );
    let step: ReactNode = null;
    if (about)
        step = (
            <GoButton to={{ view: "decision", id: about.id }} look="main" id="open-decision">
                Open the decision
            </GoButton>
        );
    else if (c.me.producer)
        step = (
            <Button look="main" onPress={propose} disabled={c.busy} id="propose-upgrade">
                Propose this upgrade
            </Button>
        );
    return (
        <View id="release" title={<ReleaseName id={release.id} releases={list} />} under={under} step={step}>
            <Soft>
                Named by <AccountName account={release.by} /> on {when(release.named)} · {release.until === null ? "a decision for it is open" : `named until ${when(release.until)}`} · published as the folder <Signs of={release.folder} />
            </Soft>
            {release.node ? (
                <Card id="release-needs">
                    Needs node software {versionOf(release.node)} or later: {ready.length} of {c.network?.producers.length ?? 0} producers say theirs is (<AccountList accounts={ready} />).
                    <Info tip="Each producer states the software its node runs, on its own page. An upgrade that newer nodes are needed for should wait until enough of them say so." section="upgrade" />
                </Card>
            ) : null}
            <Heading>What each account would run</Heading>
            <Table
                id="release-accounts"
                head={[
                    "Account",
                    <>
                        Folder
                        <Info tip={FOLDER} section="upgrade" />
                    </>,
                    "Code",
                ]}
            >
                {release.accounts.map((one) => (
                    <Row
                        key={String(one.account.value)}
                        id="release-account"
                        data={nameOf(one.account)}
                        cells={[<AccountName account={one.account} to={{ view: "service", account: nameOf(one.account) }} />, <Signs of={one.folder} />, <Code code={one.code} />]}
                    />
                ))}
            </Table>
        </View>
    );
};

export const UpgradeView = ({ c, result }: { c: Ctx; result: number }) => {
    const made = useLiveQuery(c.plugin, "upgrade", upgradeQuery, { result }, c.user);
    const under = { label: "Releases", to: { view: "releases" } as const };
    if (!made.data)
        return (
            <View id="upgrade" title={`The upgrade of decision ${result}`} under={under}>
                {made.error ? <Unread what="This upgrade" problem={refusalWords(made.error)} onRetry={made.retry} /> : <Reading />}
            </View>
        );
    const upgrade = made.data.upgrade;
    if (!upgrade)
        return (
            <View id="upgrade" title={`The upgrade of decision ${result}`} under={under}>
                {made.error ? (
                    <Unread what="This upgrade" problem={refusalWords(made.error)} onRetry={made.retry} />
                ) : (
                    <Card id="no-upgrade">No upgrade of this number is kept: the number is no upgrade's, or eight upgrades were made after it.</Card>
                )}
            </View>
        );
    const here = { view: "upgrade", result } as const;
    const back = () =>
        c.send(
            () =>
                c.plugin.call("propose_number", { kind: KIND.GO_BACK, value: result }).then(
                    (id): Note => ({
                        ok: true,
                        title: "Proposed",
                        lines: [`Go back from the upgrade of decision ${result}`],
                        next: id === null ? { label: "Decisions", to: { view: "decisions" } } : { label: "Open the decision", to: { view: "decision", id } },
                        decision: id ?? undefined,
                    }),
                ),
            here,
        );
    return (
        <View
            id="upgrade"
            under={under}
            title={
                upgrade.release ? (
                    <>
                        The upgrade to {upgrade.label ? `${upgrade.label} ` : ""}
                        <Signs of={upgrade.release} />
                    </>
                ) : (
                    `The going back of decision ${result}`
                )
            }
            step={
                c.me.producer ? (
                    <Button look="no" onPress={back} disabled={c.busy} id="propose-go-back">
                        Propose to go back
                    </Button>
                ) : null
            }
        >
            <Soft>Decision {upgrade.result}. Going back is one decision, like the upgrade was: every account below returns to what it ran before, together.</Soft>
            <Table id="upgrade-before" head={["Account", "Ran before", "Code"]}>
                {upgrade.before.map((one) => (
                    <Row
                        key={String(one.account.value)}
                        id="before-row"
                        data={nameOf(one.account)}
                        cells={[
                            <AccountName account={one.account} to={{ view: "service", account: nameOf(one.account) }} />,
                            one.was ? <Signs of={one.was.folder} /> : <span className="text-muted-foreground">nothing by a decision: there is nothing to go back to</span>,
                            one.was ? <Code code={one.was.code} /> : "",
                        ]}
                    />
                ))}
            </Table>
        </View>
    );
};

export const ServiceView = ({ c, account }: { c: Ctx; account: string }) => {
    const asked = accountOf(account);
    const runs = useLiveQuery(c.plugin, "running", runningQuery, asked ? { account: asked } : undefined, c.user);
    const held = useLiveQuery(c.plugin, "frozen", frozenQuery, asked ? { account: asked } : undefined, c.user);
    const under = { label: "Releases", to: { view: "releases" } as const };
    if (!asked)
        return (
            <View id="service" title={account} under={under}>
                <Card id="no-account">That is not an account's name.</Card>
            </View>
        );
    const frozen = !!held.data?.frozen;
    const here = { view: "service", account } as const;
    const unfreeze = () =>
        c.send(
            () =>
                c.plugin.call("propose_account", { kind: KIND.UNFREEZE, account }).then(
                    (id): Note => ({
                        ok: true,
                        title: "Proposed",
                        lines: [
                            <>
                                Unfreeze the account <AccountName account={account} />
                            </>,
                        ],
                        next: id === null ? { label: "Decisions", to: { view: "decisions" } } : { label: "Open the decision", to: { view: "decision", id } },
                        decision: id ?? undefined,
                    }),
                ),
            here,
        );
    return (
        <View
            id="service"
            under={under}
            title={
                <>
                    <AccountName account={account} /> {frozen ? <Chip look="no" id="frozen">frozen by a decision</Chip> : null}
                </>
            }
            step={
                !c.me.producer || !held.data ? null : frozen ? (
                    <Button onPress={unfreeze} disabled={c.busy} id="propose-unfreeze">
                        Propose to unfreeze
                    </Button>
                ) : (
                    <Go to={{ view: "propose", kind: "freeze", what: account }} id="to-freeze">
                        Propose to freeze
                    </Go>
                )
            }
        >
            {!runs.data ? (
                runs.error ? (
                    <Unread what="What this account runs" problem={refusalWords(runs.error)} onRetry={runs.retry} />
                ) : (
                    <Reading />
                )
            ) : !runs.data.running ? (
                runs.error ? (
                    <Unread what="What this account runs" problem={refusalWords(runs.error)} onRetry={runs.retry} />
                ) : (
                    <Card id="runs-nothing">No decision of the producers has made anything for this account.</Card>
                )
            ) : (
                <Table id="runs">
                    <Row
                        cells={[
                            <span className="text-muted-foreground">
                                Folder
                                <Info tip={FOLDER} section="upgrade" />
                            </span>,
                            <Signs of={runs.data.running.folder} />,
                        ]}
                    />
                    <Row cells={[<span className="text-muted-foreground">Code</span>, <Code code={runs.data.running.code} />]} />
                    <Row
                        cells={[
                            <span className="text-muted-foreground">The folder it ran before</span>,
                            runs.data.running.before ? <Signs of={runs.data.running.before} /> : <span className="text-muted-foreground">none</span>,
                        ]}
                    />
                </Table>
            )}
            {held.error && !held.data?.frozen ? <Soft>Whether a decision froze it could not be read: {refusalWords(held.error)}</Soft> : null}
        </View>
    );
};
