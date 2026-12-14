import { ExternalLink, Monitor, Moon, ShieldCheck, Sun } from "lucide-react";
import { useState } from "react";

import { openVault, showRecoveryPhrase, vaultHost } from "@/slots";

import { WalletsSection } from "@/components/wallets";

import {
    CopyButton,
    NetworkBadge,
    Notice,
    Screen,
    Section,
    Segmented,
} from "@/components/ui";

import { useBridge } from "@/hooks/use-bridge";
import { useWallet } from "@/hooks/use-wallet";
import {
    ACCOUNT_TYPES,
    type AccountType,
    formatPath,
} from "@/lib/bitcoin/accounts";
import {
    NETWORKS,
    type NetworkId,
    loadEndpoints,
    networkIdsFor,
    normalizeEndpoint,
} from "@/lib/bitcoin/networks";
import { isMock } from "@/lib/keys-select";

import { useTheme } from "@shared/components/theme-provider";
import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const choiceClass = (selected: boolean) =>
    cn(
        "flex cursor-pointer items-start gap-3 rounded-2xl border px-4 py-3 transition-colors",
        "has-[:focus-visible]:ring-ring/60 has-[:focus-visible]:ring-2",
        selected ? "border-[var(--net)] bg-[var(--net)]/10" : "hover:bg-muted/60",
    );

const Dot = ({ on }: { on: boolean }) => (
    <span
        aria-hidden
        className={cn(
            "mt-1 flex size-4 shrink-0 items-center justify-center rounded-full border",
            on && "border-[var(--net)]",
        )}
    >
        {on && <span className="size-2 rounded-full bg-[var(--net)]" />}
    </span>
);

/** The Esplora servers of one network: a primary and an optional fallback. */
const Endpoints = ({ id }: { id: NetworkId }) => {
    const { setEndpoints } = useWallet();
    const defaults = NETWORKS[id].esplora;
    const [saved, setSaved] = useState(() => loadEndpoints(id));
    const [primary, setPrimary] = useState(saved[0] ?? "");
    const [fallback, setFallback] = useState(saved[1] ?? "");

    const p = normalizeEndpoint(primary);
    const f = fallback.trim() ? normalizeEndpoint(fallback) : undefined;
    const valid = p !== null && f !== null;
    const next = valid ? [p, ...(f ? [f] : [])] : [];
    const dirty = valid && next.join("\n") !== saved.join("\n");
    const isDefault = saved.join("\n") === defaults.join("\n");

    const apply = (urls: string[] | null) => {
        setEndpoints(id, urls);
        const now = urls ?? defaults;
        setSaved(now);
        setPrimary(now[0] ?? "");
        setFallback(now[1] ?? "");
    };

    return (
        <form
            className="space-y-3 rounded-2xl border p-4"
            onSubmit={(e) => {
                e.preventDefault();
                if (dirty) apply(next);
            }}
        >
            <div className="flex items-center gap-2 text-sm font-semibold">
                {NETWORKS[id].name}
                {!isDefault && (
                    <span className="text-muted-foreground text-xs font-normal">
                        custom
                    </span>
                )}
            </div>
            <div className="space-y-1.5">
                <Label htmlFor={`ep-${id}-1`} className="text-xs">
                    Primary
                </Label>
                <Input
                    id={`ep-${id}-1`}
                    type="url"
                    spellCheck={false}
                    autoComplete="off"
                    value={primary}
                    onChange={(e) => setPrimary(e.target.value)}
                    aria-invalid={p === null}
                    className="h-10 rounded-xl font-mono text-[13px] md:text-[13px]"
                />
            </div>
            <div className="space-y-1.5">
                <Label htmlFor={`ep-${id}-2`} className="text-xs">
                    Fallback (optional)
                </Label>
                <Input
                    id={`ep-${id}-2`}
                    type="url"
                    spellCheck={false}
                    autoComplete="off"
                    value={fallback}
                    onChange={(e) => setFallback(e.target.value)}
                    aria-invalid={f === null}
                    className="h-10 rounded-xl font-mono text-[13px] md:text-[13px]"
                />
            </div>
            {!valid && (
                <p className="text-destructive text-sm" role="alert">
                    Enter an https:// address of an Esplora API, like{" "}
                    {defaults[0]}.
                </p>
            )}
            <div className="flex justify-end gap-2">
                <Button
                    type="button"
                    variant="ghost"
                    onClick={() => apply(null)}
                    disabled={isDefault && !dirty && valid}
                >
                    Use defaults
                </Button>
                <Button type="submit" disabled={!dirty}>
                    Save
                </Button>
            </div>
        </form>
    );
};

