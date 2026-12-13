// THE DUMMY HOOKS of the mock: everything the pages here show or do goes through one of these, and each says
// what it stands for. Nothing talks to a chain or a host; the people, files, amounts and hosts are made up.
//
//   BUILT    the plugin call exists on this branch (ipfs.hosts, the Hosts app's plugin)
//   TO BUILD the call the page needs and nothing answers yet: its shape here is the proposal
//
// A classic script (the pages are opened from the disk, where a module cannot be imported).
window.mock = (() => {
    const me = "alice";
    const host = { domain: "files.example", account: "hosta", token: "PSI" };
    const files = [
        { path: "docs/plan.md", size: 18_400, sealed: true, read: 2, readers: [] },
        { path: "docs/budget.ods", size: 220_000, sealed: true, read: 2, readers: [] },
        { path: "docs/drafts/letter.txt", size: 3_100, sealed: true, read: 3, readers: ["bob"] },
        { path: "films/launch.mp4", size: 38_200_000, sealed: false, read: 1, readers: [] },
        { path: "photos/harbour.jpg", size: 2_400_000, sealed: false, read: 3, readers: ["bob", "carol"] },
        { path: "taxes-2026.pdf", size: 640_000, sealed: true, read: 0, readers: [] },
    ];
    return {
        me,
        host,
        // BUILT: ipfs.hosts `files(domain)` -> HostFile[] (path, size, sealed_key, read, readers, time_ms).
        files: () => files,
        // TO BUILD: ipfs.hosts `folders(domain)` -> the folders shared whole (the list has them: Tree.folders).
        folders: () => [
            { path: "docs", read: 2, readers: [] },
            { path: "docs/drafts", read: 3, readers: ["bob"] },
        ],
        // BUILT: ipfs.hosts `share(domain, path, read, readers)` -> how many files. read 1 (public) asks first.
        share: (path, read, readers) => ({ path, read, readers }),
        // TO BUILD as one call: what the account has used and paid at the host. Today the pieces are the host's
        // signed statement (`host_statement`: owed, grace, balance, unlimited) and the registry's `my_cap`.
        account: (state) => ({
            used: 41_481_500,
            unpaid: state === "over" ? "2.31" : "0.31",
            allowance: "2.00",
            balance: state === "over" ? "0.00" : "5.00",
            cap: state === "nocap" ? null : "10.00",
        }),
        // BUILT: the Hosts app's plugin `claimants`, `host(account)`: the registry. Prices as the host lists them.
        registered: () => [
            { domain: "files.example", account: "hosta", store: "0.08", move: "0.02", free: "2.00", stars: 4.6, reviews: 31, mine: true },
            { domain: "keep.harbour.example", account: "harbour", store: "0.05", move: "0.04", free: "1.00", stars: 4.1, reviews: 9, mine: false },
            { domain: "attic.example", account: "attic", store: "0.11", move: "0.01", free: "5.00", stars: 3.2, reviews: 3, mine: false },
        ],
        // BUILT: `set_my_hosts(hosts)` of the Hosts app's plugin. TO BUILD: a page that calls it (this one), and
        // the account's keys riding the same transaction (the app-keys design, 6A).
        setMyHosts: (hosts) => hosts,
        // TO BUILD: whether the account's keys are published ("published" | "none"), for the words at the point
        // where storing would be refused (`put_begin` answers `no-roots`).
        keys: (state) => (state === "nokeys" ? "none" : "published"),
        // TO BUILD: transfers of the host's token that wait for the account (Tokens: a transfer to an account
        // that has not said "receive automatically" waits until the account receives it).
        waiting: (state) => (state === "waiting" ? [{ from: "carol", amount: "2.00", token: "PSI" }] : []),
        // TO BUILD: ONE transaction the person makes with this press: receive what waits (if chosen), set the
        // monthly cap (if none), move the deposit to the host's deposit address. Nothing is signed unasked.
        deposit: (amount, { receive, cap, always }) => ({ amount, receive, cap, always }),
        // TO BUILD: what ANOTHER APP's page asked Files' plugin to do, as Files' permission dialog (ask.html) is
        // handed it. The supervisor's shape is not settled (`{kind: "ask", id, from, text, data}`); `data` is
        // what the plugin knows. Files' OWN page is never asked this way: it confirms in the page itself.
        question: (show) =>
            ({
                replace: { from: "psitube", kind: "replace", path: "apps/psitube/intro.mp4", domain: host.domain, size: 12_000_000, newer: 12_600_000, folder: "apps/psitube" },
                outside: { from: "psitube", kind: "replace", path: "films/launch.mp4", domain: host.domain, size: 38_200_000, newer: 12_600_000, folder: null },
                remove: { from: "psitube", kind: "remove", path: "apps/psitube/old-cut.mp4", domain: host.domain, size: 31_000_000 },
                public: { from: "psitube", kind: "public", path: "apps/psitube/intro.mp4", domain: host.domain, size: 12_000_000, host: "hosta" },
                long: { from: "notebooks", kind: "remove", path: "apps/notebooks/2026/harbour-survey/field-notes/week-twenty-three/corrected-measurements-final-v7.ods", domain: "files.north-harbour-cooperative.example", size: 912_000 },
            })[show] ?? null,
        // TO BUILD: what the person told Files to remember (Files' own record, kept with Files' settings). THE
        // ONLY THING THAT CAN BE REMEMBERED: "this app may replace files in ITS OWN folder". Deleting, making
        // public, and anything outside the app's own folder are asked every time.
        remembered: () => [{ app: "psitube", kind: "replace", folder: "apps/psitube", since: "3 Dec" }],
        forget: (app) => app,
    };
})();
window.size = (bytes) => (bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : bytes >= 1e6 ? `${(bytes / 1e6).toFixed(1)} MB` : bytes >= 1e3 ? `${(bytes / 1e3).toFixed(1)} KB` : `${bytes} bytes`);
window.show = new URLSearchParams(location.search).get("show") ?? "";
{
    const scheme = new URLSearchParams(location.search).get("scheme");
    if (scheme === "dark" || scheme === "light") document.documentElement.dataset.scheme = scheme;
}
