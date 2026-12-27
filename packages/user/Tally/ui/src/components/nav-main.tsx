import {
    ArrowDownUp,
    ArrowLeftRight,
    History,
    Inbox,
    ReceiptText,
    Settings,
    Users,
} from "lucide-react";
import { NavLink, useLocation } from "react-router-dom";

import { usePayAuths, useRequests } from "@/hooks/use-tally-data";
import { dueCount } from "@/lib/pay-auth";
import { isOpenRequest } from "@/lib/requests";

import { useCurrentUser } from "@shared/hooks/use-current-user";
import { cn } from "@shared/lib/utils";
import {
    SidebarGroup,
    SidebarMenu,
    SidebarMenuBadge,
    SidebarMenuButton,
    SidebarMenuItem,
    useSidebar,
} from "@shared/shadcn/ui/sidebar";

const main = [
    { to: "/accounts", label: "Accounts", icon: Users },
    { to: "/requests", label: "Requests", icon: Inbox },
    { to: "/groups", label: "Groups", icon: ReceiptText },
    { to: "/swap", label: "Swap", icon: ArrowDownUp },
    { to: "/history", label: "Activity", icon: History },
];
const more = [
    { to: "/trade", label: "Provide liquidity", icon: ArrowLeftRight },
    { to: "/settings", label: "Settings", icon: Settings },
];

function useRequestCount() {
    const { data: user } = useCurrentUser();
    const { data: requests = [] } = useRequests();
    const { data: payments = [] } = usePayAuths();
    const now = Math.floor(Date.now() / 1000);
    return (
        requests.filter((r) => r.counterparty === user && isOpenRequest(r, now))
            .length +
        payments.filter((p) => p.payee === user && dueCount(p, now) > 0).length
    );
}

export function NavMain() {
    const { pathname } = useLocation();
    const { setOpenMobile } = useSidebar();
    const count = useRequestCount();
    return (
        <SidebarGroup className="gap-3">
            {[main, more].map((items, i) => (
                <SidebarMenu
                    key={items[0].to}
                    className={i ? "border-t pt-3" : undefined}
                >
                    {items.map(({ to, label, icon: Icon }) => {
                        const badge = to === "/requests" && count > 0;
                        return (
                            <SidebarMenuItem key={to}>
                                <SidebarMenuButton
                                    asChild
                                    isActive={
                                        pathname.startsWith(to) ||
                                        (pathname === "/tokens" &&
                                            to === "/trade")
                                    }
                                    tooltip={
                                        badge ? `${label} (${count})` : label
                                    }
                                >
                                    <NavLink
                                        to={to}
                                        onClick={() => setOpenMobile(false)}
                                    >
                                        <span className="relative shrink-0">
                                            <Icon className="size-4" />
                                            {badge && (
                                                <span className="bg-primary absolute -right-1 -top-1 hidden size-2 rounded-full group-data-[collapsible=icon]:block" />
                                            )}
                                        </span>
                                        <span>{label}</span>
                                    </NavLink>
                                </SidebarMenuButton>
                                {badge && (
                                    <SidebarMenuBadge
                                        aria-label={`${count} waiting`}
                                    >
                                        {count}
                                    </SidebarMenuBadge>
                                )}
                            </SidebarMenuItem>
                        );
                    })}
                </SidebarMenu>
            ))}
        </SidebarGroup>
    );
}

export function MobileNav() {
    const { isMobile } = useSidebar();
    const { data: user } = useCurrentUser();
    return isMobile && user ? <MobileLinks /> : null;
}

function MobileLinks() {
    const count = useRequestCount();
    return (
        <nav
            aria-label="Main"
            className="bg-background fixed inset-x-0 bottom-0 z-30 grid grid-cols-5 border-t pb-[env(safe-area-inset-bottom)] md:hidden"
        >
            {main.map(({ to, label, icon: Icon }) => (
                <NavLink
                    key={to}
                    to={to}
                    className={({ isActive }) =>
                        cn(
                            "flex min-h-16 flex-col items-center justify-center gap-1 text-xs",
                            isActive
                                ? "text-foreground bg-muted/60 font-semibold"
                                : "text-muted-foreground",
                        )
                    }
                >
                    <span className="relative">
                        <Icon className="size-5" />
                        {to === "/requests" && count > 0 && (
                            <span className="bg-primary text-primary-foreground absolute -top-1 left-4 rounded-full px-1 text-[10px] font-semibold">
                                {count > 99 ? "99+" : count}
                            </span>
                        )}
                    </span>
                    {label}
                </NavLink>
            ))}
        </nav>
    );
}
