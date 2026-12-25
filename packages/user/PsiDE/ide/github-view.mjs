// A remote history is an inspection session. The only edit it offers is a
// new, unlinked workspace. Neither the link nor its push baseline live here.
import {
  githubBranch,
  githubBranches,
  githubHistory,
  fetchGitHubRevision,
} from "./github.mjs";
import { revisionGraph } from "./github-graph.mjs";

const node = (tag, text = "", cls = "") => {
  const n = document.createElement(tag);
  n.textContent = text;
  if (cls) n.className = cls;
  return n;
};
const svg = (tag, attributes) => {
  const el = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [k, v] of Object.entries(attributes)) el.setAttribute(k, v);
  return el;
};
const colors = [
  "#82eac4",
  "#9fa9ff",
  "#ffbf75",
  "#eb92bd",
  "#60cafa",
  "#cfe476",
];
const ink = (n) => colors[n % colors.length];
const short = (sha) => sha.slice(0, 8);
const subject = (c) => c.message.split("\n")[0].trim() || "Untitled commit";
const date = (c, full = false) =>
  c.date
    ? new Date(c.date).toLocaleString(
        undefined,
        full
          ? { dateStyle: "medium", timeStyle: "short" }
          : { month: "short", day: "numeric", year: "numeric" },
      )
    : "";
const author = (c) => c.author || "Unknown author";
const labels = (...items) => items.filter(Boolean).join(" · ");

// Keep the SVG independent of the button backgrounds and text. Off-page
// parent lines stop at the bottom. Never join unrelated branch tips.
function plot(rows) {
  const spacing = 60;
  let last = 0;
  for (const row of rows) {
    last = Math.max(last, row.lane);
    for (const line of row.lines) last = Math.max(last, line.from, line.to);
  }
  // Fall back to parent links for exceptionally wide octopus merges.
  if (last > 14) return;
  const pitch = Math.min(17, 104 / Math.max(last, 1));
  const x = (n) => 20 + n * pitch;
  const width = x(last) + 19;
  const height = rows.length * spacing;
  const chart = svg("svg", {
    width,
    height,
    "aria-hidden": "true",
    class: "gh-graph",
  });
  const links = svg("g", { fill: "none", "stroke-width": "2" });
  const dots = svg("g", {});
  rows.forEach(({ lane, color, lines, commit }, index) => {
    const y = index * spacing + spacing / 2;
    for (const { from, to, color } of lines) {
      const a = x(from),
        b = x(to);
      links.append(
        svg("path", {
          d:
            "M" +
            a +
            " " +
            y +
            " C" +
            a +
            " " +
            (y + 34) +
            " " +
            b +
            " " +
            (y + 26) +
            " " +
            b +
            " " +
            (y + spacing),
          stroke: ink(color),
        }),
      );
    }
    const cx = x(lane);
    dots.append(
      svg("circle", {
        cx,
        cy: y,
        r: 5,
        stroke: ink(color),
        "stroke-width": 2,
        fill: commit.parents.length > 1 ? "#141b24" : ink(color),
      }),
    );
    if (commit.parents.length > 1)
      dots.append(svg("circle", { cx, cy: y, r: 1.9, fill: ink(color) }));
  });
  chart.append(links, dots);
  return { chart, width };
}

