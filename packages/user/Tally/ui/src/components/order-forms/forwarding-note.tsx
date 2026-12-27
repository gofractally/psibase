import { Link } from "react-router-dom";

import { useForwardOffers } from "@/hooks/use-tally-data";
import { liveGlobalForward } from "@/lib/account-groups";

/** Offering a rate must not change currency-wide forwarding terms. */
export function ForwardingNote({
    assets,
}: {
    assets: { id: number | undefined; symbol: string | undefined }[];
}) {
    const { data: offers, isSuccess } = useForwardOffers();
    if (!isSuccess || assets.some((a) => a.id === undefined)) return null;
    const now = Math.floor(Date.now() / 1000);
    const off = assets.filter((a) => !liveGlobalForward(offers, a.id, now));
    return (
        <p className="text-muted-foreground text-sm leading-relaxed">
            {off.length ? (
                <>
                    To use this rate for payments through you, review forwarding in Settings:{" "}
                    {off.map((a, i) => (
                        <Link key={i} to={`/settings?asset=${a.id}`} className="text-foreground mr-2 underline underline-offset-4">
                            {a.symbol ?? `#${a.id}`}
                        </Link>
                    ))}
                </>
            ) : (
                "Forwarding is on. People connected through others may also use this rate."
            )}
        </p>
    );
}
