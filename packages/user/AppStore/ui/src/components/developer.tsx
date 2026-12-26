import { Code2 } from "lucide-react";
import { useEffect, useState } from "react";

import type { DeveloperRelease } from "../../../../PsiDE/ide/developer.mjs";
import type { AppPage } from "@/lib/plugin";
import { appAddress, dateOf } from "@/lib/words";
import { Button } from "@shared/shadcn/ui/button";

// The plugin includes the precise listing version in its own asset paths.
// If an older listing has no images, PsiDE resolves the current CID by account.
const listingId = (page: AppPage) => {
    for (const url of [page.card.icon, page.card.banner, ...page.shots]) {
        if (!url.startsWith("/listing/" + page.card.account + "/")) continue;
        const version = new URLSearchParams(url.split("?")[1]).get("v");
        if (version && /^bafybei[a-z2-7]{51}[aeimquy4]$/.test(version)) return version;
    }
};

type Result = { release: DeveloperRelease; show: (bytes: Uint8Array | undefined, path: string) => string };
const DocumentGroup = ({ result, paths, title }: { result: Result; paths: string[]; title: string }) => {
    const [selected, setSelected] = useState("");
    if (paths.length === 0) return null;
    return (
        <section className="space-y-3 border-t py-5">
            <h2 className="text-base font-semibold">{title}</h2>
            <select
                aria-label={title}
                value={selected}
                onChange={(event) => setSelected(event.target.value)}
                className="bg-background min-h-10 w-full rounded-lg border px-3 text-sm"
            >
                <option value="">Choose a file ({paths.length})</option>
                {paths.map((path) => <option value={path} key={path}>{path}</option>)}
            </select>
            {selected && (
                <pre className="bg-muted max-h-96 overflow-auto rounded-lg p-4 text-xs whitespace-pre-wrap [overflow-wrap:anywhere]" dir="ltr">
                    {result.show(result.release.files.get(selected), selected)}
                </pre>
            )}
        </section>
    );
};

export const Developer = ({ page }: { page: AppPage }) => {
    const { account, updated } = page.card;
    const pinned = listingId(page);
    const [result, setResult] = useState<Result>();
    const [version, setVersion] = useState(pinned);
    const [message, setMessage] = useState("");
    const [retry, setRetry] = useState(0);
    const [history, setHistory] = useState<DeveloperRelease["versions"]>([]);
    const release = result?.release;
    const selected = release?.cid || version;
    const params = new URLSearchParams({ explore: account });
    if (selected) params.set("revision", selected);
    const url = appAddress("pside", window.location) + "?" + params;
    useEffect(() => {
        let current = true;
        setResult(undefined);
        setMessage("");
        const network = window.location.protocol + "//" + window.location.host.split(".").slice(1).join(".");
        // This optional, immutable release download is outside the listing's
        // live queries. Never ask the publisher's site for JavaScript or data.
        void import("../../../../PsiDE/ide/developer.mjs")
            .then(async ({ inspectRelease, displayFile }) => {
                if (!current) return;
                const data = await inspectRelease(network, account, version);
                if (!current) return;
                setResult({ release: data, show: displayFile });
                setHistory(data.versions);
            })
            .catch((error: unknown) => {
                if (current) setMessage(error instanceof Error ? error.message : "The network could not provide this release.");
            });
        return () => { current = false; };
    }, [account, version, retry]);

    return (
        <div data-testid="developer-panel" className="text-sm [overflow-wrap:anywhere]">
            <section className="flex flex-wrap items-center justify-between gap-4 border-b py-5">
                <div className="max-w-md">
                    <h2 className="text-lg font-semibold">Explore @{account}</h2>
                    <p className="text-muted-foreground mt-1">Inspect a release in read-only mode. Fork its source in PsiDE to start a separate local Git history.</p>
                </div>
                <Button asChild className="h-11 rounded-full px-5">
                    <a href={url} data-testid="open-pside"><Code2 aria-hidden className="size-4" />Open in PsiDE</a>
                </Button>
            </section>
            <section className="space-y-3 py-5">
                <h2 className="text-base font-semibold">Release history</h2>
                <p className="text-muted-foreground">Latest listing updated {dateOf(updated)}</p>
                {history.length > 0 && (
                    <select className="bg-background min-h-10 w-full rounded-lg border px-3" aria-label="App revision" value={selected}
                        onChange={(event) => { setResult(undefined); setVersion(event.target.value); }}>
                        {history.map((item) => (
                            <option value={item.version} key={item.version}>{item.label} · {item.origin} · {item.version.slice(0, 16)}</option>
                        ))}
                    </select>
                )}
                {selected && <code className="bg-muted block rounded-lg p-3 text-xs" data-testid="release-id">{selected}</code>}
                {message ? (
                    <div role="alert">
                        <p>This revision could not be opened. Older folders may no longer be available on this network. {message}</p>
                        <button className="text-primary mt-2 underline" onClick={() => setRetry(retry + 1)}>Try again</button>
                        {version && <button className="text-primary mt-2 ml-4 underline" onClick={() => setVersion(undefined)}>Read current release</button>}
                    </div>
                ) : !release ? <p role="status">Checking the release folder…</p> : (
                    <p>{release.paths.length ? release.paths.length + " source files" : "No source snapshot in this release"} · {release.schemas.length} schema files</p>
                )}
            </section>
            {release && result && (
                <div key={release.cid}>
                    <section className="space-y-2 border-t py-5">
                        <h2 className="text-base font-semibold">Git</h2>
                        {release.repository.head && <p>Release snapshot <code>{release.repository.head}</code></p>}
                        {release.repository.url && <p>{release.repository.url}</p>}
                        {release.repository.path && <p>Project folder <code>{release.repository.path}</code></p>}
                        <p>{release.repository.commit ? <>Publisher’s commit <code>{release.repository.commit}</code></> : "The publisher supplied no commit ID."}</p>
                        <p className="text-muted-foreground">The folder ID identifies the released files. A Git reference is supplied by the publisher. Use Verify in PsiDE to compare a clean build.</p>
                    </section>
                    <DocumentGroup result={result} title="Documentation" paths={release.docs} />
                    <DocumentGroup result={result} title="Schemas" paths={release.schemas} />
                    <DocumentGroup result={result} title="Source files" paths={release.paths} />
                </div>
            )}
        </div>
    );
};
