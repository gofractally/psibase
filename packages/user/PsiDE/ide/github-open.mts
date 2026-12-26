import type { Repository, Tree, History } from "./git.mjs";
import type { Methods as GitHubMethods } from "@psibase/github";

// The picker only receives a grant tied to one session. Reads go through the
// GitHub app's credential adapter, including after the user changes accounts.
type RepoName = GitHubMethods["authorize"]["args"]["repo"];
interface Grant {ready: boolean; all?: boolean}
interface Request {repo: RepoName; path: string; method: string; signal: AbortSignal; body?: string}
interface Credential {request(options: Request): Promise<Response>}
interface Auth {repo: RepoName; credential: Credential; signal: AbortSignal}
interface RepositoryRead {
  connection(repo: RepoName, signal: AbortSignal): Promise<Credential | null>;
}
interface Catalog extends RepositoryRead {
  repositories(page: number, signal: AbortSignal): Promise<Row[]>;
  revalidate(signal?: AbortSignal, repo?: RepoName): Promise<void>;
}
interface Vault {
  user(): string | undefined | null;
  setup(repo: "*", write: false, signal: AbortSignal): Promise<Grant | null>;
  status(repo: "*", signal: AbortSignal): Promise<Grant | null>;
  catalog(lost: () => void): Catalog;
  watchAccess?(changed: () => void, lost: () => void): () => void;
}
interface Branch { name: string; head: string }
interface BranchPage {branches: Branch[]; defaultBranch: string; more: boolean}
interface Entry {type: string; path: string; mode: string; sha: string; size: number}
interface TreeReply {sha: string; tree: Entry[]; truncated: boolean}
interface CommitReply {sha: string; tree?: {sha: string}}
interface Row {repo: RepoName; private?: boolean; state?: "unknown" | "possible" | "other"}
type Scan = Row & ({state:"unknown"} | {state:"other" | "possible"; branch:string; head:string});
interface Selection {
  repo: RepoName; branch: string; head: string; release: boolean; account: string; entry: string;
}
interface Picker {
  connection(): Vault | null | undefined;
  create(name: string, files: Tree, source: {gitRepo: Repository}, signal: AbortSignal): Promise<void>;
  folder(): void;
  report(message: string): void;
}
type Controls = {dialog: HTMLDialogElement; controls: HTMLFieldSetElement; branch: HTMLSelectElement} &
  Record<"close" | "folder" | "confirm" | "more" | "access" | "stop" | "next-branches" | "scan" | "bulk", HTMLButtonElement> &
  Record<"only" | "filter", HTMLInputElement> &
  Record<"catalog" | "scope" | "target" | "status" | "list" | "count" | "checkout", HTMLElement>;

// Repository discovery uses the same read-only GitHub grant as branch
// history. No source file, project script or package is executed here.
import { githubBranches, githubBranch, githubClient, githubOid, readBlob } from "./github.mjs";
import { fetchHistory } from "./github-full.mjs";
import { checkout, importGit } from "./git.mjs";
import { track } from "./git-sync.mjs";
import { safePath } from "./files.mjs";
import { appAccount } from "./developer.mjs";

const scanLimit = 4, bulkLimit = 100;
const manifestLimit = 128 * 1024;
const utf8 = new TextDecoder("utf-8", { fatal: true });
const incomplete = () => { throw Error("GitHub did not return a complete project tree."); };

async function connect(vault: RepositoryRead, repo: RepoName, signal: AbortSignal): Promise<Auth> {
  signal.throwIfAborted();
  const credential = await vault.connection(repo, signal);
  signal.throwIfAborted();
  if (!credential) throw Error("Request access to this repository in GitHub.");
  // Never fall back to an anonymous request after a grant is revoked.
  return { repo, credential, signal };
}

async function branches(input: Auth, page = 1) {
  const result: BranchPage = await githubBranches({ ...input, page });
  if (page === 1 && !result.branches.some(b => b.name === result.defaultBranch)) {
    const fallback = await githubBranch({ ...input, branch: result.defaultBranch });
    result.branches.unshift(fallback);
  }
  return result;
}

