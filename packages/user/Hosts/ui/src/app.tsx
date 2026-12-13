// The Hosts page. No header of its own: in the dock the bar above it is the dock's. Its two sections are in the
// page: at the side on a desk, along the bottom on a phone.
import { ListOrdered, Server } from "lucide-react";

import { Browse } from "@/components/browse";
import { HostPage } from "@/components/host-page";
import { Mine } from "@/components/mine";

import { go, useRoute } from "@/lib/route";
import { useTotals } from "@/lib/use-hosts";

import { cn } from "@shared/lib/utils";

export const App = () => {
    const route = useRoute();
    const totals = useTotals();
    const at = route.parts[0] === "mine" ? "mine" : "browse";
    const tab = (id: "browse" | "mine", to: string, Icon: typeof Server, words: string) => (
        <button
            onClick={() => go(to)}
            aria-current={at === id ? "page" : undefined}
            className={cn(
                "hover:bg-muted flex h-10 items-center gap-2.5 rounded-full px-3 text-left narrow:h-12 narrow:flex-1 narrow:flex-col narrow:justify-center narrow:gap-0 narrow:rounded-lg narrow:text-xs",
                at === id && "bg-muted font-semibold",
            )}
        >
            <Icon className="size-5" /> {words}
        </button>
    );
    return (
        <div className="bg-background text-foreground grid h-full grid-cols-[200px_minmax(0,1fr)] narrow:grid-cols-1 narrow:grid-rows-[minmax(0,1fr)_auto]">
            <nav className="flex flex-col gap-1 border-r p-3 narrow:order-2 narrow:flex-row narrow:border-t narrow:border-r-0 narrow:p-1 narrow:pb-[max(0.25rem,env(safe-area-inset-bottom))]">
                {tab("browse", "/", Server, "Hosts")}
                {tab("mine", "/mine", ListOrdered, "My hosts")}
                {totals.data && (
                    <p className="text-muted-foreground mt-auto px-3 text-xs narrow:hidden">
                        {totals.data.hosts} hosts registered
                        <br />
                        {totals.data.producers} producers, {totals.data.producersThatHost} of them hosts
                        <br />
                        <span title="An account or a domain alone does not show an independent operator.">not a count of operators</span>
                    </p>
                )}
            </nav>
            <main className="overflow-auto p-6 narrow:p-4">
                {route.parts[0] === "host" && route.parts[1] ? <HostPage key={route.parts[1]} account={route.parts[1]} sheet={route.asked.get("sheet")} /> : at === "mine" ? <Mine /> : <Browse />}
            </main>
        </div>
    );
};
