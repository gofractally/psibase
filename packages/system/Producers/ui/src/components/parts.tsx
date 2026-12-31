import { type ReactNode, createContext, useContext, useId, useState } from "react";

import { KIND } from "@/lib/plugin";
import { type Route, pathOf } from "@/lib/routes";
import type { Change, Release } from "@/lib/types";
import { type Account, LIMITS, count, fingerprint, hasKey, nameOf, sameBytes, snapshotWords } from "@/lib/words";

export const Nav = createContext<(to: Route) => void>(() => undefined);

const LINK = "text-primary underline underline-offset-2 hover:no-underline";

export const Go = ({ to, children, className = LINK, id }: { to: Route; children: ReactNode; className?: string; id?: string }) => {
    const go = useContext(Nav);
    return (
        <a
            href={pathOf(to)}
            className={className}
            data-testid={id}
            onClick={(event) => {
                if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
                event.preventDefault();
                go(to);
            }}
        >
            {children}
        </a>
    );
};

const BUTTON = "inline-flex items-center justify-center rounded-md border px-3.5 py-2 text-sm font-semibold disabled:opacity-50";
const LOOKS = {
    main: `${BUTTON} border-primary bg-primary text-primary-foreground`,
    second: `${BUTTON} border-border bg-background text-foreground hover:bg-muted`,
    no: `${BUTTON} border-destructive bg-background text-destructive`,
    link: "text-primary text-sm underline underline-offset-2 hover:no-underline disabled:opacity-50",
};
export type Look = keyof typeof LOOKS;

export const Button = ({ look = "second", onPress, disabled, children, id }: { look?: Look; onPress: () => void; disabled?: boolean; children: ReactNode; id?: string }) => (
    <button type="button" className={LOOKS[look]} onClick={onPress} disabled={disabled} data-testid={id} {...(look === "main" ? { "data-main": "" } : {})}>
        {children}
    </button>
);

export const GoButton = ({ to, look = "second", children, id }: { to: Route; look?: Look; children: ReactNode; id?: string }) => {
    const go = useContext(Nav);
    return (
        <a
            href={pathOf(to)}
            className={LOOKS[look]}
            data-testid={id}
            {...(look === "main" ? { "data-main": "" } : {})}
            onClick={(event) => {
                if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
                event.preventDefault();
                go(to);
            }}
        >
            {children}
        </a>
    );
};

export const AccountName = ({ account, to }: { account: Account | string; to?: Route }) => {
    const name = typeof account === "string" ? account : nameOf(account);
    const style = "font-mono text-[0.95em] font-medium whitespace-nowrap";
    return to ? (
        <Go to={to} className={`${style} underline-offset-2 hover:underline`}>
            <span data-account={name}>@{name}</span>
        </Go>
    ) : (
        <span className={style} data-account={name}>
            @{name}
        </span>
    );
};

export const AccountList = ({ accounts, linked = false }: { accounts: readonly Account[]; linked?: boolean }) =>
    accounts.length === 0 ? (
        <span className="text-muted-foreground">–</span>
    ) : (
        <>
            {accounts.map((account, at) => (
                <span key={String(account.value)}>
                    {at > 0 ? ", " : ""}
                    <AccountName account={account} to={linked ? { view: "producer", account: nameOf(account) } : undefined} />
                </span>
            ))}
        </>
    );

export const Info = ({ tip, section }: { tip: string; section?: string }) => {
    const [open, setOpen] = useState(false);
    const note = useId();
    return (
        <span className="relative inline-block align-middle">
            <button
                type="button"
                aria-label="More about this"
                aria-expanded={open}
                aria-controls={note}
                className="text-muted-foreground border-muted-foreground ml-1 inline-grid size-[17px] place-items-center rounded-full border font-serif text-[11px] font-bold italic"
                onClick={() => setOpen(!open)}
                data-testid="info"
            >
                i
            </button>
            {open ? (
                <span id={note} role="note" className="bg-popover text-popover-foreground absolute top-6 left-0 z-20 block w-72 rounded-lg border p-3 text-left text-[13px] font-normal shadow-md" data-testid="info-note">
                    {tip}
                    {section ? (
                        <>
                            {" "}
                            <Go to={{ view: "about", section }}>How this works</Go>
                        </>
                    ) : null}
                </span>
            ) : null}
        </span>
    );
};

