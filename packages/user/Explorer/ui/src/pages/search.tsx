import { useQuery } from "@tanstack/react-query";
import { Loader2, SearchX } from "lucide-react";
import { useEffect } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";

import { shortHash } from "@/lib/format";
import { type SearchKind, classify, resolveSearch } from "@/lib/search";

import { PageHeader } from "@/components/page-header";

const KIND_LABEL: Record<SearchKind, string> = {
    "block-number": "block number",
    hash: "block ID",
    text: "text",
};

export const SearchPage = () => {
    const [params] = useSearchParams();
    const q = params.get("q")?.trim() ?? "";
    const navigate = useNavigate();
    const { kind } = classify(q);

    const resolution = useQuery({
        queryKey: ["search", q],
        queryFn: () => resolveSearch(q),
        enabled: q.length > 0,
        staleTime: 30_000,
    });

    useEffect(() => {
        if (resolution.data?.type === "navigate") {
            navigate(resolution.data.to, { replace: true });
        }
    }, [resolution.data, navigate]);

    if (!q) {
        return (
            <PageHeader title="Search" description="Use the search box (⌘K) to look up a block by its number or its ID." />
        );
    }

    return (
        <div className="flex flex-col gap-4">
            <PageHeader
                title={
                    <span className="flex items-center gap-2">
                        Results for <span className="font-mono">{kind === "hash" ? shortHash(q, 10, 8) : q}</span>
                    </span>
                }
                description={`Interpreted as ${KIND_LABEL[kind]}`}
            />

            {resolution.isPending && (
                <div className="text-muted-foreground flex items-center gap-2 text-sm">
                    <Loader2 className="size-4 animate-spin" /> Looking up…
                </div>
            )}

            {resolution.data?.type === "not-found" && (
                <div className="bg-card/70 flex flex-col items-center gap-2 rounded-xl border p-8 text-center">
                    <SearchX className="text-muted-foreground size-8" />
                    <div className="text-lg font-semibold">
                        {kind === "hash" ? "No block with this ID" : "Nothing matched"}
                    </div>
                    <p className="text-muted-foreground max-w-md text-sm">
                        Explorer looks up blocks by their number or their ID. It does not look up transactions or accounts.
                    </p>
                </div>
            )}

            {resolution.isError && (
                <div className="text-destructive text-sm">{(resolution.error as Error).message}</div>
            )}
        </div>
    );
};
