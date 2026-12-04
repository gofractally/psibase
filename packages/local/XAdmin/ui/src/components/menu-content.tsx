import { Cog, KeyRound, LogOut, Moon, Power, RotateCcw, Sun } from "lucide-react";
import { Link } from "react-router-dom";

import { useToast } from "@/components/ui/use-toast";

import { chain } from "@/lib/chain-endpoints";

import { useTheme } from "@shared/components/theme-provider";
import { Button } from "@shared/shadcn/ui/button";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@shared/shadcn/ui/dropdown-menu";

import { useAdminLogin } from "../admin-login/gate";

export const MenuContent = ({ condense = false }: { condense?: boolean }) => {
    const { setTheme } = useTheme();
    // The node admin's passkey (gofractally/psibase#2395), here as well as in
    // the sidebar: the pages that set a node up have this menu and no sidebar.
    const adminLogin = useAdminLogin();
    const { toast } = useToast();
    const refused = (title: string) => (e: unknown) =>
        void toast({
            variant: "destructive",
            title,
            description: e instanceof Error ? e.message : String(e),
        });
    return (
        <>
            {condense && (
                <Button asChild variant="outline" size="icon">
                    <Link to="/configuration">
                        <Cog />
                        <span className="sr-only">Configuration</span>
                    </Link>
                </Button>
            )}
            <DropdownMenu>
                <DropdownMenuTrigger asChild>
                    <Button variant="outline" size="icon">
                        <Power />
                        <span className="sr-only">Power</span>
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent className="w-56" align="end">
                    {adminLogin.canSignOut ? (
                        <DropdownMenuItem
                            data-testid="admin-menu-sign-out"
                            onClick={() =>
                                void adminLogin
                                    .signOut()
                                    .catch(refused("Not signed out"))
                            }
                        >
                            <LogOut />
                            Sign out
                        </DropdownMenuItem>
                    ) : adminLogin.canSignIn ? (
                        <DropdownMenuItem
                            data-testid="admin-menu-sign-in"
                            onClick={() =>
                                void adminLogin
                                    .signIn()
                                    .catch(refused("Not signed in"))
                            }
                        >
                            <KeyRound />
                            Sign in with your passkey
                        </DropdownMenuItem>
                    ) : adminLogin.canEnroll ? (
                        <DropdownMenuItem
                            data-testid="admin-menu-enroll"
                            onClick={adminLogin.enroll}
                        >
                            <KeyRound />
                            Set up the admin passkey
                        </DropdownMenuItem>
                    ) : null}
                    {adminLogin.canSignOut ||
                    adminLogin.canSignIn ||
                    adminLogin.canEnroll ? (
                        <DropdownMenuSeparator />
                    ) : null}
                    <DropdownMenuItem onClick={() => void chain.restart()}>
                        <RotateCcw />
                        Restart
                    </DropdownMenuItem>
                    <DropdownMenuItem onClick={() => void chain.shutdown()}>
                        <Power />
                        Shutdown
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
            <DropdownMenu>
                <DropdownMenuTrigger asChild>
                    <Button variant="outline" size="icon" className="relative">
                        <Sun className="h-4 w-4 rotate-0 scale-100 transition-all dark:-rotate-90 dark:scale-0" />
                        <Moon className="absolute h-4 w-4 rotate-90 scale-0 transition-all dark:rotate-0 dark:scale-100" />
                        <span className="sr-only">Toggle theme</span>
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent className="w-56" align="end">
                    <DropdownMenuItem onClick={() => setTheme("light")}>
                        <Sun />
                        Light
                    </DropdownMenuItem>
                    <DropdownMenuItem onClick={() => setTheme("dark")}>
                        <Moon />
                        Dark
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem onClick={() => setTheme("system")}>
                        <Sun />
                        System
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
        </>
    );
};
