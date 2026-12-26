import { Landmark } from "lucide-react";

import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { useCurrentUser } from "@shared/hooks/use-current-user";
import { Button } from "@shared/shadcn/ui/button";

/**
 * A small scene of people passing something along. Decorative only.
 */
function WelcomeArt() {
    return (
        <svg
            viewBox="0 0 440 220"
            className="h-auto w-full max-w-md"
            aria-hidden
        >
            <defs>
                <radialGradient id="tally-sun" cx="50%" cy="50%" r="50%">
                    <stop offset="0%" stopColor="#fcd34d" stopOpacity="0.95" />
                    <stop offset="70%" stopColor="#f59e0b" stopOpacity="0.35" />
                    <stop offset="100%" stopColor="#f59e0b" stopOpacity="0" />
                </radialGradient>
            </defs>
            <circle cx="220" cy="78" r="86" fill="url(#tally-sun)" />
            <circle
                cx="318"
                cy="46"
                r="18"
                className="fill-amber-200 dark:fill-amber-400/70"
            />
            <circle
                cx="318"
                cy="46"
                r="8"
                className="fill-amber-400 dark:fill-amber-200"
            />
            <path
                d="M28 168c48-36 92-28 132-8 28 14 52 16 84 2 40-18 72-14 112 10 28 16 52 18 72 10"
                fill="none"
                className="stroke-amber-700/30 dark:stroke-amber-200/25"
                strokeWidth="8"
                strokeLinecap="round"
            />
            <ellipse
                cx="220"
                cy="186"
                rx="150"
                ry="14"
                className="fill-amber-900/10 dark:fill-amber-100/10"
            />
            <g className="fill-amber-800 dark:fill-amber-200">
                <circle cx="108" cy="132" r="16" />
                <path d="M86 186c2-28 12-40 22-40s20 12 22 40" />
                <circle cx="220" cy="118" r="18" />
                <path d="M196 180c2-34 14-48 24-48s22 14 24 48" />
                <circle cx="332" cy="132" r="16" />
                <path d="M310 186c2-28 12-40 22-40s20 12 22 40" />
            </g>
            <g className="fill-amber-300 dark:fill-amber-400">
                <circle cx="164" cy="108" r="9" />
                <circle cx="276" cy="108" r="9" />
            </g>
            <path
                d="M164 108h112"
                fill="none"
                className="stroke-amber-400 dark:stroke-amber-300"
                strokeWidth="2"
                strokeDasharray="4 6"
                strokeLinecap="round"
            />
        </svg>
    );
}

export function LoginGate({ children }: { children: React.ReactNode }) {
    const { data: user, isLoading } = useCurrentUser();
    const { mutateAsync: login, isPending } = useConnectAccount();

    if (isLoading) {
        return (
            <div className="flex flex-1 items-center justify-center py-24">
                <p className="text-muted-foreground text-sm">One moment…</p>
            </div>
        );
    }

    if (!user) {
        return (
            <div className="relative flex flex-1 flex-col items-center justify-center overflow-hidden px-4 py-16 text-center">
                <div
                    aria-hidden
                    className="pointer-events-none absolute inset-0 -z-10 bg-[radial-gradient(ellipse_at_top,var(--tw-gradient-stops))] from-amber-200/80 via-amber-50/40 to-transparent dark:from-amber-500/15 dark:via-transparent"
                />
                <WelcomeArt />
                <div className="mt-2 flex items-center gap-2 text-amber-900 dark:text-amber-200">
                    <span className="flex size-8 items-center justify-center rounded-lg bg-amber-800 text-white dark:bg-amber-600">
                        <Landmark className="size-4" />
                    </span>
                    <span className="text-sm font-semibold tracking-wide">
                        Tally
                    </span>
                </div>
                <h1 className="mt-5 max-w-md text-3xl font-semibold tracking-tight text-balance sm:text-4xl">
                    The people you know. The money between you.
                </h1>
                <p className="text-muted-foreground mt-3 max-w-sm text-base text-balance">
                    Send to a friend, ask to be paid, or swap what you hold.
                    Sign in to get started.
                </p>
                <Button
                    size="lg"
                    className="mt-8 h-12 min-w-44 bg-amber-800 text-base text-white hover:bg-amber-900 dark:bg-amber-600 dark:hover:bg-amber-500"
                    disabled={isPending}
                    onClick={() =>
                        login({
                            enabled: true,
                            returnPath: location.pathname + location.search,
                        })
                    }
                >
                    {isPending ? "Signing in…" : "Sign in"}
                </Button>
            </div>
        );
    }

    return <>{children}</>;
}
