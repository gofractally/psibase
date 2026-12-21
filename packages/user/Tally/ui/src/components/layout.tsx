import { Link, Outlet, useMatch, useSearchParams } from "react-router-dom";

import { AppSidebar } from "@/components/app-sidebar";
import { MobileNav } from "@/components/nav-main";
import { NotificationBell } from "@/components/notification-bell";
import { RoutingKeyBanner } from "@/components/routing-key-banner";

import { AccountMenu } from "@shared/components/account-menu";
import { useCurrentUser } from "@shared/hooks/use-current-user";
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
    const { data: user } = useCurrentUser();
    const accountName = useMatch("/accounts/:account")?.params.account;
    const [params] = useSearchParams();
    const view = params.get("view");
    const back = new URLSearchParams();
    if (view === "all" || view === "credit") back.set("view", view);
    if (params.has("asset")) back.set("asset", params.get("asset")!);

    return (
        <SidebarProvider key={user ?? ""}>
            <AppSidebar variant="inset" />
            {/* min-w-0: a flex child otherwise grows to its widest content,
                so a wide table widened the whole page instead of scrolling
                in its own box. */}
            <SidebarInset className="min-w-0">
                <header className="flex h-14 shrink-0 items-center gap-2 transition-[width,height] ease-linear group-has-[[data-collapsible=icon]]/sidebar-wrapper:h-12 sm:h-16">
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
                                                    to={{
                                                        pathname: "/accounts",
                                                        search: back.toString(),
                                                    }}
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
                    <div className="ml-auto flex items-center gap-2 px-3 sm:px-4">
                        <NotificationBell />
                        <AccountMenu />
                    </div>
                </header>
                <div className="mx-auto flex w-full max-w-screen-xl flex-1 flex-col gap-4 p-3 pb-[calc(5rem+env(safe-area-inset-bottom))] sm:px-4 md:pb-4">
                    <RoutingKeyBanner />
                    <Outlet />
                </div>
            </SidebarInset>
            <MobileNav />
        </SidebarProvider>
    );
};
