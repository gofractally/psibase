import { cloneDialog } from "./clone.js";
// Repository data stays in this view's memory, never in URLs or navigation state.
// The plugin accepts typed reads and selects the saved connection itself.
const el = (tag, text, cls) => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
};
const box = (...items) => {
  const node = el("div");
  node.append(...items.filter(Boolean));
  return node;
};
function action(label, fn, cls) {
  const b = el("button", label, cls);
  b.type = "button";
  b.onclick = fn;
  return b;
}
function icon(key) {
  const paths = {
    folder: "M2 5h8l2 2h10v13H2z",
    file: "M5 3h9l5 5v13H5z M14 3v6h5 M9 13h6 M9 17h4",
    repo: "M5 3h14v18H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2 M3 19a2 2 0 0 1 2-2h14 M8 7h6",
    org: "M3 21V3h12v18H3 M15 9h6v12h-6 M7 7h1 M11 7h1 M7 11h1 M11 11h1 M7 15h1 M11 15h1",
    branch:
      "M6 8v8 M6 8a3 3 0 1 0 0-6 3 3 0 1 0 0 6 M6 22a3 3 0 1 0 0-6 3 3 0 1 0 0 6 M18 8a3 3 0 1 0 0-6 3 3 0 1 0 0 6 M18 8q0 7-9 8",
    history: "M3 11a9 9 0 1 1 2 7 M3 4v7h7 M12 7v5l3 2",
    person: "M3 21c0-10 18-10 18 0 M12 12a5 5 0 1 1 0-10 5 5 0 1 1 0 10",
    refresh: "M5 18a9 9 0 1 1 15-8 M21 4v7h-7",
  };
  const ns = "http://www.w3.org/2000/svg",
    svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const p = document.createElementNS(ns, "path");
  p.setAttribute("d", paths[key]);
  svg.append(p);
  return svg;
}
const size = (n) =>
  Number.isFinite(n)
    ? n < 1024
      ? n + " B"
      : (n / 1024).toFixed(1) + " KB"
    : "";
function date(value) {
  const d = new Date(value);
  return value && Number.isFinite(+d)
    ? d.toLocaleDateString(undefined, {
        day: "numeric",
        month: "short",
        year: "numeric",
      })
    : "";
}
function dropdown(name, options, value, fn) {
  const s = el("select");
  s.setAttribute("aria-label", name);
  for (const [v, t] of options) s.add(new Option(t, v));
  s.value = value;
  s.onchange = () => fn(s.value);
  return s;
}
const badge = (text) => el("span", text, "badge");
const oid = (x) => typeof x === "string" && /^[a-f0-9]{40}$/.test(x);
const firstLine = (value) =>
  String(value || "")
    .split("\n", 1)[0]
    .slice(0, 260);
