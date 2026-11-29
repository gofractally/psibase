import {
    ArrowDownUp,
    ArrowLeftRight,
    Coins,

    Contact,
    Inbox,
    ScrollText,
} from "lucide-react";
import { NavLink, useLocation } from "react-router-dom";

import { usePayAuths, useRequests } from "@/hooks/use-favor-data";
import { useLinesToReturn } from "@/hooks/use-lines-to-return";
import { dueCount } from "@/lib/pay-auth";
import { isOpenRequest } from "@/lib/requests";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import {
    SidebarGroup,
    SidebarGroupLabel,
    SidebarMenu,
    SidebarMenuBadge,
    SidebarMenuButton,
    SidebarMenuItem,
} from "@shared/shadcn/ui/sidebar";

const items: {
    to: string;
    label: string;
    icon: React.ComponentType<{ className?: string }>;
    end?: boolean;
}[] = [
    { to: "/accounts", label: "Accounts", icon: ScrollText },

    { to: "/swap", label: "Swap", icon: ArrowDownUp },
    { to: "/requests", label: "Requests", icon: Inbox },
    { to: "/payees", label: "Payees", icon: Contact },

    { to: "/tokens", label: "Tokens", icon: Coins },
    { to: "/trade", label: "Trade", icon: ArrowLeftRight },
];

/**
 * Things waiting on you, per page. Accounts: lines to return. Requests: open
 * invoices and deposit requests addressed to you, and repeating payments due
 * to you that you can collect.
 */
function useNavCounts(): Record<string, number> {
    const { data: user } = useCurrentUser();
    const { data: requests = [] } = useRequests();
    const { data: payAuths = [] } = usePayAuths();
    const { items: linesToReturn } = useLinesToReturn();
    const nowSec = Math.floor(Date.now() / 1000);

    const open = requests.filter(
        (r) => r.counterparty === user && isOpenRequest(r, nowSec),
    ).length;
    const collectable = payAuths.filter(
        (row) => row.payee === user && dueCount(row, nowSec) > 0,
    ).length;

    return {
        "/accounts": linesToReturn.length,
        "/requests": open + collectable,
    };
}

export function NavMain() {
    const location = useLocation();
    const counts = useNavCounts();

    return (
        <SidebarGroup>
            <SidebarGroupLabel>Favor</SidebarGroupLabel>
            <SidebarMenu>
                {items.map(({ to, label, icon: Icon, end }) => {
                    const active = end
                        ? location.pathname === "/" || location.pathname === ""
                        : location.pathname.startsWith(to);
                    const count = counts[to] ?? 0;
                    return (
                        <SidebarMenuItem key={to}>
                            <SidebarMenuButton
                                asChild
                                isActive={active}
                                tooltip={
                                    count > 0 ? `${label} (${count})` : label
                                }
                            >
                                <NavLink to={to} end={!!end}>
                                    {/* The button only sizes a direct svg child, so size it here. */}
                                    <span className="relative flex shrink-0">
                                        <Icon className="size-4 shrink-0" />
                                        {count > 0 ? (
                                            <span
                                                aria-hidden
                                                className="absolute -top-0.5 -right-0.5 hidden size-2 rounded-full bg-red-500 group-data-[collapsible=icon]:block"
                                            />
                                        ) : null}
                                    </span>
                                    <span>{label}</span>
                                </NavLink>
                            </SidebarMenuButton>
                            {count > 0 ? (
                                <SidebarMenuBadge
                                    aria-label={`${count} waiting`}
                                >
                                    {count}
                                </SidebarMenuBadge>
                            ) : null}
                        </SidebarMenuItem>
                    );
                })}
            </SidebarMenu>
        </SidebarGroup>
    );
}