export const Card = ({ children, look = "plain", id }: { children: ReactNode; look?: "plain" | "next" | "wait"; id?: string }) => (
    <div
        className={`mt-3 rounded-xl border p-3.5 ${look === "next" ? "border-primary bg-card" : look === "wait" ? "border-transparent bg-amber-100 text-amber-950 dark:bg-amber-950 dark:text-amber-100" : "bg-card"}`}
        data-testid={id}
    >
        {children}
    </div>
);

export const Step = ({ children, step, look, id }: { children: ReactNode; step?: ReactNode; look?: "plain" | "next" | "wait"; id?: string }) => (
    <Card look={look} id={id}>
        <div className="flex flex-wrap items-center gap-3">
            <div className="min-w-0 flex-1">{children}</div>
            {step}
        </div>
    </Card>
);

export const Chip = ({ children, look = "plain", id }: { children: ReactNode; look?: "plain" | "yes" | "no" | "warn"; id?: string }) => (
    <span
        className={`bg-muted inline-block rounded-full px-2 py-px text-xs whitespace-nowrap ${
            look === "yes" ? "text-green-700 dark:text-green-400" : look === "no" ? "text-destructive" : look === "warn" ? "text-amber-700 dark:text-amber-400" : "text-muted-foreground"
        }`}
        data-testid={id}
    >
        {children}
    </span>
);

export const Soft = ({ children, id }: { children: ReactNode; id?: string }) => (
    <div className="text-muted-foreground text-[13px]" data-testid={id}>
        {children}
    </div>
);

export const View = ({ id, title, under, step, children }: { id: string; title: ReactNode; under?: { label: string; to: Route }; step?: ReactNode; children?: ReactNode }) => (
    <section data-testid={`view-${id}`} data-view={id}>
        {under ? (
            <div className="text-muted-foreground mb-1 text-[13px]">
                <Go to={under.to}>{under.label}</Go>
            </div>
        ) : null}
        <div className="mb-3 flex flex-wrap items-center gap-3">
            <h1 className="min-w-0 flex-1 text-[22px] font-semibold" data-testid="title">
                {title}
            </h1>
            {step}
        </div>
        {children}
    </section>
);

export const Heading = ({ children }: { children: ReactNode }) => <h2 className="mt-6 mb-2 text-base font-semibold">{children}</h2>;

export const Tile = ({ name, value, under, id }: { name: ReactNode; value: ReactNode; under?: ReactNode; id?: string }) => (
    <div className="bg-card rounded-xl border p-3.5" data-testid={id}>
        <div className="text-muted-foreground text-xs">{name}</div>
        <div className="mt-0.5 text-2xl font-semibold">{value}</div>
        {under ? <div className="text-muted-foreground text-xs">{under}</div> : null}
    </div>
);
export const Tiles = ({ children }: { children: ReactNode }) => <div className="grid grid-cols-[repeat(auto-fit,minmax(170px,1fr))] gap-2.5">{children}</div>;

export const Table = ({ head, children, id }: { head?: ReactNode[]; children: ReactNode; id?: string }) => (
    <div className="bg-card overflow-x-auto rounded-xl border">
        <table className="w-full border-collapse text-left text-sm" data-testid={id}>
            {head ? (
                <thead>
                    <tr>
                        {head.map((cell, at) => (
                            <th key={at} className="text-muted-foreground border-b px-3 py-2 text-xs font-semibold">
                                {cell}
                            </th>
                        ))}
                    </tr>
                </thead>
            ) : null}
            <tbody>{children}</tbody>
        </table>
    </div>
);
export const Row = ({ cells, id, data }: { cells: ReactNode[]; id?: string; data?: string }) => (
    <tr className="border-b last:border-b-0" data-testid={id} data-row={data}>
        {cells.map((cell, at) => (
            <td key={at} className="px-3 py-2 align-top">
                {cell}
            </td>
        ))}
    </tr>
);

