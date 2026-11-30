import { ArrowDown, ArrowLeftRight, ArrowUp } from "lucide-react";
import { Link } from "react-router-dom";

import { cn } from "@shared/lib/utils";

const ACTIONS = [
    { to: "/send", label: "Send", Icon: ArrowUp, primary: true },
    { to: "/receive", label: "Receive", Icon: ArrowDown, primary: false },
    { to: "/request", label: "Request", Icon: ArrowLeftRight, primary: false },
];

/**
 * The three things a person does with tokens: send some, be sent some,
 * ask for some. With a token, each starts with that token chosen.
 */
export const Actions = ({ tokenId }: { tokenId?: number }) => (
    <div className="flex gap-2.5 px-5 pb-3.5" data-testid="actions">
        {ACTIONS.map(({ to, label, Icon, primary }) => (
            <Link
                key={to}
                to={to}
                state={tokenId === undefined ? undefined : { token: tokenId }}
                className={cn(
                    "flex flex-1 flex-col items-center gap-0.5 rounded-2xl py-2.5 text-[13px] font-semibold",
                    primary
                        ? "bg-indigo-500 text-white hover:bg-indigo-500/90"
                        : "bg-muted hover:bg-muted/70",
                )}
            >
                <Icon className="size-[18px]" />
                {label}
            </Link>
        ))}
    </div>
);
