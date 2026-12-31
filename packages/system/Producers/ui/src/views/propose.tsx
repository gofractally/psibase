import { type ReactNode, useState } from "react";

import { AccountList, AccountName, Button, Card, Field, Go, Info, Reading, Soft, Unread, View } from "@/components/parts";
import { candidatesQuery } from "@/generated/candidates.pql";
import { settingsQuery } from "@/generated/settings.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import type { Ctx, Note } from "@/lib/ctx";
import { KIND } from "@/lib/plugin";
import type { ProposeKind, Route } from "@/lib/routes";
import { type Account, LIMITS, type LimitName, count, nameOf, refusalWords, snapshotWords } from "@/lib/words";

const KINDS: { to: Route; title: string; says: string }[] = [
    { to: { view: "propose", kind: "admit" }, title: "Admit a producer", says: "An offered node joins the set." },
    { to: { view: "propose", kind: "remove" }, title: "Remove a producer", says: "A producer leaves the set." },
    { to: { view: "propose", kind: "set" }, title: "The form and the whole set", says: "CFT or BFT, and exactly who produces." },
    { to: { view: "propose", kind: "most" }, title: "Most producers", says: "How large the set may grow." },
    { to: { view: "releases" }, title: "Upgrade to a release", says: "System accounts run new code and pages, together." },
    { to: { view: "propose", kind: "limit" }, title: "A limit", says: "Block size, calls, services and events." },
    { to: { view: "propose", kind: "snapshots" }, title: "Snapshots", says: "How often the chain marks a point new nodes can start from." },
    { to: { view: "propose", kind: "freeze" }, title: "Freeze an account", says: "Nobody can act as a frozen account." },
    { to: { view: "propose", kind: "unfreeze" }, title: "Unfreeze an account", says: "A frozen account is given back." },
];
const TITLES: Record<ProposeKind, string> = {
    admit: "Admit a producer",
    remove: "Remove a producer",
    set: "The form and the whole set",
    most: "Most producers",
    snapshots: "Snapshots",
    limit: "A limit",
    freeze: "Freeze an account",
    unfreeze: "Unfreeze an account",
};

const INTERVALS = [0, 3600, 6 * 3600, 12 * 3600, 86400, 7 * 86400];

const typedNumber = (text: string): number | null => (/^(0|[1-9][0-9]{0,9})$/.test(text.trim()) && Number(text.trim()) <= 0xffffffff ? Number(text.trim()) : null);

const SELECT = "border-input bg-background text-foreground mt-1 block w-full max-w-md rounded-md border px-2.5 py-2 text-sm";

const Choice = ({ id, label, value, options, onChange }: { id: string; label: ReactNode; value: string; options: [string, string][]; onChange: (value: string) => void }) => (
    <label className="mt-3 block text-[13px]">
        <span className="text-muted-foreground">{label}</span>
        <select className={SELECT} value={value} onChange={(event) => onChange(event.target.value)} data-testid={id}>
            {options.map(([key, words]) => (
                <option key={key} value={key}>
                    {words}
                </option>
            ))}
        </select>
    </label>
);

const proposed = (words: ReactNode) => (id: number | null): Note => ({
    ok: true,
    title: "Proposed",
    lines: [words],
    next: id === null ? { label: "Decisions", to: { view: "decisions" } } : { label: "Open the decision", to: { view: "decision", id } },
    decision: id ?? undefined,
});

