import { ExternalLink, KeyRound, LogOut, Terminal } from "lucide-react";
import * as React from "react";
import { Link, NavLink } from "react-router-dom";

import { siblingUrl } from "@psibase/common-lib";

import { NetworkLogo } from "@shared/components/network-logo";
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
                            <NetworkLogo
                                producerName={config?.producer}
                                enableBranding={isBooted}
                            />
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
                {adminLogin.canSignOut ||
                adminLogin.canSignIn ||
                adminLogin.canEnroll ? (
                    <SidebarMenu>
                        <SidebarMenuItem>
                            {adminLogin.canSignOut ? (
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
                            ) : adminLogin.canSignIn ? (
                                <SidebarMenuButton
                                    data-testid="admin-sign-in"
                                    onClick={() =>
                                        void adminLogin
                                            .signIn()
                                            .catch(refused("Not signed in"))
                                    }
                                >
                                    <KeyRound />
                                    <span>Sign in with your passkey</span>
                                </SidebarMenuButton>
                            ) : (
                                <SidebarMenuButton
                                    data-testid="admin-enroll"
                                    onClick={adminLogin.enroll}
                                >
                                    <KeyRound />
                                    <span>Set up the admin passkey</span>
                                </SidebarMenuButton>
                            )}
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
