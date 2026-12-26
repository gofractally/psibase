// In-memory GitHub for Playwright. No credentials, persistence or upstream
// requests. IDs use the same Git object bytes as an ordinary SHA-1 repository.
import { createHash } from "node:crypto";

const changes = [
  "Start Tickets with an event detail view",
  "Keep event dates in the venue’s time zone",
  "Add organizer notes to the event brochure",
  "Render Markdown headings and venue links",
  "Show available seats next to each price",
  "List accepted tokens before checkout",
  "Format prices using the token precision",
  "Hold sales until the opening time",
  "Keep the seat count current during checkout",
  "Include a receipt link on purchased tickets",
  "Add the ticket wallet to the Home menu",
  "Sort upcoming events by start time",
  "Distinguish guest passes from paid tickets",
  "Hide expired listings from the market",
  "Add a transfer preview for the new owner",
  "Clear the transfer draft after an account switch",
  "Show the current owner on resale offers",
  "Release the listing when a ticket changes hands",
  "Keep ticket artwork available offline",
  "Load cached passes before reconnecting",
  "Refresh saved passes when Home resumes",
  "Move QR signing into the device key store",
  "Bind each entry proof to the ticket number",
  "Include the presentation time in the signed claim",
  "Show a countdown below the QR code",
  "Offer a new code when the old one expires",
  "Add large type for low-light check-in",
  "Keep the pass centered on narrow screens",
  "Include a printable event map",
  "Show an offline badge on saved passes",
  "Add transfer and resale coverage to the release checks",
  "Keep checkout open when the price changes",
];

const people = [
  ["Mira Vale", "mira-harbor"],
  ["Jules Park", "jules-harbor"],
  ["Owen Reed", "owen-harbor"],
  ["Ana Silva", "ana-harbor"],
];
function oid(type, bytes) {
  return createHash("sha1")
    .update(type + " " + bytes.length + "\0")
    .update(bytes)
    .digest("hex");
}

