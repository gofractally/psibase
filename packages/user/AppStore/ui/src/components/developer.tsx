import { BookOpen, ChevronRight, Code2, ExternalLink, FileCode2, GitBranch, GitCommitHorizontal, History, Search, SquareFunction } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { DeveloperRelease as Release } from "../../../../PsiDE/ide/developer.mjs";
import type { ApiType, Method } from "../../../../PsiDE/ide/developer-reader.mjs";
import { releaseMethods, releaseTypes } from "../../../../PsiDE/ide/developer-reader.mjs";
import type { AppPage } from "@/lib/plugin";
import { appAddress, dateOf } from "@/lib/words";
import { linkHost, MAX_TEXT } from "@/lib/markdown";
import { Button } from "@shared/shadcn/ui/button";
import { Markdown } from "./markdown";
import "./developer.css";

const listingId = (page: AppPage) => {
    for (const url of [page.card.icon, page.card.banner, ...page.shots]) {
        if (!url.startsWith("/listing/" + page.card.account + "/")) continue;
        const version = new URLSearchParams(url.split("?")[1]).get("v");
        if (version && /^bafybei[a-z2-7]{51}[aeimquy4]$/.test(version)) return version;
    }
};

type Result = { release: Release; read: (path: string) => string };
type Revision = Release["versions"][number];
const network = () => window.location.protocol + "//" + window.location.host.split(".").slice(1).join(".");
const short = (id: string) => id.slice(0, 12) + "…" + id.slice(-5);
const nickname = (item: Revision) => {
    const date = Date.parse(item.label);
    if (!Number.isFinite(date) || !/^\d{4}-\d\d-\d\dT/.test(item.label)) return item.label;
    return dateOf(date / 1000) + " · " + new Date(date).toISOString().slice(11, 16) + " UTC";
};
const readRelease = async (account: string, version?: string) => {
    const { inspectRelease, displayFile } = await import("../../../../PsiDE/ide/developer.mjs");
    const release = await inspectRelease(network(), account, version);
    return { release, read: (path: string) => displayFile(release.files.get(path), path) };
};