export function attachGitHubHistory({
  sync,
  gh,
  dialog,
  guard,
  credentials,
  rememberAccepted,
  run,
  status,
  link,
  openRevision,
}) {
  let session,
    active,
    compare,
    selected,
    buttons = new Map();
  const current = () => session?.branches.get(active);
  function leave() {
    dialog.classList.remove("show-history");
    gh("connection").hidden = false;
    gh("history").hidden = true;

    status("");
    dialog.scrollTop = 0;
  }
  function clear() {
    leave();
    session = active = selected = compare = undefined;
    buttons.clear();
    for (const id of [
      "rows",
      "name",
      "branches",
      "parents",
      "subject",
      "body",
      "by",
      "foot",
      "compare",
      "active",
      "count",
    ])
      gh(id).replaceChildren();
    gh("on-github").removeAttribute("href");
    gh("active").title = gh("copy").title = gh("by").title = "";
    gh("search").value = "";
    gh("inspect").hidden = true;
  }
  gh("settings").onclick = () => {
    leave();
    gh("browse").focus();
  };
  // All calls run under the same cancellation, active-project and Vault
  // checks as sync. No credential is retained by the graph or branch cache.
  const remote = (fn) =>
    run(async (signal) => {
      guard(signal);
      const input = await credentials(signal);
      guard(signal);
      if (!session || input.repo !== session.repo)
        throw Error("Repository changed. Reopen the history.");
      await fn(input);
    });
  async function accepted(input) {
    guard(input.signal);
    await rememberAccepted(input, input.signal);
    guard(input.signal);
  }
  async function pageAt(input, head, last) {
    const page = (last?.page || 0) + 1;
    const result = await githubHistory({ ...input, head, page });
    guard(input.signal);
    return {
      page,
      more: result.more,
      commits: [...(last?.commits || []), ...result.commits],
    };
  }
  function branches() {
    const needle = gh("search").value.toLowerCase();
    const target = gh("branches");
    target.replaceChildren();
    const rank = (name) =>
      name === session.defaultBranch ? 0 : name === link()?.branch ? 1 : 2;
    const entries = [...session.branches.values()].sort(
      (a, b) => rank(a.name) - rank(b.name) || a.name.localeCompare(b.name),
    );
    gh("count").textContent = entries.length + (session.more ? "+" : "");
    for (const b of entries) {
      if (!b.name.toLowerCase().includes(needle)) continue;
      const button = node("button", "", "gh-ref");
      button.dataset.branch = b.name;
      button.setAttribute("aria-pressed", b.name === active);
      const name = node("bdi", b.name);
      const meta = node(
        "small",
        labels(
          short(b.head),
          b.name === session.defaultBranch ? "Default" : "",
          b.name === link()?.branch ? "Linked" : "",
          b.protected ? "Protected" : "",
        ),
      );
      button.append(name, meta);
      button.title = b.name + " · " + b.head;
      button.onclick = () => {
        if (active === b.name) return;
        remote(async (input) => {
          const history =
            session.histories.get(b.head) || (await pageAt(input, b.head));
          await accepted(input);
          session.histories.set(b.head, history);
          active = b.name;
          compare = "";
          render(true);
        });
      };
      target.append(button);
    }
    if (!target.childElementCount)
      target.append(node("p", "No matching branches loaded."));
    gh("more-branches").hidden = !session.more;
  }
  gh("search").oninput = branches;
  gh("more-branches").onclick = () =>
    remote(async (input) => {
      const result = await githubBranches({ ...input, page: session.page + 1 });
      await accepted(input);
      // Keep the first observed head until an explicit refresh.
      for (const b of result.branches)
        if (!session.branches.has(b.name)) session.branches.set(b.name, b);
      session.more = result.more;
      session.page++;
      render();
    });
  function select(sha, scroll = false) {
    const entry = buttons.get(sha);
    if (!entry) return;
    buttons.get(selected)?.button.setAttribute("aria-pressed", "false");
    selected = sha;
    const { button, c } = entry;
    button.setAttribute("aria-pressed", "true");
    gh("inspect").hidden = false;
    gh("subject").textContent = subject(c);
    gh("subject").parentElement.scrollTop = 0;
    gh("by").textContent = labels(author(c), date(c, true), short(sha));
    gh("by").title = sha;
    gh("body").textContent = c.message.split("\n").slice(1).join("\n").trim();
    gh("copy").textContent = "Copy SHA";
    gh("copy").title = sha;
    gh("on-github").href =
      "https://github.com/" + session.repo + "/commit/" + sha;
    const parents = gh("parents");
    parents.replaceChildren(
      node(
        "span",
        !c.parents.length
          ? "Initial commit"
          : c.parents.length === 1
            ? "Parent"
            : "Merge parents",
      ),
    );
    for (const parent of c.parents) {
      const el = node("button", short(parent), "plain");
      el.title = buttons.has(parent)
        ? "Go to " + parent
        : "Outside the loaded history · " + parent;
      el.disabled = !buttons.has(parent);
      el.onclick = () => select(parent, true);
      parents.append(el);
    }
    if (scroll) {
      button.focus({ preventScroll: true });
      button.scrollIntoView({ block: "nearest" });
    }
  }
  gh("copy").onclick = async () => {
    const id = selected;
    try {
      await navigator.clipboard.writeText(id);
      if (selected === id) gh("copy").textContent = "Copied";
    } catch {
      if (selected === id) status(id);
    }
  };
  gh("new-branch").onclick = () => {
    if (buttons.has(selected)) sync.fromRevision(active, selected);
  };
  gh("track").onclick = () => sync.fetchBranch(active, current().head);
  gh("import").onclick = () =>
    remote(async (input) => {
      const sha = selected;
      if (!buttons.has(sha)) return;
      status("Reading revision " + short(sha) + "…");
      const remote = await fetchGitHubRevision({
        ...input,
        head: sha,
        branch: active,
      });
      await accepted(input);
      if (remote.head !== sha)
        throw Error("This revision could not be confirmed.");
      await openRevision(remote, input.signal);
    });
  function histories() {
    return [
      ...new Set(
        [current().head, session.branches.get(compare)?.head].filter(Boolean),
      ),
    ];
  }
  function render(reset = false) {
    const previous = gh("timeline").scrollTop;
    branches();
    gh("active").textContent = active;
    gh("active").title = active;
    gh("compare").replaceChildren(new Option("Compare with…", ""));
    for (const name of session.branches.keys())
      if (name !== active) gh("compare").add(new Option(name, name));
    gh("compare").value = compare;
    gh("compare").disabled = session.branches.size < 2;
    gh("use").hidden = !!link()?.head && active !== link().branch;
    gh("use").textContent = link()?.head ? "Sync branch" : "Use for sync";
    const heads = histories();
    const commits = new Map();
    for (const head of heads)
      for (const c of session.histories.get(head).commits)
        commits.set(c.sha, c);
    const sequence = [...commits.values()];
    if (compare)
      sequence.sort((a, b) => Date.parse(b.date) - Date.parse(a.date));
    const graph = revisionGraph(sequence, 15);
    const rows = gh("rows");
    rows.replaceChildren();
    buttons.clear();
    const layout = plot(graph);
    rows.style.setProperty("--plot", (layout?.width || 14) + "px");
    if (layout) rows.append(layout.chart);
    const refs = new Map();
    for (const b of session.branches.values()) {
      if (!refs.has(b.head)) refs.set(b.head, []);
      refs.get(b.head).push(b.name);
    }
    if (
      link()?.head &&
      link().head !== session.branches.get(link().branch)?.head
    ) {
      if (!refs.has(link().head)) refs.set(link().head, []);
      refs.get(link().head).push("Last sync");
    }
    for (const { commit: c, color } of graph) {
      const button = node("button", "", "gh-revision");
      button.dataset.sha = c.sha;
      button.setAttribute("aria-pressed", "false");
      const title = node("span", "", "gh-message");
      title.append(node("bdi", subject(c)));
      const tags = refs.get(c.sha);
      if (tags) {
        const badge = node("span", tags.join(" · "), "gh-badge");
        badge.title = tags.join(", ");
        badge.style.color = ink(color);
        title.prepend(badge);
      }
      const text = node("span", "", "gh-text");
      text.append(title, node("span", labels(author(c), date(c)), "gh-meta"));
      button.title = subject(c) + "\n" + labels(author(c), c.date, c.sha);
      button.append(text, node("code", short(c.sha)));
      button.onclick = () => select(c.sha);
      buttons.set(c.sha, { button, c });
      rows.append(button);
    }
    gh("older").hidden = !heads.some(
      (head) => session.histories.get(head).more,
    );
    if (reset || !buttons.has(selected)) selected = current().head;
    select(selected);
    gh("timeline").scrollTop = reset ? 0 : previous;
    gh("foot").textContent = labels(
      graph.length +
        (graph.length === 1 ? " commit loaded" : " commits loaded"),
      compare ? "Showing " + active + " and " + compare : "",
      link()?.head
        ? "Linked branch · " + link().branch
        : "Branch here keeps every ancestor. Open snapshot copies files only.",
    );
    status(
      layout
        ? ""
        : "This history is too wide to draw. Select a revision to inspect its parent links.",
    );
  }
  gh("compare").onchange = () => {
    const name = gh("compare").value;
    gh("compare").value = compare;
    remote(async (input) => {
      if (name) {
        const { head } = session.branches.get(name);
        if (!session.histories.has(head)) {
          const history = await pageAt(input, head);
          await accepted(input);
          session.histories.set(head, history);
        }
      }
      compare = name;
      render(true);
    });
  };
  gh("older").onclick = () =>
    remote(async (input) => {
      const pages = [];
      for (const head of histories()) {
        const last = session.histories.get(head);
        if (last.more) pages.push([head, await pageAt(input, head, last)]);
      }
      await accepted(input);
      for (const [head, page] of pages) session.histories.set(head, page);
      render();
    });
  async function browse(signal) {
    guard(signal);
    const input = await credentials(signal);
    const refresh = !gh("history").hidden;
    const result = await githubBranches(input);
    guard(signal);
    const refs = new Map(result.branches.map((b) => [b.name, b]));
    if (!refs.size)
      throw Error(
        "This repository has no branches. Add an initial commit on GitHub.",
      );
    const preferred = (refresh ? active : input.branch) || result.defaultBranch;
    if (!refs.has(preferred) && result.more) {
      try {
        refs.set(
          preferred,
          await githubBranch({ ...input, branch: preferred }),
        );
      } catch {
        guard(signal);
      }
    }
    const branch =
      refs.get(preferred) ||
      refs.get(result.defaultBranch) ||
      refs.values().next().value;
    const history = await pageAt(input, branch.head);
    const loaded = new Map([[branch.head, history]]);
    const peer =
      refresh && branch.name === preferred ? refs.get(compare) : null;
    if (peer && !loaded.has(peer.head))
      loaded.set(peer.head, await pageAt(input, peer.head));
    await accepted(input);
    session = {
      ...result,
      branches: refs,
      page: 1,
      histories: loaded,
    };
    active = branch.name;
    compare = peer?.name || "";
    gh("name").textContent = session.repo;
    gh("search").value = "";
    gh("history").hidden = false;
    gh("connection").hidden = true;
    dialog.classList.add("show-history");
    dialog.scrollTop = 0;
    render(true);
    gh("branches").parentElement.scrollTop = 0;
    if (preferred !== active)
      status("Could not load " + preferred + ". Showing " + active + ".", true);
  }
  gh("refresh").onclick = () => run(browse);
  return { clear, leave, browse, branch: () => active };
}
