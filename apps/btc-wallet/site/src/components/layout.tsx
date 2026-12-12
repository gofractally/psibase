import { Bitcoin, FlaskConical, Settings, Wallet } from "lucide-react";
import { NavLink, Outlet } from "react-router-dom";

import { ownsTab } from "@psibase/common-lib";

import { AccountMenuSlot, steppedOutOfDock } from "@/slots";

import { useIsDesktop } from "@/hooks/use-is-desktop";
import { WalletProvider, useWallet } from "@/hooks/use-wallet";
import { NETWORKS, NETWORK_IDS, isNetworkId } from "@/lib/bitcoin/networks";
import { isMock } from "@/lib/keys-select";

import { cn } from "@shared/lib/utils";
import {
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
} from "@shared/shadcn/ui/select";

import { Gate, useUnlocked } from "./gate";
import { Overview } from "./overview";

/**
 * Shown on every screen while the demo keys are in use. The demo mnemonic is
 * public, so anything sent to these addresses can be taken by anyone.
 */
const MockBanner = () => (
    <div
        role="status"
        className="hatched flex items-center justify-center gap-2 bg-amber-400 px-4 py-1.5 text-center text-sm font-semibold text-amber-950"
    >
        <FlaskConical className="size-4 shrink-0" />
        <span>
            Demo keys — not a real wallet.{" "}
            <span className="font-normal">
                Do not send funds to these addresses.
            </span>
        </span>
    </div>
);

/** Which network the wallet is looking at; changing it changes everything shown. */
const NetworkSwitcher = () => {
    const { network, setNetwork } = useWallet();
    return (
        <Select
            value={network.id}
            onValueChange={(v) => isNetworkId(v) && setNetwork(v)}
        >
            <SelectTrigger
                aria-label="Network"
                className={cn(
                    "h-9 gap-2 rounded-xl text-sm font-medium",
                    network.isTest && "border-[var(--net)]/50 text-[var(--net)]",
                )}
            >
                <span
                    aria-hidden
                    className="size-2 shrink-0 rounded-full bg-[var(--net)]"
                />
                <SelectValue />
            </SelectTrigger>
            <SelectContent align="end">
                {NETWORK_IDS.map((id) => (
                    <SelectItem key={id} value={id}>
                        {NETWORKS[id].name}
                        {NETWORKS[id].isTest ? " (test)" : ""}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
};

const navClass = ({ isActive }: { isActive: boolean }) =>
    cn(
        "flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring/60",
        isActive
            ? "bg-muted text-foreground font-semibold"
            : "text-muted-foreground hover:text-foreground",
    );

const Shell = () => {
    const { network } = useWallet();
    const unlocked = useUnlocked();
    const desktop = useIsDesktop();
    const ownTab = ownsTab();
    const places = (
        <nav aria-label="Wallet" className="flex items-center gap-1">
            <NavLink to="/" end className={navClass}>
                <Wallet className="size-4" />
                <span className="hidden sm:inline">Wallet</span>
            </NavLink>
            <NavLink to="/settings" className={navClass}>
                <Settings className="size-4" />
                <span className="hidden sm:inline">Settings</span>
            </NavLink>
        </nav>
    );
    return (
        <div className="bg-background text-foreground flex min-h-svh flex-col">
            {isMock() && <MockBanner />}
            {network.isTest && (
                // A thin line of the test network's colour across the top:
                // seen from any screen without reading anything.
                <div aria-hidden className="h-1 bg-[var(--net)]" />
            )}
            {ownTab ? (
                <header className="border-b">
                    <div className="mx-auto flex h-14 w-full max-w-6xl items-center gap-2 px-4 lg:px-6">
                        <NavLink
                            to="/"
                            className="focus-visible:ring-ring/60 mr-1 flex items-center gap-2 rounded-lg outline-none focus-visible:ring-2"
                            aria-label="Bitcoin Wallet, home"
                        >
                            <span className="flex size-8 items-center justify-center rounded-full bg-[var(--net)] text-[var(--net-ink)]">
                                <Bitcoin className="size-5" strokeWidth={2.5} />
                            </span>
                            <span className="hidden text-[15px] font-semibold tracking-tight sm:inline">
                                Bitcoin Wallet
                            </span>
                        </NavLink>
                        {unlocked && places}
                        <div className="ml-auto flex items-center gap-3">
                            <NetworkSwitcher />
                            <AccountMenuSlot />
                        </div>
                    </div>
                </header>
            ) : (
                // IN THE DOCK (a frame of `home.<network>`) THE PAGE DRAWS NO
                // BAR OF ITS OWN: the dock's one bar names the app and the
                // account (Supervisor/DOCK-APPS.md, sections 3 and 10). What
                // the bar held that a person needs is the first line of the
                // page: the wallet's two places and which Bitcoin network it
                // looks at. The account menu is not mounted there.
                <div
                    className="mx-auto flex w-full max-w-6xl items-center gap-2 px-4 pt-3 lg:px-6"
                    data-testid="places"
                >
                    {unlocked && places}
                    <div className="ml-auto">
                        <NetworkSwitcher />
                    </div>
                </div>
            )}
            {steppedOutOfDock() && (
                // The tab was taken here from the dock by a button whose
                // step only the top of a tab can make (slots.tsx
                // `toVaultPage`). Nothing was done by arriving.
                <p
                    role="status"
                    data-testid="from-dock"
                    className="bg-muted text-muted-foreground mx-auto mt-3 w-full max-w-6xl rounded-xl px-4 py-2 text-sm lg:px-6"
                >
                    You are at the wallet&apos;s own address, because the
                    vault shows its page only at the top of a tab. Press the
                    button again here; afterwards you are taken back.
                </p>
            )}
            <main className="mx-auto flex w-full max-w-6xl flex-1 flex-col">
                {!unlocked ? (
                    <Gate />
                ) : desktop ? (
                    // Two columns: the balance and its actions stay put on
                    // the left while activity or a form is open beside it.
                    <div className="flex flex-1">
                        <aside className="w-[25rem] shrink-0 border-r">
                            <div className="sticky top-0 p-6">
                                <Overview />
                            </div>
                        </aside>
                        <div className="min-w-0 flex-1">
                            <Outlet />
                        </div>
                    </div>
                ) : (
                    <Outlet />
                )}
            </main>
        </div>
    );
};

/** The shell of every page, holding the one wallet state they all read. */
export const Layout = () => (
    <WalletProvider>
        <Shell />
    </WalletProvider>
);