const titleOf = (path: string) => {
    if (/^source\/README\.md$/i.test(path)) return "Getting started";
    const name = path.replace(/^source\//, "").replace(/\.(?:md|mdx|rst)$/i, "").split("/");
    if (name.at(-1)?.toLowerCase() === "readme") name.pop();
    const label = name.slice(-2).join(" / ").replace(/[-_]+/g, " ");
    return label.charAt(0).toUpperCase() + label.slice(1);
};

const Raw = ({ path, read }: { path: string; read: Result["read"] }) => {
    const [expanded, setExpanded] = useState(false);
    return <details className="dev-raw" onToggle={e => setExpanded(e.currentTarget.open)}>
        <summary><FileCode2 size={15} />{path}</summary>
        {expanded && <pre dir="ltr">{read(path)}</pre>}
    </details>;
};

const Guides = ({ result, fallback }: { result: Result; fallback: string }) => {
    const { docs } = result.release;
    const [path, choose] = useState(docs[0]);
    const [term, filter] = useState("");
    const matches = docs.filter(p => (titleOf(p) + " " + p).toLowerCase().includes(term.toLowerCase()));
    const text = path ? result.read(path) : fallback;
    return <div className={docs.length > 1 ? "dev-guides" : ""}>
        {docs.length > 1 && <nav aria-label="Documentation">
            {docs.length > 7 && <input type="search" value={term} placeholder="Find a guide" aria-label="Find a guide" onChange={e => filter(e.target.value)} />}
            <div className="dev-doc-list">
                {matches.map(p => <button key={p} type="button" aria-pressed={path === p} onClick={() => choose(p)} title={p}>
                    {titleOf(p)}
                </button>)}
                {!matches.length && <p>No matching guide</p>}
            </div>
        </nav>}
        <article className="dev-guide">
            {!path && <p className="dev-note">This release has no developer guide. {fallback && "Showing the listing description."}</p>}
            <Markdown text={text} />
            {text.length > MAX_TEXT && <p className="dev-note">Preview shortened. Open the full document in PsiDE.</p>}
            {path && <Raw path={path} read={result.read} />}
        </article>
    </div>;
};

function Description({ entry, selectType, types }: { entry: Method | ApiType; selectType: (value: string) => void; types: Set<string> }) {
    const value = (text: string) => text.split(/(\w+)/g).map((word, index) =>
        types.has(word) ? <button type="button" key={index} className="dev-type" onClick={() => selectType(word)}>{word}</button> : word);
    return <div className="dev-definition">
        <pre>{value(entry.signature)}</pre>
        {entry.description && <Markdown text={entry.description} />}
        {entry.auth && <><h4>Who can call</h4><Markdown text={entry.auth} /></>}
        {entry.emits && <><h4>Notifications</h4><Markdown text={entry.emits} /></>}
        {entry.example && <><h4>Example</h4><pre>{entry.example}</pre></>}
        {"parameters" in entry && <>
            {entry.parameters.length > 0 && <>
                <h4>Parameters</h4>
                <dl>{entry.parameters.map((p,i) => <div key={i}>
                    <dt><code>{p.name}</code></dt><dd><code>{value(p.type)}</code>{p.description && <p>{p.description}</p>}</dd>
                </div>)}</dl>
            </>}
            {(entry.result || entry.returns) && <><h4>Returns</h4><p><code>{value(entry.result)}</code> {entry.returns}</p></>}
        </>}
        <div className="dev-note">{entry.origin}</div>
    </div>;
}

const Reference = ({ result }: { result: Result }) => {
    const release = result.release;
    const methods = releaseMethods(release), types = releaseTypes(release);
    const [query, setQuery] = useState("");
    const [group, setGroup] = useState("All");
    const [chosen, setChosen] = useState("");
    const [limit, setLimit] = useState(60);
    const groups = [...new Set(methods.map(m => m.section))];
    if (types.length) groups.push("Types");
    const names = new Set(types.map(t => t.name));
    const select = (g: string, search = "") => {
        setGroup(g); setQuery(search); setChosen(""); setLimit(60);
    };
    const entries = [...methods, ...types];
    const rows = entries.filter(m => (group === "All" || (group === "Types" ? names.has(m.name) && types.includes(m) : group === m.section)) &&
        [m.name, m.signature, m.description, m.scope].join(" ").toLowerCase().includes(query.toLowerCase().trim()));
    const key = (r: ApiType) => [r.section,r.scope,r.name,r.origin].join(":");
    return <>
        {!!entries.length && <>
            <div className="dev-search"><Search size={17} />
                <input type="search" placeholder="Search methods, parameters and types" aria-label="Search API" value={query}
                    onChange={e => select(group, e.target.value)} />
            </div>
            <div className="dev-filters">
                {["All",...groups].map(g => <button type="button" key={g} aria-pressed={g === group} onClick={() => select(g, query)}>{g}</button>)}
            </div>
            <p className="dev-note" role="status">{rows.length} {rows.length === 1 ? "entry" : "entries"} · {methods.length} operations and {types.length} types in this release</p>
            {rows.slice(0, limit).map((r, i) => {
                const open = chosen ? chosen === key(r) : i === 0;
                return <div key={key(r)+i} className="dev-method">
                    <button type="button" aria-expanded={open} onClick={() => setChosen(open ? "-" : key(r))}>
                        <ChevronRight size={16} className={open ? "rotate-90" : ""}/>
                        <code>{r.name}</code><span>{r.section}</span><small>{r.scope}</small>
                    </button>
                    {open && <Description entry={r} types={names} selectType={name => select("Types",name)} />}
                </div>;
            })}
            {!rows.length && <button type="button" onClick={() => select("All")} className="text-primary my-4 underline">Clear filters</button>}
            {rows.length > limit && <button type="button" className="text-primary my-4 underline" onClick={() => setLimit(limit+60)}>Show more results</button>}
        </>}
        {!entries.length && <p className="dev-note">This release has no readable API definitions. {release.schemas.length ? "Inspect the published schemas below." : ""}</p>}
        {release.schemas.length > 0 && <details className="dev-schemas" open={!entries.length}>
            <summary>Raw schemas ({release.schemas.length})</summary>
            {release.schemas.map(p => <Raw key={p} path={p} read={result.read}/>)}
        </details>}
    </>;
};

function Changes({ release, previous }: { release: Release; previous: Revision }) {
    const [before,setBefore] = useState<Release>();
    const [message,setMessage] = useState("");
    const compare = async () => {
        setMessage("Reading the previous release…");
        try {
            setBefore((await readRelease(release.account,previous.version)).release);
            setMessage("");
        } catch { setMessage("The previous release is unavailable on this network."); }
    };
    const changes = useMemo(() => {
        if (!before || !before.paths.length || !release.paths.length) return;
        const rows = (r: Release) => new Map([...releaseMethods(r),...releaseTypes(r)].map(item => [[item.section, item.scope, item.name].filter(Boolean).join(" / "), item.signature]));
        const old = rows(before), now = rows(release);
        const diff: string[] = [];
        for (const [name, signature] of now) {
            if (!old.has(name)) diff.push("Added " + name);
            else if (old.get(name) !== signature) diff.push("Changed " + name);
        }
        for (const name of old.keys()) if (!now.has(name)) diff.push("Removed " + name);
        const files = [];
        for (const path of new Set([...release.paths,...before.paths])) {
            const a = before.files.get(path), b = release.files.get(path);
            if (!a || !b || a.length !== b.length || a.some((v,i) => v !== b[i]))
                files.push((!a ? "Added " : !b ? "Removed " : "Changed ") + path.slice(7));
        }
        return { diff, files };
    }, [before,release]);
    return <div className="dev-compare">
        {!before ? <button type="button" onClick={compare} className="text-primary underline">Compare with previous release</button> :
            !changes ? <p>Both releases need published source to compare them.</p> :
            <><h3>{changes.diff.length} API changes · {changes.files.length} source changes</h3>
                {changes.diff.map(d => <p key={d}>{d}</p>)}
                <details><summary>Changed source files</summary>{changes.files.map(d => <p key={d}>{d}</p>)}</details>
            </>}
        {message && <p role="status">{message}</p>}
    </div>;
}

const Repository = ({ result, source }: { result: Result; source: string }) => {
    const { repository: repo, paths } = result.release;
    const [term,setTerm] = useState("");
    const url = repo.url || source;
    const name = url.replace(/^https:\/\//, "");
    const rows = paths.filter(p => p.toLowerCase().includes(term.toLowerCase()));
    const [limit, setLimit] = useState(50);
    return <>
        <h3>Git repository</h3>
        {url && (linkHost(url) ? <a href={url} rel="noopener noreferrer nofollow" target="_blank" className="text-primary inline-flex items-center gap-2 underline">{name}<ExternalLink size={14}/></a> : <p>{url}</p>)}
        {repo.path && <p className="dev-note">{repo.path}</p>}
        <dl>{repo.commit && <div><dt>Publisher commit</dt><dd><code>{repo.commit}</code></dd></div>}
            {repo.head && <div><dt>Snapshot commit</dt><dd><code>{repo.head}</code></dd></div>}
            <div><dt>Release ID</dt><dd><code data-testid="release-id">{result.release.cid}</code></dd></div>
        </dl>
        {paths.length ? <>
            <p className="dev-note">Verify in PsiDE rebuilds the included source and checks the release bytes.</p>
            <div className="dev-search"><Search size={17}/><input type="search" aria-label="Find source files" placeholder="Find source files" value={term} onChange={e => {setTerm(e.target.value);setLimit(50);}} /></div>
            {rows.slice(0,limit).map(p => <Raw key={p} path={p} read={result.read}/>)}
            {rows.length > limit && <button type="button" className="text-primary underline" onClick={()=>setLimit(limit+50)}>Show more files</button>}
        </> : <p className="dev-note">No source snapshot in this release</p>}
    </>;
};

const sections = [["Documentation", BookOpen], ["API explorer", SquareFunction], ["Releases", History], ["Git & source", GitBranch]] as const;
export const Developer = ({ page }: { page: AppPage }) => {
    const { account, updated } = page.card;
    const [result, setResult] = useState<Result>();
    const [version, setVersion] = useState(listingId(page));
    const [message, setMessage] = useState("");
    const [retry, setRetry] = useState(0);
    const [tab, setTab] = useState(0);
    const [history, setHistory] = useState<Revision[]>([]);
    const release = result?.release;
    const selected = release?.cid || version;
    const params = new URLSearchParams({ explore: account });
    if (selected) params.set("revision", selected);
    const url = appAddress("pside", window.location) + "?" + params;
    useEffect(() => {
        let current = true;
        setResult(undefined);
        setMessage("");
        void readRelease(account,version).then(data => {
            if (!current) return;
            setResult(data);
            setHistory(data.release.versions);
        }).catch((error: unknown) => {
            if (current) setMessage(error instanceof Error ? error.message : "The network could not provide this release.");
        });
        return () => { current = false; };
    }, [account, version, retry]);
    const position = history.findIndex(h => h.version === selected);
    const previous = position >= 0 ? history[position + 1] : undefined;
    const open = (id?: string) => { if (version !== id) { setResult(undefined); setVersion(id); } setTab(0); };
    return <div className="developer" data-testid="developer-panel">
        <header className="dev-header">
            <div>
                <h2>Develop with {page.card.name}</h2>
                <p>{release ? <>
                    <button type="button" onClick={()=>setTab(2)}><GitCommitHorizontal size={16}/>{position > 0 ? nickname(history[position]) : "Current release"}</button>
                    {" · "}{release.paths.length ? release.paths.length + " source files" : "No source snapshot in this release"}
                    {" · "}{release.schemas.length} schemas</> : "Checking the selected release…"}</p>
            </div>
            <Button asChild className="h-11 rounded-full px-5">
                <a href={url} data-testid="open-pside"><Code2 aria-hidden className="size-4" />Open in PsiDE</a>
            </Button>
        </header>
        <nav className="dev-sections" aria-label="Developer tools">
            {sections.map(([name, Icon],i) => <button type="button" key={name} aria-pressed={tab===i} data-testid={"dev-"+i} onClick={()=>setTab(i)}>
                <Icon size={16}/>{name}{i === 2 && !!history.length && <span>{history.length}</span>}
            </button>)}
        </nav>
        {message ? <div role="alert">
            <p>This revision could not be opened. Older folders may no longer be available. {message}</p>
            <button className="text-primary mt-2 underline" onClick={() => setRetry(retry+1)}>Try again</button>
            {version && <button className="text-primary mt-2 ml-4 underline" onClick={() => open()}>Read current release</button>}
        </div> : !release || !result ? <p role="status">Checking the release folder…</p> :
            <div key={release.cid} className="dev-pane">
                {tab===0 && <Guides result={result} fallback={release.cid === release.latest ? page.about : ""}/>}
                {tab===1 && <Reference result={result}/>}
                {tab===2 && <>
                    <h3>Release history</h3>
                    <p className="dev-note">Latest listing updated {dateOf(updated)}. Choose a release to open its documentation and source.</p>
                    {previous && <Changes release={release} previous={previous}/>}
                    {history.map((item,i) => <button key={item.version} type="button" className="dev-revision" aria-current={item.version===selected} onClick={()=>open(item.version)} data-testid={"release-"+i}>
                        <GitCommitHorizontal size={20}/><strong>{nickname(item)}</strong><small>{item.origin}</small>
                        <code>{short(item.version)}</code><ChevronRight size={16}/>
                    </button>)}
                </>}
                {tab===3 && <Repository result={result}
                    source={release.cid === release.latest && listingId(page) === release.cid ? page.source : ""}
                />}
            </div>}
    </div>;
};