async function tree(call: ReturnType<typeof githubClient>, oid: string) {
  const data: TreeReply = await call("/git/trees/" + githubOid(oid));
  if (data.sha !== oid || data.truncated !== false || !Array.isArray(data.tree) || data.tree.length > 4096)
    return incomplete();
  const result = new Map<string, Entry>();
  for (const item of data.tree) {
    if (typeof item?.path !== "string" || item.path.includes("/") || result.has(item.path)) return incomplete();
    result.set(item.path, item);
  }
  return result;
}

const regular = (file?: Entry | null): file is Entry => file?.type === "blob" && ["100644", "100755"].includes(file.mode);

// A scan inspects names only. Never traverse subdirectories other than
// release/ or fetch blobs, old commits or recursive trees for discovery.
async function detect(input: Auth, branch: Branch) {
  const call = githubClient(input, false);
  const head = githubOid(branch.head);
  const commit: CommitReply = await call("/git/commits/" + head);
  if (commit.sha !== head || !commit.tree?.sha) return incomplete();
  const root = await tree(call, commit.tree.sha);
  const project = root.get("pside.json");
  if (!regular(project)) return null;
  const folder = root.get("release");
  const app = folder?.type === "tree" ? (await tree(call, folder.sha)).get("psibase.json") : null;
  const release = regular(app);
  const manifest = release ? app : root.get("psibase.json");
  return regular(manifest) ? { project, manifest, release, head, branch: branch.name } : null;
}

// The quick check is serial. A separate explicit action checks up to one
// page of results with at most two active repositories. Never follow pages
// or continue making requests after GitHub denies access or limits traffic.
export async function scanApps(
  vault: RepositoryRead, rows: Row[], signal: AbortSignal,
  progress: (row: Scan, index: number, count: number) => void = () => {}, bulk = false,
) {
  const results: Scan[] = [];
  const batch = rows.slice(0, bulk ? bulkLimit : scanLimit);
  let next = 0, refused: Error | undefined;
  async function worker() {
    while (!refused && next < batch.length) {
      signal.throwIfAborted();
      const { repo } = batch[next++];
      let result: Scan;
      try {
        const auth = await connect(vault, repo, signal);
        const input = { ...auth, credential: { async request(options: Request) {
          if (refused) throw refused;
          const response = await auth.credential.request(options);
          if ([401, 403, 429].includes(response.status))
            refused = Error("Checks paused. Check GitHub permissions and API limits before retrying.");
          return response;
        } } };
        const list: BranchPage = await githubBranches(input);
        const branch = list.branches.find(b => b.name === list.defaultBranch);
        if (!branch) throw Error("Default branch is on another page.");
        const found = await detect(input, branch);
        result = { repo, branch: branch.name, head: branch.head, state: found ? "possible" : "other" };
      } catch {
        signal.throwIfAborted();
        if (refused) return;
        result = { repo, state: "unknown" };
      }
      signal.throwIfAborted();
      results.push(result);
      progress(result, results.length, batch.length);
    }
  }
  await Promise.all(Array.from({ length: bulk ? 2 : 1 }, worker));
  signal.throwIfAborted();
  if (refused) throw refused;
  return results;
}

function manifests(project?: Uint8Array, manifest?: Uint8Array): {entry: string; account: string} {
  try {
    const { entry }: {entry?: unknown} = JSON.parse(utf8.decode(project));
    const { account }: {account?: unknown} = JSON.parse(utf8.decode(manifest));
    if (typeof entry === "string" && safePath(entry) === entry && typeof account === "string" && appAccount(account)) return { entry, account };
  } catch { /* Do not put untrusted JSON in an error message. */ }
  throw Error("This branch needs a valid PsiDE entry and a Psibase app account.");
}

export async function inspectBranch(vault: RepositoryRead, repo: RepoName, branch: Branch, signal: AbortSignal): Promise<Selection | null> {
  const input = await connect(vault, repo, signal);
  const found = await detect(input, branch);
  if (!found) return null;
  const call = githubClient(input, false);
  for (const row of [found.project, found.manifest]) {
    githubOid(row.sha);
    if (!Number.isSafeInteger(row.size) || row.size < 1 || row.size > manifestLimit)
      throw Error("The app manifests must each be 128 KiB or smaller.");
  }
  const [project, manifest] = await Promise.all([
    readBlob(call, found.project),
    readBlob(call, found.manifest),
  ]);
  const { entry, account } = manifests(project, manifest);
  signal.throwIfAborted();
  return { repo, entry, account, head: found.head, branch: found.branch, release: found.release };
}