export const Field = ({
    id,
    label,
    value,
    onChange,
    hint,
    long,
    number,
}: {
    id: string;
    label: ReactNode;
    value: string;
    onChange: (value: string) => void;
    hint?: string;
    long?: boolean;
    number?: boolean;
}) => {
    const box = "border-input bg-background text-foreground mt-1 block w-full max-w-md rounded-md border px-2.5 py-2 text-sm";
    return (
        <label className="mt-3 block text-[13px]">
            <span className="text-muted-foreground">{label}</span>
            {long ? (
                <textarea className={`${box} min-h-24 max-w-2xl font-mono`} value={value} placeholder={hint} onChange={(event) => onChange(event.target.value)} data-testid={id} spellCheck={false} />
            ) : (
                <input
                    className={box}
                    type="text"
                    inputMode={number ? "numeric" : undefined}
                    value={value}
                    placeholder={hint}
                    onChange={(event) => onChange(event.target.value)}
                    data-testid={id}
                    autoComplete="off"
                    spellCheck={false}
                />
            )}
        </label>
    );
};

export const Reading = () => (
    <p role="status" className="text-muted-foreground py-6 text-sm" data-testid="reading">
        Reading…
    </p>
);

export const Unread = ({ what, problem, onRetry }: { what: string; problem: string; onRetry: () => void }) => (
    <p role="alert" className="flex flex-wrap items-center gap-3 py-6 text-sm" data-testid="unread">
        <span>
            {what} could not be read: {problem}
        </span>
        <Button onPress={onRetry} id="try-again">
            Try again
        </Button>
    </p>
);

export const KeyText = ({ id, keyBytes }: { id: Uint8Array; keyBytes: Uint8Array }) =>
    hasKey(keyBytes) ? (
        <span className="font-mono text-[13px] tracking-wide whitespace-nowrap" data-testid="key">
            {fingerprint(id)}
        </span>
    ) : (
        <span className="text-muted-foreground" data-testid="key">
            no key
        </span>
    );

export const ReleaseName = ({ id, releases }: { id: Uint8Array; releases?: readonly Release[] }) => {
    const named = releases?.find((release) => sameBytes(release.id, id));
    return (
        <>
            {named?.label ? `${named.label} ` : ""}
            <span className="font-mono text-[0.9em] tracking-wide whitespace-nowrap">{fingerprint(id)}</span>
        </>
    );
};

export const ChangeWords = ({ kind, change, releases }: { kind: number; change: Change; releases?: readonly Release[] }) => {
    const limit = LIMITS.find((one) => one.kind === kind);
    if (limit) {
        const value = change[limit.member] ?? 0;
        return (
            <>
                {limit.label}: {limit.says(value)}
            </>
        );
    }
    const account = change.account ?? { value: 0n };
    switch (kind) {
        case KIND.ADMIT:
            return (
                <>
                    Admit <AccountName account={account} /> as a producer
                </>
            );
        case KIND.REMOVE:
            return (
                <>
                    Remove <AccountName account={account} /> from the producers
                </>
            );
        case KIND.SET:
            return (
                <>
                    {change.bft ? "BFT" : "CFT"} with <AccountList accounts={change.producers ?? []} />
                </>
            );
        case KIND.MAX_PRODUCERS:
            return <>At most {count(change.most ?? 0)} producers</>;
        case KIND.SNAPSHOT_INTERVAL:
            return <>{snapshotWords(change.seconds ?? 0)}</>;
        case KIND.UPGRADE:
            return (
                <>
                    Upgrade to the release <ReleaseName id={change.release ?? new Uint8Array()} releases={releases} />
                </>
            );
        case KIND.GO_BACK:
            return <>Go back from the upgrade of decision {change.result ?? 0}</>;
        case KIND.FREEZE:
            return (
                <>
                    Freeze the account <AccountName account={account} />
                </>
            );
        case KIND.UNFREEZE:
            return (
                <>
                    Unfreeze the account <AccountName account={account} />
                </>
            );
        default:
            return <>A change of a kind this page has no words for (kind {kind})</>;
    }
};

export const Tally = ({ yes, needed, producers }: { yes: number; needed: number; producers?: number }) => (
    <div data-testid="tally">
        <progress className="block h-2.5 w-full max-w-xs" max={Math.max(needed, 1)} value={Math.min(yes, needed)} aria-label={`${yes} of the ${needed} needed`} />
        <Soft>
            {yes} of the {needed} needed{producers === undefined ? "" : ` · ${producers === 1 ? "1 producer" : `${producers} producers`}`}
        </Soft>
    </div>
);