function status(code) {
  if (code === 401)
    return "GitHub rejected this token. Check its expiration or replace it under Manage access.";
  if (code === 403 || code === 429)
    return "GitHub limited this request. Check repository permissions, organization approval and API limits.";
  if (code === 404)
    return "GitHub could not find this item. Check the branch and the token’s repository access.";
  if (code === 409) return "This repository has no commits yet.";
  return "Couldn’t load data from GitHub. Check your connection and Vault access, then retry.";
}
// Render a safe subset of Markdown. All content is text, including HTML,
// remote badges, image URLs and embedded markup. Never follow a repo link.
function markdown(text) {
  const doc = el("div", "", "markdown");
  let fence, list;
  for (const line of text.split(/\r?\n/)) {
    if (/^\s*(```|~~~)/.test(line)) {
      if (fence) fence = null;
      else {
        fence = el("pre");
        doc.append(fence);
      }
      list = null;
      continue;
    }
    if (fence) {
      fence.append(line + "\n");
      continue;
    }
    if (!line.trim()) {
      list = null;
      continue;
    }
    const heading = /^(#{1,6})\s+(.*)/.exec(line);
    const bullet = /^\s*([-+*]|\d+\.)\s+(.*)/.exec(line);
    const node = el(
      heading
        ? "h" + Math.min(heading[1].length + 1, 6)
        : bullet
          ? "li"
          : line.startsWith("> ")
            ? "blockquote"
            : "p",
    );
    const source = heading?.[2] ?? bullet?.[2] ?? line.replace(/^> /, "");
    for (const part of source.split(
      /(\*\*[^*\n]+\*\*|\x60[^\x60\n]+\x60|!?\[[^\]\n]{1,200}\]\([^)\n]{1,2048}\))/g,
    )) {
      if (part.startsWith("**") && part.endsWith("**"))
        node.append(el("strong", part.slice(2, -2)));
      else if (part.startsWith("\x60") && part.endsWith("\x60"))
        node.append(el("code", part.slice(1, -1)));
      else node.append(part.replace(/^!?\[([^\]]*)\]\(.*\)$/, "$1"));
    }
    if (bullet) {
      const type = /\d/.test(bullet[1]) ? "ol" : "ul";
      if (list?.localName !== type) {
        list = el(type);
        doc.append(list);
      }
      list.append(node);
    } else {
      list = null;
      doc.append(node);
    }
  }
  return doc;
}
function fileBody(item, data) {
  if (data.encoding !== "base64" || typeof data.content !== "string")
    throw Error();
  const raw = atob(data.content);
  let text;
  try {
    if (raw.includes("\0")) throw Error();
    text = new TextDecoder("utf8", { fatal: true }).decode(
      Uint8Array.from(raw, (c) => c.charCodeAt(0)),
    );
  } catch {
    return el(
      "p",
      "Binary file · " + size(raw.length) + " · No text preview available.",
    );
  }
  const panel = el("div", "", "document"),
    top = el("div", "", "toolbar"),
    content = el("div");
  top.append(el("strong", item.path), el("span", size(raw.length), "subtle"));
  panel.append(top, content);
  const lines = text.split("\n");
  const canRender =
    /\.(md|markdown)$/i.test(item.path) &&
    lines.length <= 3000 &&
    raw.length <= 200000;
  const source = () => {
    const pre = el("pre", null, "source");
    const nums = el("span", lines.map((_, i) => i + 1).join("\n"));
    nums.setAttribute("aria-hidden", "true");
    pre.append(nums, el("code", text));
    content.replaceChildren(pre);
  };
  if (canRender) {
    const render = () => content.replaceChildren(markdown(text));
    top.append(action("Preview", render), action("Source", source));
    render();
  } else source();
  return panel;
}

export function explorer(root, connections, call, upgrade) {
  const shell = el("div", "", "workspace"),
    left = el("aside"),
    main = el("div", "", "workbench");
  const account = connections.find((c) => c.repo === "*");
  const selected = account || connections[0];
  const profileBlock = el("div", "", "profile"),
    groups = el("nav");
  groups.setAttribute("aria-label", "Repository owners");
  left.append(profileBlock, groups);
  shell.append(left, main);
  root.replaceChildren(shell);
  let owner = "",
    query = "",
    visibility = "",
    order = "updated",
    generation = 0,
    next = 1,
    loading = null,
    profileRevision = 0,
    problem = "";
  const entries = new Map();
  for (const c of connections)
    if (c.repo !== "*") entries.set(c.repo, { full_name: c.repo });
  function live() {
    return shell.isConnected;
  }
  function fail(target, error, retry) {
    const line = el("div", "", "issue");
    line.append(el("p", status(error?.code)), action("Retry", retry));
    target.replaceChildren(line);
  }
  async function read(repo, op) {
    if (!live()) throw Error();
    const r = await call("browse", { repo, operation: JSON.stringify(op) });
    if (!live() || r.status !== 200)
      throw Object.assign(Error(), { code: r.status });
    return JSON.parse(r.body);
  }
  async function profile() {
    const revision = ++profileRevision;
    profileBlock.replaceChildren(el("span", "Checking profile…", "subtle"));
    try {
      const answer = await call("profile", { repo: selected.repo });
      if (!live() || revision !== profileRevision) return;
      if (answer.state === "upgrade") {
        profileBlock.replaceChildren(
          el("strong", "GitHub profile"),
          el("p", "Allow a profile lookup using your saved token."),
          action("Connect profile", () => upgrade(selected.repo), "primary"),
        );
        return;
      }
      if (answer.state !== "ready")
        throw Object.assign(Error(), { code: answer.status });
      const p = answer.profile;
      const photo = el("div", p.login[0].toUpperCase(), "avatar");
      if (/^[1-9][0-9]{0,19}$/.test(p.id)) {
        const img = el("img");
        img.alt = "";
        img.referrerPolicy = "no-referrer";
        img.crossOrigin = "anonymous";
        img.onload = () => photo.replaceChildren(img);
        img.src = "https://avatars.githubusercontent.com/u/" + p.id + "?s=160";
      }
      const title = box(
        el("strong", p.name || p.login),
        el("span", "@" + p.login, "login"),
      );
      const header = box(photo, title);
      header.className = "who";
      profileBlock.replaceChildren(header);
      if (p.bio) profileBlock.append(el("p", p.bio));
      if (p.company || p.location)
        profileBlock.append(
          el(
            "p",
            [p.company, p.location].filter(Boolean).join(" · "),
            "subtle",
          ),
        );
      if (Number.isInteger(p.followers))
        profileBlock.append(
          el(
            "small",
            p.followers + " followers · " + p.following + " following",
          ),
        );
      if (!account && connections.length > 1)
        profileBlock.append(el("small", "Profile for " + selected.repo));
    } catch (e) {
      if (!live() || revision !== profileRevision) return;
      profileBlock.replaceChildren(
        el("strong", "Profile unavailable"),
        action("Retry profile", profile),
      );
    }
  }
  function groupList() {
    const map = new Map();
    for (const repo of entries.values()) {
      const user = repo.full_name.split("/")[0];
      const g = map.get(user) || { count: 0, org: false };
      g.count++;
      g.org ||= !!repo.organization;
      map.set(user, g);
    }
    const choose = (key, name, n, symbol) => {
      const b = action(
        "",
        () => {
          owner = key;
          library();
        },
        "owner",
      );
      b.setAttribute("aria-pressed", String(key === owner));
      b.append(icon(symbol), el("span", name), el("small", n));
      groups.append(b);
    };
    groups.replaceChildren();
    choose("", "All repositories", entries.size, "repo");
    for (const org of [true, false]) {
      const keys = [...map.keys()].filter((k) => map.get(k).org === org).sort();
      if (!keys.length) continue;
      groups.append(el("h3", org ? "Organizations" : "Owners"));
      for (const key of keys)
        choose(key, key, map.get(key).count, org ? "org" : "person");
    }
  }
  async function fetchPage() {
    if (loading || !next || !account) return;
    const request = Symbol();
    loading = request;
    problem = "";
    if (!detail) paint();
    try {
      const page = await read("*", { op: "repositories", page: next });
      if (loading !== request) return;
      if (!Array.isArray(page) || page.length > 100) throw Error();
      for (const r of page) {
        if (!/^[a-z0-9-]+\/[a-z0-9._-]+$/i.test(r.full_name)) continue;
        entries.set(r.full_name.toLowerCase(), {
          ...r,
          full_name: r.full_name.toLowerCase(),
        });
      }
      next = page.length === 100 ? next + 1 : 0;
    } catch (e) {
      if (loading !== request) return;
      problem = status(e.code);
    }
    loading = null;
    if (!live()) return;
    groupList();
    if (!detail) paint();
  }
  let detail = false,
    results,
    count;
  function library() {
    generation++;
    detail = false;
    groupList();
    const header = el("div", "", "toolbar");
    count = badge(entries.size);
    const title = el("h2", owner || "Repositories");
    title.append(" ", count);
    const refresh = action("Refresh", () => {
      if (account) {
        // A pending page belongs to the old list. Ignore both late rows
        // and errors so they cannot overwrite the fresh first page.
        loading = null;
        next = 1;
        entries.clear();
        for (const c of connections)
          if (c.repo !== "*") entries.set(c.repo, { full_name: c.repo });
        owner = "";
        library();
        fetchPage();
      } else library();
      profile();
    });
    refresh.prepend(icon("refresh"));
    header.append(title, refresh);
    const controls = el("div", "", "filters");
    const input = el("input");
    input.type = "search";
    input.placeholder = "Find a repository…";
    input.id = "repo-search";
    input.setAttribute("aria-label", "Find a repository");
    input.value = query;
    input.oninput = () => {
      query = input.value;
      paint();
    };
    controls.append(
      input,
      dropdown(
        "Visibility",
        [
          ["", "All visibility"],
          ["public", "Public"],
          ["private", "Private"],
        ],
        visibility,
        (v) => {
          visibility = v;
          paint();
        },
      ),
      dropdown(
        "Sort repositories",
        [
          ["updated", "Last updated"],
          ["name", "Name"],
          ["stars", "Stars"],
        ],
        order,
        (v) => {
          order = v;
          paint();
        },
      ),
    );
    results = el("div", "", "repos");
    main.replaceChildren(header, controls, results);
    paint();
  }
  function paint() {
    const match = query.toLowerCase().trim();
    const items = [...entries.values()].filter(
      (r) =>
        (!owner || r.full_name.split("/")[0] === owner) &&
        (!visibility ||
          (typeof r.private === "boolean" &&
            r.private === (visibility === "private"))) &&
        [r.full_name, r.description, r.language].some((s) =>
          s?.toLowerCase().includes(match),
        ),
    );
    count.textContent = items.length;
    const recent = (r) => Date.parse(r.pushed_at) || 0;
    items.sort(
      (a, b) =>
        (order === "updated"
          ? recent(b) - recent(a)
          : order === "stars"
            ? (b.stargazers_count || 0) - (a.stargazers_count || 0)
            : 0) || a.full_name.localeCompare(b.full_name),
    );
    results.replaceChildren();
    for (const repo of items) {
      const row = el("div", "", "repo-row");
      const open = action("", () => openRepo(repo), "repo-title");
      const [user, name] = repo.full_name.split("/");
      open.append(el("span", user + " / "), name);
      const top = box(open);
      top.className = "toolbar";
      if (repo.private != null)
        top.append(badge(repo.private ? "Private" : "Public"));
      if (repo.archived) top.append(badge("Archived"));
      if (repo.fork) top.append(badge("Fork"));
      row.append(top);
      if (repo.description) row.append(el("p", repo.description));
      const stats = el("div", "", "stats");
      if (repo.language) {
        const lang = el("span", repo.language);
        lang.dataset.language = repo.language;
        stats.append(lang);
      }
      if (Number.isInteger(repo.stargazers_count))
        stats.append(el("span", "☆ " + repo.stargazers_count.toLocaleString()));
      if (repo.pushed_at)
        stats.append(el("span", "Updated " + date(repo.pushed_at)));
      if (stats.childElementCount) row.append(stats);
      results.append(row);
    }
    if (!items.length && !loading && !problem)
      results.append(
        el(
          "p",
          entries.size
            ? "No matches in the loaded repositories."
            : "No repositories returned. Check repository selection on GitHub and any pending organization approval.",
          "notice",
        ),
      );
    if (problem) results.append(el("p", problem, "issue"));
    if (account && next) {
      const more = action(
        problem
          ? "Retry"
          : loading
            ? "Loading repositories…"
            : "Load more repositories",
        fetchPage,
        "more",
      );
      more.disabled = loading;
      results.append(more);
    }
  }
  let active;
  async function openRepo(repo) {
    detail = true;
    active = repo;
    const id = ++generation;
    const name = repo.full_name;
    const onPage = () => live() && active === repo && generation === id;
    const header = el("div", "", "toolbar");
    const back = action("Repositories", library, "link");
    header.append(back, el("span", "/"), el("h2", name));
    const body = el("div", "Loading branches…", "tree");
    main.replaceChildren(header, body);
    main.scrollIntoView({ block: "nearest" });
    try {
      const branches = [];
      let page = 1,
        more = true;
      async function getBranches() {
        const list = await read(name, { op: "branches", page });
        if (!Array.isArray(list) || list.length > 100) throw Error();
        for (const b of list) if (oid(b.commit?.sha)) branches.push(b);
        more = list.length === 100;
        page++;
      }
      await getBranches();
      if (!onPage()) return;
      if (!branches.length) {
        body.textContent =
          "No branches yet. Push the first commit to start browsing.";
        return;
      }
      let current =
        branches.find((b) => b.name === repo.default_branch) ||
        branches.find((b) => b.name === "main") ||
        branches[0];
      const controls = el("div", "", "toolbar tree-tools");
      header.after(controls);
      function tools() {
        const picker = dropdown(
          "Branch",
          branches.map((b) => [
            b.name,
            b.name + (b.protected ? " · protected" : ""),
          ]),
          current.name,
          (v) => {
            current = branches.find((b) => b.name === v);
            commit(current.commit.sha);
          },
        );
        controls.replaceChildren(icon("branch"), picker);
        if (more)
          controls.append(
            action("More branches", async (e) => {
              e.target.disabled = true;
              try {
                await getBranches();
                tools();
              } catch {
                e.target.textContent = "Retry branches";
                e.target.disabled = false;
              }
            }),
          );
        const history = action("History", () => log(1));
        history.prepend(icon("history"));
        controls.append(
          history,
          action(
            "Clone to Git",
            () => cloneDialog(shell, call, name, current),
            "primary",
          ),
        );
      }
      tools();
      let sequence = 0;
      // Serial numbers also invalidate slower responses from a previous
      // branch or folder. Every path component carries its tree object ID.
      function task(message, fn) {
        const serial = ++sequence;
        const fresh = () => onPage() && serial === sequence;
        body.replaceChildren(el("p", message, "notice"));
        fn(fresh).catch((e) => {
          if (fresh()) fail(body, e, () => task(message, fn));
        });
      }
      function log(n) {
        task("Loading history…", async (fresh) => {
          const commits = await read(name, {
            op: "history",
            sha: current.commit.sha,
            page: n,
          });
          if (!fresh()) return;
          body.replaceChildren(
            action("Back to files", () => commit(current.commit.sha), "link"),
          );
          if (!commits.length) body.append(el("p", "No more commits."));
          for (const c of commits) {
            if (!oid(c.sha)) continue;
            const b = action("", () => commit(c.sha), "revision");
            b.append(
              el("strong", firstLine(c.commit.message)),
              el(
                "span",
                [
                  c.commit.author?.name,
                  date(c.commit.author?.date),
                  c.sha.slice(0, 9),
                ]
                  .filter(Boolean)
                  .join(" · "),
              ),
            );
            body.append(b);
          }
          if (n > 1) body.append(action("Newer", () => log(n - 1)));
          if (commits.length === 30)
            body.append(action("Older", () => log(n + 1)));
        });
      }
      function commit(sha) {
        task("Opening commit…", async (fresh) => {
          const head = await read(name, { op: "commit", sha });
          if (!fresh()) return;
          if (!oid(head.tree?.sha)) throw Error();
          const root = [{ path: name.split("/")[1], sha: head.tree.sha }];
          function crumbs(path, file) {
            const trail = el("div", "", "toolbar crumbs");
            for (const [i, part] of path.entries()) {
              if (i) trail.append("/");
              trail.append(
                action(part.path, () => folder(path.slice(0, i + 1)), "link"),
              );
            }
            if (file) trail.append("/", el("strong", file.path));
            return trail;
          }
          function folder(path) {
            task("Reading folder…", async (valid) => {
              const data = await read(name, {
                op: "tree",
                sha: path.at(-1).sha,
                recursive: false,
              });
              if (!valid()) return;
              const note = el("div", "", "commit");
              note.append(
                el("strong", firstLine(head.message)),
                el(
                  "small",
                  [head.author?.name, date(head.author?.date), sha.slice(0, 9)]
                    .filter(Boolean)
                    .join(" · "),
                ),
              );
              if (sha !== current.commit.sha)
                note.append(
                  action("Latest commit", () => commit(current.commit.sha)),
                );
              body.replaceChildren(crumbs(path), note);
              if (path.length > 1)
                body.append(
                  action("..", () => folder(path.slice(0, -1)), "entry"),
                );
              let readme;
              const nodes = data.tree.filter(
                (f) => oid(f.sha) && typeof f.path === "string",
              );
              nodes.sort(
                (a, b) =>
                  (b.type === "tree") - (a.type === "tree") ||
                  a.path.localeCompare(b.path),
              );
              for (const item of nodes) {
                const dir = item.type === "tree";
                const row = action(
                  "",
                  () => (dir ? folder([...path, item]) : file(path, item)),
                  "entry",
                );
                if (dir) row.classList.add("folder");
                row.append(
                  icon(dir ? "folder" : "file"),
                  el("span", item.path),
                  el(
                    "small",
                    dir
                      ? ""
                      : item.type === "commit"
                        ? "Submodule"
                        : size(item.size),
                  ),
                );
                if (item.type === "commit") row.disabled = true;
                body.append(row);
                if (
                  /^readme\.md$/i.test(item.path) &&
                  item.type === "blob" &&
                  item.size <= 200000
                )
                  readme = item;
              }
              if (data.truncated)
                body.append(
                  el("p", "GitHub returned a partial directory listing."),
                );
              if (readme) {
                try {
                  const content = await read(name, {
                    op: "blob",
                    sha: readme.sha,
                  });
                  if (valid()) body.append(fileBody(readme, content));
                } catch {
                  /* The explicit file entry remains available for retry. */
                }
              }
            });
          }
          function file(path, item) {
            task("Opening file…", async (valid) => {
              const top = crumbs(path, item);
              if (item.size > 1024 * 1024) {
                body.replaceChildren(
                  top,
                  el("p", "Files larger than 1 MiB are not previewed here."),
                );
                return;
              }
              const data = await read(name, { op: "blob", sha: item.sha });
              if (valid()) body.replaceChildren(top, fileBody(item, data));
            });
          }
          folder(root);
        });
      }
      commit(current.commit.sha);
    } catch (e) {
      if (onPage()) fail(body, e, () => openRepo(repo));
    }
  }
  if (!account) next = 0;
  library();
  if (account) fetchPage();
  profile();
}
