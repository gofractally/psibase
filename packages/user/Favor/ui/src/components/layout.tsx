import { Link, Outlet, useLocation } from "react-router-dom";

import { AppSidebar } from "@/components/app-sidebar";
import { ForwardNudge } from "@/components/forward-nudge";
import { NotificationBell } from "@/components/notification-bell";
import { RoutingKeyBanner } from "@/components/routing-key-banner";

import {
    Breadcrumb,
    BreadcrumbItem,
    BreadcrumbLink,
    BreadcrumbList,
    BreadcrumbPage,
    BreadcrumbSeparator,
} from "@shared/shadcn/ui/breadcrumb";
import { Separator } from "@shared/shadcn/ui/separator";
import {
    SidebarInset,
    SidebarProvider,
    SidebarTrigger,
} from "@shared/shadcn/ui/sidebar";

export const Layout = () => {
    const { pathname } = useLocation();
    const accountMatch = pathname.match(/^\/accounts\/([^/]+)$/);
    const accountName = accountMatch
        ? decodeURIComponent(accountMatch[1])
        : null;

    return (
        <SidebarProvider>
            <AppSidebar variant="inset" />
            <SidebarInset>
                <header className="flex h-14 shrink-0 items-center gap-2 transition-[width,height] ease-linear sm:h-16 group-has-[[data-collapsible=icon]]/sidebar-wrapper:h-12">
                    <div className="flex items-center gap-2 px-3 sm:px-4">
                        <SidebarTrigger className="-ml-1" />
                        {/* A page's own heading names it. The trail only
                            earns its place one level down, where it is the
                            way back. */}
                        {accountName ? (
                            <>
                                <Separator
                                    orientation="vertical"
                                    className="mr-2 h-4"
                                />
                                <Breadcrumb>
                                    <BreadcrumbList>
                                        <BreadcrumbItem>
                                            <BreadcrumbLink asChild>
                                                <Link
                                                    to="/accounts"
                                                    viewTransition
                                                >
                                                    Accounts
                                                </Link>
                                            </BreadcrumbLink>
                                        </BreadcrumbItem>
                                        <BreadcrumbSeparator />
                                        <BreadcrumbItem>
                                            <BreadcrumbPage>
                                                {accountName}
                                            </BreadcrumbPage>
                                        </BreadcrumbItem>
                                    </BreadcrumbList>
                                </Breadcrumb>
                            </>
                        ) : null}
                    </div>
                    <div className="ml-auto px-3 sm:px-4">
                        <NotificationBell />
                    </div>
                </header>
                <div className="mx-auto flex w-full max-w-screen-xl flex-1 flex-col gap-4 p-3 sm:p-4">
                    <RoutingKeyBanner />
                    <Outlet />
                </div>
            </SidebarInset>
            <ForwardNudge />
        </SidebarProvider>
    );
};
