import { ExternalLink, LogOut, Server, Terminal } from "lucide-react";
import * as React from "react";
import { Link, NavLink } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { NetworkLogo } from "@shared/components/network-logo";
import { hostHeading, isNodeOwnHost } from "@shared/lib/no-chain-account";
import {
    Sidebar,
    SidebarContent,
    SidebarFooter,
    SidebarGroup,
    SidebarGroupLabel,
    SidebarHeader,
    SidebarMenu,
    SidebarMenuButton,
    SidebarMenuItem,
} from "@shared/shadcn/ui/sidebar";

import { useAdminLogin } from "../admin-login/gate";
import { useConfig } from "../hooks/use-config";
import { useKeyDevices } from "../hooks/use-key-devices";
import { useStatuses } from "../hooks/use-statuses";
import { routes } from "../routing";
import { MenuContent } from "./menu-content";
import { useToast } from "./ui/use-toast";

export function AppSidebar({ ...props }: React.ComponentProps<typeof Sidebar>) {
    const { data: status, isLoading: isLoadingStatus } = useStatuses();
    const { data: config } = useConfig();
    const { data: keyDevices } = useKeyDevices();
    const isBootable = status && status.includes("needgenesis");
    const isBooted = !!status && !isBootable;
    const hasKeyDevices = keyDevices && keyDevices.length > 0;
    // The node admin's passkey (gofractally/psibase#2395): out of a passkey's
    // session; into one, for an admin who is let in another way (loopback, an
    // appointed account); or the passkey itself, where none is enrolled yet.
    const adminLogin = useAdminLogin();
    const { toast } = useToast();
    const refused = (title: string) => (e: unknown) =>
        void toast({
            variant: "destructive",
            title,
            description: e instanceof Error ? e.message : String(e),
        });

    if (isLoadingStatus) {
        return null;
    }

    return (
        <Sidebar variant="inset" {...props}>
            <SidebarHeader>
                <SidebarMenu>
                    <SidebarMenuItem>
                        <SidebarMenuButton
                            size="lg"
                            asChild
                            onClick={() => {
                                window.top!.location.href = siblingUrl();
                            }}
                        >
                            {isNodeOwnHost(window.location.hostname) ? (
                                // On the node's own host no chain account is
                                // entered, so the network's name and logo
                                // are never asked for (the chain gives them
                                // to an account). The heading is the node's
                                // host, with a mark that is the node's and
                                // not a logo's empty place.
                                <div role="button" data-testid="node-heading">
                                    <div className="bg-sidebar-primary text-sidebar-primary-foreground flex aspect-square size-8 items-center justify-center rounded-lg">
                                        <Server aria-hidden className="size-4" />
                                    </div>
                                    <div className="grid flex-1 select-none text-left text-sm leading-tight">
                                        <span className="truncate font-semibold">
                                            {hostHeading(
                                                window.location.hostname,
                                                adminLogin.state?.rootHost,
                                                config?.producer,
                                            )}
                                        </span>
                                    </div>
                                </div>
                            ) : (
                                // (In development the page is not on a host
                                // of the node's, and asks as an app's does.)
                                <NetworkLogo
                                    producerName={config?.producer}
                                    enableBranding={isBooted}
                                    fallbackName={
                                        adminLogin.state?.rootHost ||
                                        siblingUrl().replace(/^https?:\/\//, "")
                                    }
                                />
                            )}
                        </SidebarMenuButton>
                    </SidebarMenuItem>
                </SidebarMenu>
            </SidebarHeader>
            <SidebarContent>
                <SidebarGroup>
                    <SidebarGroupLabel>Node Admin</SidebarGroupLabel>
                    <SidebarMenu>
                        {routes.map((route) => {
                            if (route.secureOnly && !hasKeyDevices) {
                                return null;
                            }

                            return (
                                <SidebarMenuItem key={route.path}>
                                    <NavLink to={route.path}>
                                        {({ isActive }) => (
                                            <SidebarMenuButton
                                                data-active={isActive}
                                                className="data-[active=true]:bg-accent"
                                            >
                                                <route.icon />
                                                <span>{route.name}</span>
                                            </SidebarMenuButton>
                                        )}
                                    </NavLink>
                                </SidebarMenuItem>
                            );
                        })}
                    </SidebarMenu>
                </SidebarGroup>
                {isBooted && (
                    <SidebarGroup>
                        <SidebarGroupLabel>Network Admin</SidebarGroupLabel>
                        <SidebarMenu>
                            <SidebarMenuItem>
                                <Link
                                    to={siblingUrl(undefined, "config")}
                                    target="_blank"
                                >
                                    <SidebarMenuButton>
                                        <Terminal />
                                        <span>Config</span>
                                        <ExternalLink className="scale-70 -translate-x-1.5 -translate-y-1" />
                                    </SidebarMenuButton>
                                </Link>
                            </SidebarMenuItem>
                        </SidebarMenu>
                    </SidebarGroup>
                )}
            </SidebarContent>
            <SidebarFooter>
                {adminLogin.canSignOut ? (
                    <SidebarMenu>
                        <SidebarMenuItem>
                            <SidebarMenuButton
                                data-testid="admin-sign-out"
                                onClick={() =>
                                    void adminLogin
                                        .signOut()
                                        .catch(refused("Not signed out"))
                                }
                            >
                                <LogOut />
                                <span>Sign out</span>
                            </SidebarMenuButton>
                        </SidebarMenuItem>
                    </SidebarMenu>
                ) : null}
                <div className="flex gap-2 p-2">
                    <MenuContent condense={isBootable} />
                </div>
            </SidebarFooter>
        </Sidebar>
    );
}
