// THE DUMMY HOOKS OF mockups/shipped.html: the real page (`App`) over a
// played plugin and a played dock. Nothing talks to a chain or a host; the
// people, files and hosts are made up (the same as mockups/hooks.js). Not
// in the build.
import { QueryClientProvider } from "@tanstack/react-query";
import { createRoot } from "react-dom/client";

import type { Reach } from "@/components/host-view";

import type { HostFile, HostsPlugin, MyHost } from "@/lib/host-files";
import { FakePlugin } from "@/test/fake-plugin";

import { fromHex, toHex } from "@psibase/host-stores";

import { ThemeProvider } from "@shared/components/theme-provider";
import { queryClient } from "@shared/lib/query-client";
import "@shared/styles/globals.css";

import { App } from "../app";

const asked = new URLSearchParams(window.location.search);
const PART = 262_144;

const HOSTS: MyHost[] = [
    { account: "hosta", name: "Host A", domain: "files.example" },
    { account: "harbour", name: "Harbour", domain: "keep.harbour.example" },
];
type Kept = HostFile & { bytes: Uint8Array };
const kept = (path: string, size: number, sealed: boolean, read = 0, readers: string[] = []): Kept => ({
    path, size, cid: `id-${path}`, sealed_key: sealed ? "aa" : "", time_ms: 1, read, readers,
    // (The bytes are not made until asked for: the list shows the size alone.)
    bytes: new Uint8Array(0),
    parts: Array.from({ length: Math.max(1, Math.ceil(size / PART)) }, (_, index) => `p${index}`),
});

/** The plugin's `ipfs.hosts`, played: it keeps what it is given. */
class DummyHosts implements HostsPlugin {
    files: Kept[] = asked.get("empty")
        ? []
        : [
              kept("docs/plan.md", 18_400, true, 2),
              kept("docs/budget.ods", 220_000, true, 2),
              kept("docs/drafts/letter.txt", 3_100, true, 3, ["bob"]),
              kept("films/launch.mp4", 38_200_000, false, 1),
              kept("photos/harbour.jpg", 2_400_000, false, 3, ["bob", "carol"]),
              kept("taxes-2026.pdf", 640_000, true),
          ];
    begun = new Map<number, { path: string; sealed: boolean; parts: Uint8Array[] }>();
    async call(method: string, args: Record<string, unknown>): Promise<never> {
        await new Promise((done) => setTimeout(done, 60));
        const answer = (): unknown => {
            switch (method) {
                case "mine": return HOSTS;
                case "files":
                    if (asked.get("keys") === "none") throw new Error("this account has published no key roots");
                    return this.files.map(({ bytes: _, ...file }) => ({ ...file }));
                case "put_begin": {
                    const upload = this.begun.size + 1;
                    this.begun.set(upload, { path: args.path as string, sealed: args.sealed as boolean, parts: [] });
                    return { upload, part_size: PART, have: 0 };
                }
                case "put_part": this.begun.get(args.upload as number)!.parts.push(fromHex(args.bytes as string)); return true;
                case "put_end": {
                    const { path, sealed, parts } = this.begun.get(args.upload as number)!;
                    const size = parts.reduce((sum, part) => sum + part.length, 0);
                    const old = this.files.find((file) => file.path === path);
                    this.files = [...this.files.filter((file) => file.path !== path), { ...kept(path, size, sealed, old?.read, old?.readers), bytes: Uint8Array.from(parts.flatMap((part) => [...part])) }];
                    return { cid: "new", parts: parts.length };
                }
                case "get_part": {
                    const file = this.files.find((one) => one.path === args.path)!;
                    const index = args.index as number;
                    return toHex(file.bytes.subarray(index * PART, (index + 1) * PART));
                }
                case "remove": this.files = this.files.filter((file) => file.path !== args.path); return null;
                case "share": {
                    let count = 0;
                    for (const file of this.files)
                        if (file.path === args.path || file.path.startsWith(`${args.path}/`)) {
                            file.read = args.read as number;
                            file.readers = args.readers as string[];
                            count++;
                        }
                    return count;
                }
                default: return null;
            }
        };
        return answer() as never;
    }
}

/** The dock's `hosts`, played: "Allow" is answered yes. */
const allowed = new Set(asked.get("allowed") === "0" ? [] : HOSTS.map((host) => host.domain));
const reach: Reach = {
    allow: async (domain, options) => {
        if (options?.ask) allowed.add(domain);
        return allowed.has(domain);
    },
};

const network = new FakePlugin("alice")
    .folder("alice", "/photos")
    .file("alice", "/notes.txt", 2000)
    .file("alice", "/site/index.html", 4198);

createRoot(document.getElementById("root")!).render(
    <ThemeProvider defaultTheme="system" storageKey="vite-ui-theme">
        <QueryClientProvider client={queryClient}>
            <App plugin={network} hosts={{ plugin: new DummyHosts(), reach }} />
        </QueryClientProvider>
    </ThemeProvider>,
);