export const Propose = ({ c, kind, what }: { c: Ctx; kind?: ProposeKind; what?: string }) => {
    const producer = c.me.producer;
    const offers = useLiveQuery(c.plugin, "candidates", candidatesQuery, producer && (kind === "admit" || kind === "set") ? {} : undefined, c.user);
    const settings = useLiveQuery(c.plugin, "settings", settingsQuery, producer && (kind === "most" || kind === "limit") ? {} : undefined, c.user);
    const [account, setAccount] = useState(what ?? "");
    const [bft, setBft] = useState<boolean>();
    const [chosen, setChosen] = useState<Set<string>>();
    const [number, setNumber] = useState("");
    const [seconds, setSeconds] = useState("86400");

    if (!producer)
        return (
            <View id="propose" title="Propose a change">
                <Card id="only-producers">Only a producer in force opens a decision.</Card>
            </View>
        );
    if (!kind)
        return (
            <View
                id="propose"
                title={
                    <>
                        Propose a change
                        <Info tip="One decision is one change. Proposing counts as your yes. Proposing a change that is already open adds your yes to it." section="life" />
                    </>
                }
                under={{ label: "Decisions", to: { view: "decisions" } }}
            >
                <div className="grid grid-cols-[repeat(auto-fit,minmax(220px,1fr))] gap-2.5" data-testid="kinds">
                    {KINDS.map((one) => (
                        <Go key={one.title} to={one.to} className="bg-card hover:border-primary block rounded-xl border p-3.5">
                            <div className="font-semibold">{one.title}</div>
                            <Soft>{one.says}</Soft>
                        </Go>
                    ))}
                </div>
                <Soft>
                    Going back from an upgrade is proposed from the upgrade's own page, under <Go to={{ view: "releases" }}>Releases</Go>.
                </Soft>
            </View>
        );

    const here: Route = { view: "propose", kind, what };
    const network = c.network;
    const counts = (
        <Soft id="counts-as-yes">
            Counts as your yes{network ? `: 1 of the ${network.needed} needed.` : "."}
        </Soft>
    );
    const frame = (form: ReactNode, send: (() => void) | null, ready: boolean) => (
        <View id={`propose-${kind}`} title={TITLES[kind]} under={{ label: "Propose a change", to: { view: "propose" } }}>
            {form}
            {send ? (
                <div className="mt-4 flex flex-wrap items-center gap-2.5">
                    <Button look="main" onPress={send} disabled={c.busy || !ready} id="propose-this">
                        Propose this change
                    </Button>
                    {counts}
                </div>
            ) : null}
        </View>
    );
    const ofAccount = (kindNumber: number, words: (name: string) => ReactNode) => () => {
        const name = account.trim();
        c.send(() => c.plugin.call("propose_account", { kind: kindNumber, account: name }).then(proposed(words(name))), here);
    };
    const ofNumber = (kindNumber: number, value: number, words: ReactNode) => () => c.send(() => c.plugin.call("propose_number", { kind: kindNumber, value }).then(proposed(words)), here);

    switch (kind) {
        case "admit": {
            const page = offers.data?.candidates;
            if (!page) return frame(offers.error ? <Unread what="The offered nodes" problem={refusalWords(offers.error)} onRetry={offers.retry} /> : <Reading />, null, false);
            const proven = page.candidates.filter((offer) => !offer.producer && offer.proven).map((offer) => nameOf(offer.account));
            const names = what && !proven.includes(what) ? [what, ...proven] : proven;
            if (names.length === 0) return frame(<Card id="none-proven">No offered node has a proven key.</Card>, null, false);
            const picked = names.includes(account) ? account : names[0];
            return frame(
                <Choice id="pick-account" label="Offered node" value={picked} options={names.map((name) => [name, `@${name}`])} onChange={setAccount} />,
                () =>
                    c.send(
                        () =>
                            c.plugin.call("propose_account", { kind: KIND.ADMIT, account: picked }).then(
                                proposed(
                                    <>
                                        Admit <AccountName account={picked} /> as a producer
                                    </>,
                                ),
                            ),
                        here,
                    ),
                true,
            );
        }
        case "remove": {
            if (!network) return frame(<Reading />, null, false);
            const names = network.producers.map((seat) => nameOf(seat.account));
            const picked = names.includes(account) ? account : names[0];
            return frame(
                <Choice id="pick-account" label="Producer" value={picked} options={names.map((name) => [name, `@${name}`])} onChange={setAccount} />,
                () =>
                    c.send(
                        () =>
                            c.plugin.call("propose_account", { kind: KIND.REMOVE, account: picked }).then(
                                proposed(
                                    <>
                                        Remove <AccountName account={picked} /> from the producers
                                    </>,
                                ),
                            ),
                        here,
                    ),
                true,
            );
        }
        case "set": {
            const page = offers.data?.candidates;
            if (!network || !page) return frame(offers.error ? <Unread what="The offered nodes" problem={refusalWords(offers.error)} onRetry={offers.retry} /> : <Reading />, null, false);
            const inForce = network.producers.map((seat) => seat.account);
            const offered = page.candidates.filter((offer) => !offer.producer && offer.proven).map((offer) => offer.account);
            const all: Account[] = [...inForce, ...offered];
            const on = chosen ?? new Set(inForce.map(nameOf));
            const form = bft ?? network.bft;
            const picked = all.filter((one) => on.has(nameOf(one)));
            const flip = (name: string) => {
                const next = new Set(on);
                if (next.has(name)) next.delete(name);
                else next.add(name);
                setChosen(next);
            };
            return frame(
                <>
                    <Choice
                        id="pick-form"
                        label="Form"
                        value={form ? "bft" : "cft"}
                        options={[
                            ["cft", "CFT: keeps going while more than half are up"],
                            ["bft", "BFT: stays right even if fewer than a third lie"],
                        ]}
                        onChange={(value) => setBft(value === "bft")}
                    />
                    <fieldset className="mt-3 text-sm">
                        <legend className="text-muted-foreground text-[13px]">Who produces</legend>
                        {all.map((one) => {
                            const name = nameOf(one);
                            return (
                                <label key={name} className="mt-1 flex items-center gap-2">
                                    <input type="checkbox" checked={on.has(name)} onChange={() => flip(name)} data-testid="pick-producer" data-account={name} />
                                    <AccountName account={one} />
                                    {inForce.includes(one) ? null : <span className="text-muted-foreground">(offered)</span>}
                                </label>
                            );
                        })}
                    </fieldset>
                </>,
                () =>
                    c.send(
                        () =>
                            c.plugin.call("propose_set", { bft: form, producers: picked.map(nameOf) }).then(
                                proposed(
                                    <>
                                        {form ? "BFT" : "CFT"} with <AccountList accounts={picked} />
                                    </>,
                                ),
                            ),
                        here,
                    ),
                picked.length > 0,
            );
        }
        case "most": {
            const limit = settings.data?.settings?.maxProducers;
            if (!limit) return frame(settings.error ? <Unread what="The settings" problem={refusalWords(settings.error)} onRetry={settings.retry} /> : <Reading />, null, false);
            const value = typedNumber(number);
            return frame(
                <Field id="number" number label={`Most producers (now ${count(limit.value)}; from ${count(limit.least)} to ${count(limit.most)})`} value={number} onChange={setNumber} />,
                value === null ? () => undefined : ofNumber(KIND.MAX_PRODUCERS, value, <>At most {count(value)} producers</>),
                value !== null,
            );
        }
        case "snapshots": {
            const value = Number(seconds);
            return frame(
                <Choice id="pick-interval" label="Snapshots" value={seconds} options={INTERVALS.map((interval) => [String(interval), snapshotWords(interval)])} onChange={setSeconds} />,
                ofNumber(KIND.SNAPSHOT_INTERVAL, value, snapshotWords(value)),
                true,
            );
        }
        case "limit": {
            const read = settings.data?.settings;
            if (!read) return frame(settings.error ? <Unread what="The settings" problem={refusalWords(settings.error)} onRetry={settings.retry} /> : <Reading />, null, false);
            const limit = LIMITS.find((one) => one.name === what) ?? LIMITS[0];
            const now = read[limit.setting];
            const value = typedNumber(number);
            return frame(
                <>
                    <Choice
                        id="pick-limit"
                        label="Limit"
                        value={limit.name}
                        options={LIMITS.map((one) => [one.name, `${one.label} (now ${one.says(read[one.setting].value)})`])}
                        onChange={(name) => {
                            setNumber("");
                            c.go({ view: "propose", kind: "limit", what: name as LimitName });
                        }}
                    />
                    <Field
                        id="number"
                        number
                        label={
                            <>
                                New value{limit.unit ? `, in ${limit.unit}` : ""} (from {count(now.least)} to {count(now.most)})
                                <Info tip={limit.tip} section="limits" />
                            </>
                        }
                        value={number}
                        onChange={setNumber}
                    />
                </>,
                value === null
                    ? () => undefined
                    : ofNumber(
                          limit.kind,
                          value,
                          <>
                              {limit.label}: {limit.says(value)}
                          </>,
                      ),
                value !== null,
            );
        }
        case "freeze":
            return frame(
                <Field id="account" label="Account to freeze" hint="account name" value={account} onChange={setAccount} />,
                ofAccount(KIND.FREEZE, (name) => (
                    <>
                        Freeze the account <AccountName account={name} />
                    </>
                )),
                account.trim().length > 0,
            );
        case "unfreeze":
            return frame(
                <Field id="account" label="Account to unfreeze" hint="account name" value={account} onChange={setAccount} />,
                ofAccount(KIND.UNFREEZE, (name) => (
                    <>
                        Unfreeze the account <AccountName account={name} />
                    </>
                )),
                account.trim().length > 0,
            );
    }
};