export const SettingsPage = () => {
    const [vaultError, setVaultError] = useState("");
    const { network, setNetwork, accountType, setAccountType, account, accountError } =
        useWallet();
    const bridge = useBridge();
    const { theme, setTheme } = useTheme();

    return (
        <Screen title="Settings">
            <Section title="Network">
                <div role="radiogroup" aria-label="Network" className="space-y-2">
                    {networkIdsFor(bridge.network, network.id).map((id) => {
                        const n = NETWORKS[id];
                        const on = id === network.id;
                        return (
                            <label key={id} className={choiceClass(on)}>
                                <input
                                    type="radio"
                                    name="network"
                                    className="sr-only"
                                    checked={on}
                                    onChange={() => setNetwork(id)}
                                />
                                <Dot on={on} />
                                <span className="min-w-0 flex-1">
                                    <span className="flex items-center gap-2 font-medium">
                                        {n.name}
                                        {n.badge && (
                                            <span className="text-muted-foreground rounded-md border px-1.5 py-0.5 text-[10px] font-bold tracking-widest">
                                                TEST
                                            </span>
                                        )}
                                    </span>
                                    <span className="text-muted-foreground block text-sm">
                                        {n.isTest
                                            ? `Test coins (${n.unit}) with no value, for trying things out.`
                                            : "Real bitcoin."}
                                    </span>
                                </span>
                            </label>
                        );
                    })}
                </div>
            </Section>

            <Section title="Kind of address you receive with">
                <div
                    role="radiogroup"
                    aria-label="Kind of address"
                    className="space-y-2"
                >
                    {(Object.keys(ACCOUNT_TYPES) as AccountType[]).map((type) => {
                        const on = type === accountType;
                        const t = ACCOUNT_TYPES[type];
                        return (
                            <label key={type} className={choiceClass(on)}>
                                <input
                                    type="radio"
                                    name="account-type"
                                    className="sr-only"
                                    checked={on}
                                    onChange={() => setAccountType(type)}
                                />
                                <Dot on={on} />
                                <span className="min-w-0 flex-1">
                                    <span className="block font-medium">
                                        {t.label}
                                    </span>
                                    <span className="text-muted-foreground block text-sm">
                                        {t.hint.replace("bc1", `${network.address.bech32}1`)}
                                    </span>
                                </span>
                            </label>
                        );
                    })}
                </div>
                <p className="text-muted-foreground mt-2 text-sm">
                    Both kinds are this one wallet: they share its balance,
                    and a payment can spend from either. This only chooses
                    which kind Receive shows first and where change goes.
                </p>
            </Section>

            {!isMock() && <WalletsSection />}

            <Section title="Security">
                <div className="space-y-4 rounded-2xl border p-4">
                    <div className="flex gap-3">
                        <ShieldCheck className="mt-0.5 size-5 shrink-0 text-[var(--net)]" />
                        <div className="space-y-2 text-sm leading-relaxed">
                            <p>
                                Your keys are held by the vault at{" "}
                                <span className="font-mono text-[13px]">
                                    {vaultHost()}
                                </span>
                                . This app sees only public keys and
                                signatures: it can show your balance and
                                prepare payments, and every payment is signed
                                by the vault.
                            </p>
                            <p className="text-muted-foreground">
                                Your recovery phrase is never shown or
                                entered here. The vault shows it on its own
                                page, after your passkey; write it down so
                                that these funds can be recovered in any
                                Bitcoin wallet.
                            </p>
                            {!isMock() && (
                                <div className="flex flex-wrap gap-2">
                                    <Button
                                        variant="outline"
                                        className="h-9 rounded-xl"
                                        onClick={() =>
                                            void showRecoveryPhrase().catch(
                                                (e) => setVaultError(String(e?.message ?? e)),
                                            )
                                        }
                                    >
                                        Show recovery phrase
                                        <ExternalLink className="size-3.5" />
                                    </Button>
                                    <Button
                                        variant="outline"
                                        className="h-9 rounded-xl"
                                        onClick={() =>
                                            void openVault().catch((e) =>
                                                setVaultError(String(e?.message ?? e)),
                                            )
                                        }
                                    >
                                        Vault: lock, back up
                                        <ExternalLink className="size-3.5" />
                                    </Button>
                                </div>
                            )}
                            {vaultError && (
                                <p className="text-destructive text-sm">{vaultError}</p>
                            )}
                        </div>
                    </div>
                    {isMock() && (
                        <Notice tone="warn">
                            Demo keys are in use. They come from a published
                            test phrase and protect nothing.
                        </Notice>
                    )}
                    <div className="border-t pt-4">
                        <div className="flex items-center justify-between gap-3">
                            <div>
                                <p className="flex items-center gap-2 text-sm font-medium">
                                    Account public key (xpub)
                                    <NetworkBadge network={network} />
                                </p>
                                <p className="text-muted-foreground text-xs">
                                    {ACCOUNT_TYPES[accountType].label} ·{" "}
                                    <span className="font-mono">
                                        {account ? formatPath(account.path) : ""}
                                    </span>
                                </p>
                            </div>
                            {account && (
                                <CopyButton
                                    text={account.xpub}
                                    label="Copy xpub"
                                    iconOnly
                                    variant="ghost"
                                />
                            )}
                        </div>
                        {account ? (
                            <p
                                className="bg-muted/50 mt-2 break-all rounded-xl px-3 py-2 font-mono text-xs leading-relaxed"
                                data-testid="xpub"
                            >
                                {account.xpub}
                            </p>
                        ) : accountError ? (
                            <p className="text-destructive mt-2 text-sm">
                                {accountError.message}
                            </p>
                        ) : (
                            <Skeleton className="mt-2 h-14 w-full rounded-xl" />
                        )}
                        <p className="text-muted-foreground mt-2 text-sm leading-relaxed">
                            View-only information. Someone with this key can
                            see this account's addresses and balance, but
                            cannot spend from it.
                        </p>
                    </div>
                </div>
            </Section>

            <Section title="Bitcoin data servers">
                <p className="text-muted-foreground mb-3 text-sm leading-relaxed">
                    Balances, history and fee estimates are read from these
                    Esplora servers, and payments are broadcast through them.
                    They see your addresses but never your keys. You can
                    point the wallet at your own.
                </p>
                <div className="space-y-3">
                    {networkIdsFor(bridge.network, network.id).map((id) => (
                        <Endpoints key={id} id={id} />
                    ))}
                </div>
            </Section>

            <Section title="Appearance">
                <Segmented
                    label="Theme"
                    value={theme}
                    onChange={setTheme}
                    className="w-full sm:w-auto"
                    options={[
                        {
                            value: "light",
                            label: (
                                <span className="inline-flex items-center gap-1.5">
                                    <Sun className="size-4" /> Light
                                </span>
                            ),
                        },
                        {
                            value: "dark",
                            label: (
                                <span className="inline-flex items-center gap-1.5">
                                    <Moon className="size-4" /> Dark
                                </span>
                            ),
                        },
                        {
                            value: "system",
                            label: (
                                <span className="inline-flex items-center gap-1.5">
                                    <Monitor className="size-4" /> System
                                </span>
                            ),
                        },
                    ]}
                />
            </Section>
        </Screen>
    );
};