export async function cloneApp(vault: RepositoryRead, selected: Selection, signal: AbortSignal, progress?: (line: string) => void) {
  const { repo, branch, head } = selected;
  const input = await connect(vault, repo, signal);
  // Use the reviewed commit rather than following a branch that moved
  // between review and Open. Preserve all available parents and Git modes.
  const data: History & {repo: string; commitCount: number; anchorCount: number} = await fetchHistory({ ...input, branch, head, progress });
  signal.throwIfAborted();
  const gitRepo: Repository = track(await importGit(null, data), data, true);
  const files = await checkout(gitRepo);
  const release = files.has("release/psibase.json");
  const { entry, account } = manifests(files.get("pside.json"), files.get(release ? "release/psibase.json" : "psibase.json"));
  if (entry !== selected.entry || account !== selected.account || selected.release !== release || data.head !== head || !files.has(entry))
    throw Error("The checked-out app does not match the selected branch or its entry file is missing.");
  signal.throwIfAborted();
  return { files, gitRepo, name: repo + " · " + branch, commits: data.commitCount, anchors: data.anchorCount };
}

export function attachGitHubOpen({ connection, create, folder, report }: Picker) {
  function el<K extends keyof Controls>(name: K): Controls[K] {
    const control = document.getElementById("op-" + name);
    if (!control) throw Error("Missing GitHub control " + name);
    return control as Controls[K];
  }
  const dialog = el("dialog");
  const rows = new Map<RepoName, Row>(), tips = new Map<string, Branch>();
  let task: AbortController | undefined;
  let owner: string | null | undefined;
  let catalog: Catalog | undefined;
  let unwatch: (() => void) | undefined;
  let chosen: RepoName | undefined;
  let selected: Selection | undefined;
  let requestAccess = false, page = 0, branchPage = 0;
  function activeCatalog() {
    if (!catalog) throw Error("Check GitHub access again.");
    return catalog;
  }
  const status = (text: string, error = false) => {
    el("status").textContent = text;
    el("status").classList.toggle("failure", error);
  };
  function resetSelection() {
    selected = chosen = undefined;
    branchPage = 0;
    tips.clear();
    el("branch").replaceChildren();
    el("target").textContent = "";
    el("checkout").hidden = true;
    el("confirm").disabled = true;
    el("next-branches").hidden = true;
  }
  function clear() {
    unwatch?.();
    unwatch = undefined;
    task?.abort();
    task = undefined;
    el("controls").disabled = false;
    el("stop").hidden = true;
    owner = catalog = undefined;
    rows.clear();
    page = 0;
    resetSelection();
    el("scope").textContent = "";
    el("list").replaceChildren();
    el("count").textContent = el("bulk").textContent = el("scan").textContent = "";
    el("more").hidden = true;
    el("filter").value = "";
    el("only").checked = false;
    el("access").hidden = el("catalog").hidden = true;
    status("");
  }
  function lost(previous: Catalog) {
    if (!previous || previous !== catalog) return;
    clear();
    if (!dialog.open) return;
    requestAccess = false;
    el("access").hidden = false;
    el("access").textContent = "Check access again";
    status("GitHub access changed or could not be verified. Check access again to reload repositories.", true);
  }
  function checkAccess(event?: Event) {
    const active = catalog;
    if (!active || !dialog.open) return;
    if (document.hidden && event?.type !== "pside-github-access-changed") return;
    active.revalidate(undefined, chosen).catch(() => lost(active));
  }
  window.addEventListener("pside-github-access-changed", checkAccess);
  window.addEventListener("focus", checkAccess);
  document.addEventListener("visibilitychange", checkAccess);
  // Home can switch frames without changing the top-level tab's visibility.
  if (window.parent !== window && "IntersectionObserver" in window)
    new IntersectionObserver(([entry]) => {
      if (entry.isIntersecting) checkAccess();
    }).observe(dialog);
  const matching = () => {
    const needle = el("filter").value.trim().toLowerCase();
    return [...rows.values()].filter(row => row.repo.includes(needle));
  };
  function paint() {
    const candidates = matching();
    const left = candidates.filter(row => !row.state).length;
    const all = Math.min(left, bulkLimit);
    el("bulk").hidden = left <= scanLimit;
    el("bulk").textContent = (left > bulkLimit ? "Check next" : el("only").checked ? "Check matching" : "Check all visible") + " (" + all + ")";
    el("scan").disabled = !left;
    el("scan").textContent = left ? "Check " + Math.min(left, scanLimit) + " for apps" : "Checked";
    const list = el("list");
    list.replaceChildren();
    const visible = candidates.filter(row => !el("only").checked || row.state === "possible");
    for (const row of visible) {
      const button = document.createElement("button");
      button.type = "button";
      button.dataset.repo = row.repo;
      button.setAttribute("aria-pressed", String(row.repo === chosen));
      const title = document.createElement("strong"), hint = document.createElement("span");
      title.textContent = row.repo;
      hint.textContent = [
        row.private ? "Private" : "Public",
        row.state === "possible" ? "Likely app" : row.state === "other" ? "No app on default" :
          row.state === "unknown" ? "Check manually" : "",
      ].filter(Boolean).join(" · ");
      if (row.state === "possible") hint.className = "match";
      button.append(title, hint);
      button.onclick = () => run(signal => choose(row, signal));
      list.append(button);
    }
    if (!visible.length) list.textContent = !candidates.length
      ? el("filter").value ? "No matches in the loaded repositories. Shorten the search or load another page." : "No repositories have been shared with PsiDE."
      : left ? "Check the matching repositories for apps, or turn off Likely apps only to pick a branch."
      : "No matching apps on the checked default branches. Turn off Likely apps only to try another branch.";
    el("count").textContent = visible.length + " of " + rows.size;
  }
  function run(fn: (signal: AbortSignal) => Promise<void>) {
    if (task || !dialog.open) return;
    const controller = new AbortController();
    task = controller;
    el("controls").disabled = el("confirm").disabled = true;
    el("stop").hidden = false;
    Promise.resolve().then(() => fn(controller.signal)).catch(error => {
      if (task !== controller) return;
      status(controller.signal.aborted ? "Stopped. Your project is unchanged." : error.message, !controller.signal.aborted);
    }).finally(() => {
      if (task !== controller) return;
      task = undefined;
      el("controls").disabled = false;
      el("confirm").disabled = !selected;
      el("stop").hidden = true;
    });
  }
  async function listPage(signal: AbortSignal) {
    status("Reading repositories…");
    const items = await activeCatalog().repositories(page + 1, signal);
    signal.throwIfAborted();
    for (const item of items) if (!rows.has(item.repo)) rows.set(item.repo, item);
    ++page;
    el("more").hidden = items.length < 100;
    el("catalog").hidden = false;
    el("access").hidden = true;
    paint();
    status("Choose a repository, or check its default branch for app manifests.");
  }
  async function start(signal: AbortSignal, request = false) {
    const vault = connection();
    owner = vault?.user();
    el("scope").textContent = owner ? "@" + owner : "";
    if (!owner || !vault) return status("Sign in to Home to browse your GitHub repositories.");
    el("access").hidden = false;
    requestAccess = false;
    el("access").textContent = "Retry";
    status(request ? "Approve read access in GitHub, then return here." : "Checking GitHub access…");
    const grant = request ? await vault.setup("*", false, signal) : await vault.status("*", signal);
    signal.throwIfAborted();
    if (!grant?.ready || !grant.all) {
      requestAccess = true;
      el("access").textContent = "Request read access";
      return status("Allow PsiDE to list and read repositories available to your token. You can revoke access in GitHub.");
    }
    const active = vault.catalog(() => lost(active));
    catalog = active;
    unwatch?.();
    unwatch = vault.watchAccess?.(
      () => window.dispatchEvent(new Event("pside-github-access-changed")),
      () => lost(active),
    );
    el("access").textContent = "Retry listing";
    await listPage(signal);
  }
  async function inspect(signal: AbortSignal) {
    selected = undefined;
    el("confirm").disabled = true;
    status("Checking the selected app manifests…");
    const branch = tips.get(el("branch").value);
    if (!chosen || !branch) throw Error("Select a branch.");
    const result = await inspectBranch(activeCatalog(), chosen, branch, signal);
    signal.throwIfAborted();
    if (!result) return status("No PsiDE project on this branch. Choose another branch or repository.");
    selected = result;
    el("confirm").disabled = false;
    status("@" + result.account + " · " + result.head.slice(0, 10) + " · " + result.entry +
      (result.release ? "" : " · Move psibase.json into release/ before building."));
  }
  async function choose(row: Row | null, signal: AbortSignal, more = false) {
    if (!more && row) {
      resetSelection();
      chosen = row.repo;
      paint();
    }
    status("Loading branches…");
    if (!chosen) throw Error("Choose a repository.");
    const input = await connect(activeCatalog(), chosen, signal);
    const list = await branches(input, branchPage + 1);
    signal.throwIfAborted();
    ++branchPage;
    for (const tip of list.branches) {
      if (tips.has(tip.name)) continue;
      tips.set(tip.name, tip);
      const text = tip.name + (tip.name === list.defaultBranch ? " (default)" : "");
      el("branch").add(new Option(text, tip.name));
    }
    el("next-branches").hidden = !list.more;
    el("checkout").hidden = false;
    el("target").textContent = chosen;
    if (!more) {
      el("branch").value = list.defaultBranch;
      await inspect(signal);
    } else status("Choose a branch to check its manifests.");
  }
  function show() {
    clear();
    dialog.showModal();
    run(start);
  }
  dialog.onclose = clear;
  dialog.oncancel = () => task?.abort();
  el("close").onclick = () => dialog.close();
  el("folder").onclick = () => { dialog.close(); folder(); };
  el("stop").onclick = () => task?.abort();
  el("access").onclick = () => run(signal => start(signal, requestAccess));
  el("more").onclick = () => run(listPage);
  el("filter").oninput = el("only").onchange = () => {
    resetSelection();
    paint();
    status("Choose a repository to see all its branches.");
  };
  el("branch").onchange = () => run(inspect);
  el("next-branches").onclick = () => run(signal => choose(null, signal, true));
  function scan(bulk: boolean) {
    run(async signal => {
      resetSelection();
      const batch = matching().filter(row => !row.state);
      status("Checking default branches…");
      const found = await scanApps(activeCatalog(), batch, signal, (item, index, count) => {
        const row = rows.get(item.repo);
        if (row) Object.assign(row, item);
        paint();
        status("Checked " + index + " of " + count + " · " + item.repo);
      }, bulk);
      const hits = found.filter(row => row.state === "possible").length;
      const unknown = found.filter(row => row.state === "unknown").length;
      status(hits + (hits === 1 ? " likely app" : " likely apps") + " in this batch." +
        (unknown ? " Could not check " + unknown + "." : "") + " Only default branches were checked.");
    });
  }
  el("scan").onclick = () => scan(false);
  el("bulk").onclick = () => scan(true);
  el("confirm").onclick = () => run(async signal => {
    if (!selected) return;
    status("Fetching history and checking Git objects…");
    const active = activeCatalog();
    const result = await cloneApp(active, selected, signal, text => {
      if (!signal.aborted) status(text);
    });
    signal.throwIfAborted();
    await active.revalidate(signal, chosen);
    if (!owner || active !== catalog || owner !== connection()?.user()) throw Error("The active account changed.");
    signal.throwIfAborted();
    await create(result.name, result.files, { gitRepo: result.gitRepo }, signal);
    signal.throwIfAborted();
    dialog.close();
    report("GitHub  Opened " + result.name + " with " + result.commits + " commits." +
      (result.anchors ? " GitHub retains the original bytes for " + result.anchors + " commits." : ""));
  });
  window.addEventListener("pagehide", () => { clear(); dialog.close(); });
  return { show, changed: () => { if (dialog.open) { clear(); run(start); } } };
}