export function historyFixture() {
  const repo = "harbor-labs/tickets";
  const api = "https://api.github.com",
    prefix = "/repos/" + repo;
  const base = api + prefix,
    site = "https://github.com/" + repo;
  const commits = new Map(),
    trees = new Map(),
    blobs = new Map();
  const calls = [];
  function blob(path, source) {
    const bytes = Buffer.from(source);
    const sha = oid("blob", bytes);
    const url = base + "/git/blobs/" + sha;
    const size = bytes.length;
    blobs.set(sha, {
      sha,
      url,
      size,
      encoding: "base64",
      content: bytes.toString("base64"),
    });
    return { path, type: "blob", mode: "100644", sha, size, url };
  }
  function tree(path, entries) {
    const sha = oid(
      "tree",
      Buffer.concat(
        entries.flatMap((row) => [
          Buffer.from(row.mode.replace(/^0/, "") + " " + row.path + "\0"),
          Buffer.from(row.sha, "hex"),
        ]),
      ),
    );
    const url = base + "/git/trees/" + sha;
    trees.set(sha, { sha, url, truncated: false, tree: entries });
    return { path, type: "tree", mode: "040000", sha, url };
  }

  const config = blob(
    "pside.json",
    JSON.stringify({ name: "Tickets", entry: "ui/main.tsx" }, null, 2) + "\n",
  );
  const styles = blob(
    "style.css",
    `body { margin: 3rem; font-family: system-ui; background: #f3f8f8; color: #102f45; }
article { max-width: 30rem; padding: 2rem; background: white; border-left: 4px solid #159d8b; }
`,
  );
  function commit(message, parents = [], who = 0) {
    const revision = commits.size + 1;
    const date = new Date(
      Date.UTC(2026, 11, 8, 9, 15) + revision * 263 * 60000,
    );
    const [name, login] = people[who];
    const author = {
      name,
      email: login + "@example.invalid",
      date: date.toISOString().replace(".000Z", "Z"),
    };
    const person = { login, id: 4100 + who, type: "User", site_admin: false };
    const readme = blob(
      "README.md",
      "# Tickets\n\n" +
        message.split("\n")[0] +
        "\n\nOpen this project in PsiDE to preview the event pass.\n",
    );
    const entry = blob(
      "main.tsx",
      `import React from "react";
import { createRoot } from "react-dom/client";
import "./style.css";

function Ticket() {
  return (
    <article>
      <small>Harbor Hall · Pass ${revision}</small>
      <h1>Winter Lights</h1>
      <p>December 28 · Doors open at 7 PM</p>
    </article>
  );
}

createRoot(document.getElementById("root")!).render(<Ticket />);
`,
    );
    const ui = tree("ui", [entry, styles]);
    const root = tree("", [readme, config, ui]);
    const identity =
      name + " <" + author.email + "> " + date.getTime() / 1000 + " +0000";
    const raw = [
      "tree " + root.sha,
      ...parents.map((p) => "parent " + p.sha),
      "author " + identity,
      "committer " + identity,
      "",
      message,
      "",
    ].join("\n");
    const sha = oid("commit", Buffer.from(raw));
    const html_url = site + "/commit/" + sha;
    const row = {
      sha,
      html_url,
      url: base + "/commits/" + sha,
      commit: {
        author,
        committer: author,
        message,
        tree: { sha: root.sha, url: root.url },
        url: base + "/git/commits/" + sha,
        verification: {
          verified: false,
          reason: "unsigned",
          signature: null,
          payload: null,
          verified_at: null,
        },
      },
      author: person,
      committer: person,
      parents: parents.map((p) => ({
        sha: p.sha,
        url: p.url,
        html_url: p.html_url,
      })),
    };
    commits.set(sha, row);
    return row;
  }

  let root;
  for (const [i, change] of changes.entries())
    root = commit(change, root ? [root] : [], [0, 1, 2, 0, 3][i % 5]);
  const usher1 = commit("Let organizers appoint ushers by account", [root], 1);
  const usher2 = commit(
    "Add a single-use receipt for each admission",
    [usher1],
    2,
  );
  const rc = commit("Prepare release 1.2 for offline entry", [root], 0);
  const usher3 = commit("Keep the scanner open between arrivals", [usher2], 1);
  const release = commit("Include venue time in the pass summary", [rc], 3);
  const feature = commit(
    "Show ushers the last successful check-in",
    [usher3],
    1,
  );
  const merge = commit(
    "Merge pull request #48 from harbor-labs/feature/usher\n\nAdd usher assignments and a continuous admission scanner.",
    [release, feature],
    0,
  );
  const recent = commit(
    "Distinguish an expired code from a used ticket",
    [merge],
    2,
  );
  const head = commit(
    "Keep the QR countdown visible in bright light",
    [recent],
    3,
  );
  // Inert markup to catch accidental HTML rendering in the history UI.
  const hostile = commit(
    'Treat <b id="history-fixture-message">clock drift</b> as plain text\n\nShow "too early" & "expired" separately.',
    [release],
    2,
  );

  const heads = {
    main: head.sha,
    "feature/usher": feature.sha,
    "release/1.2": release.sha,
    "fix/qr-clock": hostile.sha,
  };
  const branches = Object.keys(heads);
  function reachable(sha) {
    const seen = new Set();
    function visit(hash) {
      if (seen.has(hash)) return;
      seen.add(hash);
      for (const parent of commits.get(hash).parents) visit(parent.sha);
    }
    visit(sha);
    return [...commits.values()].reverse().filter((c) => seen.has(c.sha));
  }
  const history = Object.fromEntries(
    branches.map((name) => [name, reachable(heads[name])]),
  );
  const main = history.main,
    old = main[31];
  const metadata = {
    id: 5901,
    name: "tickets",
    full_name: repo,
    owner: { login: "harbor-labs", id: 5900, type: "Organization" },
    private: false,
    default_branch: "main",
    description: "Issue and redeem event passes in Psibase Home.",
    url: base,
    html_url: site,
  };
  const branchRows = branches.map((name) => ({
    name,
    protected: name === "main",
    commit: { sha: heads[name], url: commits.get(heads[name]).url },
  }));
  function describe(path, query) {
    const page = Number(query.get("page") || 1);
    const count = Number(query.get("per_page") || 30);
    const slice = (rows) => rows.slice((page - 1) * count, page * count);
    if (path === "") return metadata;
    if (path === "/branches") return slice(branchRows);
    const single = branchRows.find((row) => path === "/branches/" + row.name);
    if (single) return { ...single, commit: commits.get(single.commit.sha) };
    if (path === "/commits") {
      const ref = query.get("sha") || "main";
      const sha = Object.hasOwn(heads, ref) ? heads[ref] : ref;
      return commits.has(sha) ? slice(reachable(sha)) : undefined;
    }
    const rest = (part) =>
      path.startsWith(part) ? path.slice(part.length) : "";
    const branch = rest("/git/ref/heads/");
    if (Object.hasOwn(heads, branch)) {
      const sha = heads[branch];
      return {
        ref: "refs/heads/" + branch,
        url: base + "/git/refs/heads/" + branch,
        object: { type: "commit", sha, url: commits.get(sha).commit.url },
      };
    }
    const c = commits.get(rest("/git/commits/"));
    if (c)
      return {
        sha: c.sha,
        html_url: c.html_url,
        ...c.commit,
        parents: c.parents.map((p) => ({
          ...p,
          url: commits.get(p.sha).commit.url,
        })),
      };
    const t = trees.get(rest("/git/trees/"));
    if (t && query.has("recursive")) {
      const rows = t.tree.flatMap((item) =>
        item.type === "blob"
          ? [item]
          : [
              item,
              ...trees.get(item.sha).tree.map((child) => ({
                ...child,
                path: item.path + "/" + child.path,
              })),
            ],
      );
      return { ...t, tree: rows };
    }
    return (
      t || blobs.get(rest("/git/blobs/")) || commits.get(rest("/commits/"))
    );
  }

  async function handle(route) {
    const request = route.request(),
      method = request.method();
    const u = new URL(request.url());
    let path;
    try {
      path = decodeURIComponent(u.pathname.slice(prefix.length));
    } catch {
      path = "[invalid]";
    }
    const headers = {
      "Access-Control-Allow-Origin": "*",
      "Access-Control-Allow-Methods": "GET, OPTIONS",
      "Access-Control-Expose-Headers": "Link",
      "Access-Control-Allow-Headers":
        "Accept, Content-Type, Authorization, X-GitHub-Api-Version",
      "Cache-Control": "no-store",
    };
    // Never retain request headers, tokens, arbitrary parameters or request bodies.
    const known =
      u.origin === api &&
      !u.username &&
      !u.password &&
      (u.pathname === prefix || u.pathname.startsWith(prefix + "/")) &&
      (["", "/branches", "/commits"].includes(path) ||
        /^\/(?:git\/(?:commits|blobs|trees)|commits)\/[0-9a-f]{40}$/.test(
          path,
        ) ||
        branches.some(
          (name) =>
            path === "/git/ref/heads/" + name || path === "/branches/" + name,
        ));
    const clean = new URLSearchParams();
    for (const [k, v] of u.searchParams)
      if (
        (k === "sha" && (commits.has(v) || branches.includes(v))) ||
        (["recursive", "page", "per_page"].includes(k) && /^\d{1,6}$/.test(v))
      )
        clean.append(k, v);
    const label = known
      ? prefix + path + (clean.size ? "?" + clean : "")
      : "[unknown]";
    calls.push(method + " " + label);
    if (method === "OPTIONS") return route.fulfill({ status: 204, headers });
    if (method !== "GET")
      return route.fulfill({
        status: 405,
        headers,
        json: { message: "Read only" },
      });
    const value = known ? describe(path, u.searchParams) : undefined;
    if (Array.isArray(value)) {
      const page = Number(clean.get("page") || 1);
      const ref = clean.get("sha") || "main";
      const sha = Object.hasOwn(heads, ref) ? heads[ref] : ref;
      const total =
        path === "/branches" ? branches.length : reachable(sha).length;
      const pages = Math.ceil(total / Number(clean.get("per_page") || 30));
      const links = [];
      function link(number, rel) {
        const query = new URLSearchParams(clean);
        query.set("page", number);
        links.push("<" + base + path + "?" + query + '>; rel="' + rel + '"');
      }
      if (page > 1) {
        link(1, "first");
        link(page - 1, "prev");
      }
      if (page < pages) {
        link(page + 1, "next");
        link(pages, "last");
      }
      if (links.length) headers.Link = links.join(", ");
    }
    return route.fulfill({
      status: value ? 200 : 404,
      headers,
      json: value || { message: "Not Found" },
    });
  }
  return {
    repo,
    calls,
    handle,
    branches,
    heads,
    history,
    main,
    merge,
    old,
    hostile,
  };
}
