import {
    ArrowDownLeft,
    ArrowUpRight,
    Coins,
    FolderTree,
    History,
    Settings,
    Wallet,
} from "lucide-react";
import { NavLink, useLocation } from "react-router-dom";

import { useOptionalWallet } from "@/hooks/use-wallet";

import {
    SidebarGroup,
    SidebarGroupLabel,
    SidebarMenu,
    SidebarMenuBadge,
    SidebarMenuButton,
    SidebarMenuItem,
} from "@shared/shadcn/ui/sidebar";

const WALLET = [
    { to: "/", label: "Balances", Icon: Wallet },
    { to: "/send", label: "Send", Icon: ArrowUpRight },
    { to: "/receive", label: "Receive", Icon: ArrowDownLeft },
    { to: "/history", label: "History", Icon: History },
    { to: "/subs", label: "Sub-accounts", Icon: FolderTree },
    { to: "/settings", label: "Settings", Icon: Settings },
];

const ISSUER = [{ to: "/issuer", label: "Create & manage", Icon: Coins }];

export function NavMain() {
    const { pathname } = useLocation();
    const live = useOptionalWallet();
    const waiting = live
        ? live.wallet.pending.filter((p) => p.debitor === live.user).length
        : 0;

    const group = (label: string, items: typeof WALLET) => (
        <SidebarGroup>
            <SidebarGroupLabel>{label}</SidebarGroupLabel>
            <SidebarMenu>
                {items.map(({ to, label, Icon }) => (
                    <SidebarMenuItem key={to}>
                        <SidebarMenuButton
                            asChild
                            isActive={pathname === to}
                            tooltip={label}
                        >
                            <NavLink to={to} end>
                                <Icon />
                                <span>{label}</span>
                            </NavLink>
                        </SidebarMenuButton>
                        {to === "/" && waiting > 0 && (
                            <SidebarMenuBadge>{waiting}</SidebarMenuBadge>
                        )}
                    </SidebarMenuItem>
                ))}
            </SidebarMenu>
        </SidebarGroup>
    );

    return (
        <>
            {group("Wallet", WALLET)}
            {group("Your tokens", ISSUER)}
        </>
    );
}
