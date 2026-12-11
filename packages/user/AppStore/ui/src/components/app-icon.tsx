import { Bot, Lock, Waypoints } from "lucide-react";

import { controlLabel } from "@/lib/words";

const SIZES = { card: "size-16 text-2xl", banner: "size-20 text-3xl", page: "size-28 text-5xl" } as const;

/**
 * An app's icon, cut to the store's one shape; or the app's first letter on
 * a tile where the listing has no icon the store shows. Always a picture
 * (an <img>): an icon's file is never put into the page.
 */
export const AppIcon = ({ name, icon, size }: { name: string; icon: string; size: keyof typeof SIZES }) => (
    <span className="store-icon-wrap leading-none">
        {icon ? (
            <img src={icon} alt="" decoding="async" className={`store-icon bg-muted block ${SIZES[size]}`} />
        ) : (
            <span aria-hidden className={`store-icon bg-muted text-muted-foreground flex items-center justify-center font-semibold ${SIZES[size]}`}>
                {(name.trim()[0] ?? "?").toUpperCase()}
            </span>
        )}
    </span>
);

/** The small mark for how an app's account is controlled. Nothing for an ordinary account. */
export const ControlMark = ({ control, className = "size-3.5" }: { control: string; className?: string }) => {
    const label = controlLabel(control);
    if (!label) return null;
    const Icon = control === "robot" ? Bot : control === "lock" ? Lock : Waypoints;
    return (
        <span title={label} className="text-muted-foreground inline-flex items-center" data-testid="control-mark" data-control={control}>
            <Icon aria-hidden className={className} />
            <span className="sr-only">{label}</span>
        </span>
    );
};
