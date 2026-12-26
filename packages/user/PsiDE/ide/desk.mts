import { renderReport, type Efficiency } from "./efficiency.mjs";
import { attachIntelliSense } from "./intellisense.mjs";
import { buildThreads, setBuildThreads, threadLimit } from "./build-jobs.mjs";
import { attachDebugger } from "./debug-panel.mjs";
import { attachCapture } from "./ai-capture.mjs";
import { attachAssistant } from "./ai-panel.mjs";
import { showDependencies } from "./dependencies.mjs";
import {
  apiCatalog,
  showApi,
  linkedAccounts,
  builtAccounts,
  projectService,
} from "./account-api.mjs";
import { publisher } from "./publish.mjs";
import { deployment, rebindProject } from "./deploy-panel.mjs";
import {
  applicationGroups,
  binaryDetails,
  projectInfo,
  selectImplementation,
} from "./app-view.mjs";
import { homeShell } from "./home-shell.mjs";
import { selfPreview } from "./self-preview.mjs";
import { attachDeveloper } from "./developer-view.mjs";
import { verification } from "./verify-panel.mjs";
import { playground } from "./playground.mjs";
import { upgradeExample, ticketsBuildNote } from "./example-upgrade.mjs";
import {
  prompt as promptText,
  inPreview,
  decodeChecks,
  parseReply,
} from "./prompt.mjs";
import { commit, checkout, bundle, normalizeRepo, workingTreeId } from "./git.mjs";
import { attachBranches } from "./git-panel.mjs";
import { readRepo, writeRepo, sameRepo, storeError } from "./git-store.mjs";
import { signingOptions, attachGitApp } from "./git-app.mjs";
import { attachGitHubOpen } from "./github-open.mjs";
import { attachGitHub } from "./github-panel.mjs";
import { createProject, localInput } from "./project.mjs";
import { attachTests } from "./test-panel.mjs";
import { attachAudit } from "./audit-panel.mjs";
import { attachChainPanel } from "./chain-panel.mjs";
import { profile, record, recordText } from "./provenance.mjs";
import { safePath, textFile, byteCount } from "./files.mjs";
declare const JSZip: new () => {
  file(name: string, data:Uint8Array, options:{date:Date;createFolders:boolean;unixPermissions:number}):void;
  generateAsync(options:{type:"blob";compression:"STORE";platform:"UNIX"}):Promise<Blob>;
};
import type {Repository, Tree} from "./git.mjs";

type Repo = Repository & { userAuthor?: string };
interface RemoteTarget {repo: string; branch: string}
interface Remote extends RemoteTarget {head: string; localBranch: string; version: string}
interface Local {key:string; files: Tree; repo?: Repo | null; revision:number}
interface Sync {signal: AbortSignal; revision: number; files: Tree; before?: Remote; after?: Remote}
interface Opening {name:string; owner?:string|null; signal?:AbortSignal}
interface Imported {gitRepo:Repo; link?:Remote}
interface Stored {files?:Tree; repo?:Repo; version?:string}
interface Build {checkedService?:{efficiency?:Efficiency};account:string; name:string; preview?:Uint8Array; files:Tree; sdk?:string; tree:string; hash:string}
interface Dependency {name:string; methods?:string[]; sources?:string[]; reason?:string}
interface Example {name:string; folder:string; files:string[]}
type FileItem = { path:string; name:string; role?:string; generated?:boolean; target?:boolean };
type Controls = Record<"project" | "implementation" | "test-user" | "debug-source" | "debug-user" | "debug-kind" | "op-branch" | "dev-history" | "verify-mode" | "binding" | "build-threads" | "chain-source" | "chain-filter" | "ai-mode" | "ai-budget" | "starter-type" | "git-ref" | "git-base" | "git-access" | "git-shared" | "git-shared-branch" | "gh-permission" | "gh-pick" | "gh-compare" | "git-path" | "git-start" | "deploy-account", HTMLElementTagNameMap["select"]> &
  Record<"new-project" | "lab" | "chain" | "open" | "save" | "build" | "deploy" | "mobile-chain" | "add" | "app-view" | "file-view" | "restore" | "debug-open" | "ai-open" | "vim" | "settings" | "rename" | "remove" | "clear" | "widen" | "ui-test" | "rerun" | "export" | "wallet" | "reset-lab" | "debug-close" | "debug-run" | "debug-over" | "debug-into" | "debug-out" | "debug-back" | "debug-stop" | "git" | "github-view" | "explore" | "verify" | "op-close" | "op-access" | "op-scan" | "op-bulk" | "op-more" | "op-next-branches" | "op-folder" | "op-stop" | "op-confirm" | "dev-close" | "dev-read" | "dev-verify" | "dev-fork" | "dev-original" | "fork-cancel" | "fork-create" | "verify-close" | "verify-run" | "verify-download" | "verify-open" | "close-settings" | "clean-build" | "clear-cache" | "chain-edit" | "chain-run" | "chain-download" | "ai-reset" | "ai-keep" | "ai-discard" | "ai-connect" | "ai-refresh" | "ai-folder" | "ai-check" | "ai-apply" | "ai-inspect" | "ai-ask" | "ai-copy" | "ai-back" | "ai-submit" | "ai-stop" | "try-sample" | "copy-prompt" | "use-reply" | "git-local" | "git-remote" | "git-new" | "git-publish" | "git-merge" | "git-rebase" | "git-compare" | "git-request" | "git-create" | "git-manage" | "git-available" | "git-send" | "git-copy" | "git-receive" | "commit-btn" | "pin" | "git-changes" | "bundle" | "receipt" | "gh-open-project" | "gh-forget" | "gh-connect" | "gh-discover" | "gh-more" | "gh-browse" | "gh-full-fetch" | "gh-full-open" | "gh-full-push" | "gh-fetch" | "gh-unlink" | "gh-mode" | "gh-refresh" | "gh-settings" | "gh-more-branches" | "gh-track" | "gh-use" | "gh-older" | "gh-copy" | "gh-import" | "gh-new-branch" | "gh-update" | "gh-open" | "gh-link" | "gh-push" | "git-more" | "git-op-cancel" | "git-op-ok" | "gh-cancel" | "gh-confirm" | "close" | "edit-listing" | "check-accounts" | "manage-accounts" | "new-account" | "switch-account" | "rebind" | "apply", HTMLElementTagNameMap["button"]> &
  Record<"saved" | "badge" | "read-only" | "state" | "debug-mode" | "debug-args-title" | "debug-depth" | "debug-frame-name" | "debug-count" | "branch" | "cursor" | "target" | "op-scope" | "op-count" | "chain-status" | "ai-project" | "ai-count" | "ai-bytes" | "ai-status" | "git-total" | "gh-vault-note" | "gh-count" | "gh-by" | "gh-remove-note", HTMLElementTagNameMap["span"]> &
  Record<"directory" | "debug-method" | "debug-line" | "op-filter" | "op-only" | "dev-account" | "dev-search" | "fork-account" | "verify-network" | "verify-account" | "verify-input" | "app-name" | "git-create-name" | "git-sign" | "author" | "message" | "gh-repo" | "gh-branch" | "gh-remember" | "gh-write" | "gh-publish-name" | "gh-search" | "gh-message" | "gh-delete" | "git-name" | "match", HTMLElementTagNameMap["input"]> &
  Record<"mobile", HTMLElementTagNameMap["nav"]> &
  Record<"service-picker" | "debug-method-field" | "ai-budget-row" | "ai-paste" | "gh-temporary" | "gh-delete-row" | "git-path-label" | "git-op-start" | "git-op-name" | "confirmLabel", HTMLElementTagNameMap["label"]> &
  Record<"tree" | "vim-editor" | "debug-lines" | "sandbox-tools" | "frame" | "lab-status-line" | "stats" | "debug-body" | "debug-feedback" | "debug-note" | "debug-chain-fields" | "debug-signature" | "debug-frames" | "debug-variables" | "debug-breakpoints" | "op-catalog" | "op-list" | "op-checkout" | "dev-views" | "dev-nav" | "dev-list" | "dev-file" | "dev-text" | "dev-git" | "network-fields" | "check-result" | "chain-result" | "chain-counts" | "chain-manifest-data" | "chain-steps" | "ai-confirm" | "ai-privacy" | "ai-context" | "ai-files" | "ai-thread" | "ai-draft" | "ai-review" | "git-branches" | "git-integrate" | "git-comparison" | "git-log-label" | "commits" | "gh-connection" | "gh-vault" | "gh-discovery" | "gh-publish" | "gh-branches" | "gh-timeline" | "gh-rows" | "gh-body" | "gh-parents" | "gh-foot" | "gh-review" | "gh-files" | "gh-send" | "git-conflicts" | "listing" | "account-options" | "summary", HTMLElementTagNameMap["div"]> &
  Record<"filename" | "console-count" | "debug-status" | "ai-title", HTMLElementTagNameMap["b"]> &
  Record<"account-api" | "preview" | "debug-panel" | "dev-content" | "dev-browser" | "git-here" | "github" | "gh-history" | "gh-inspect", HTMLElementTagNameMap["section"]> &
  Record<"numbers" | "paint" | "log" | "console-output" | "debug-result" | "git-patch", HTMLElementTagNameMap["pre"]> &
  Record<"source" | "debug-args" | "ai-task" | "ai-raw" | "ai-reply" | "prompt-body" | "lab-response", HTMLElementTagNameMap["textarea"]> &
  Record<"app-console" | "debug-config" | "debug-stack" | "debug-scope" | "chain-manifest" | "ai-tools" | "git-account" | "gh-access" | "build-details", HTMLElementTagNameMap["details"]> &
  Record<"debug-options" | "op-controls" | "gh-controls", HTMLElementTagNameMap["fieldset"]> &
  Record<"debug-methods", HTMLElementTagNameMap["datalist"]> &
  Record<"debug-jump" | "dev-form" | "fork-form" | "create" | "git-create-form" | "commit" | "git-op-form" | "confirm", HTMLElementTagNameMap["form"]> &
  Record<"op-dialog" | "developer" | "dev-import" | "verification" | "editor-settings" | "chain-dialog" | "ai-dialog" | "lab-dialog" | "starter" | "repository" | "git-diff" | "git-operation" | "gh-approval" | "review", HTMLElementTagNameMap["dialog"]> &
  Record<"op-title" | "developer-title" | "fork-title" | "verify-title" | "setting-title" | "chain-title" | "git-title" | "git-diff-title" | "git-op-title" | "gh-question" | "review-title", HTMLElementTagNameMap["h2"]> &
  Record<"op-lead" | "op-status" | "dev-status" | "fork-source" | "fork-error" | "verify-note" | "threads-hint" | "settings-status" | "chain-empty" | "ai-folder-help" | "ai-folder-name" | "lab-status" | "starter-info" | "new-error" | "branch-detail" | "git-distance" | "git-access-status" | "git-status" | "git-help" | "gh-help" | "gh-transfer-note" | "gh-status" | "gh-summary" | "gh-guide" | "git-diff-detail" | "git-op-description" | "git-op-error" | "gh-detail" | "release-network" | "owned-help" | "instruction" | "outcome", HTMLElementTagNameMap["p"]> &
  Record<"op-cost", HTMLElementTagNameMap["small"]> &
  Record<"op-target" | "dev-path" | "verify-status" | "chain-project" | "gh-owner" | "gh-target" | "gh-name" | "gh-active" | "gh-subject" | "gh-result", HTMLElementTagNameMap["strong"]> &
  Record<"dev-cid" | "chain-path" | "chain-command", HTMLElementTagNameMap["code"]> &
  Record<"chain-manifest-title" | "build-summary", HTMLElementTagNameMap["summary"]> &
  Record<"gh-new-token" | "gh-on-github", HTMLElementTagNameMap["a"]> &
  Record<"gh-last-step", HTMLElementTagNameMap["li"]> &
  Record<"gh-local-ref", HTMLElementTagNameMap["bdi"]>;
function $<K extends keyof Controls>(id: K): Controls[K];
function $(id:string):HTMLElement;
function $(id:string) {return document.getElementById(id)!;}
// Offline previews can be framed without common-lib or a dock handshake.
if (window.top === window) document.querySelector("header .word")?.removeAttribute("hidden");
const main = document.querySelector("main")!;
const select = $("project"),
  edit = $("source");
const messageOf = (err:unknown) => err instanceof Error ? err.message : String(err);
const say = (text: string) => {
  $("log").textContent += text + "\n";
  $("log").scrollTop = $("log").scrollHeight;
};
const decoder = new TextDecoder(),
  encode = (s: string) => new TextEncoder().encode(s);
const text = (bytes?: Uint8Array) => decoder.decode(bytes);
const b64 = (a: Uint8Array) => {
  let s = "";
  for (let i = 0; i < a.length; i += 8192)
    s += String.fromCharCode(...a.subarray(i, i + 8192));
  return btoa(s);
};
const size = (bytes: number) =>
  bytes > 1048576
    ? (bytes / 1048576).toFixed(2) + " MB"
    : bytes > 1024
      ? Math.ceil(bytes / 1024) + " KB"
      : bytes + " B";
const node = <K extends keyof HTMLElementTagNameMap,>(tag: K, value: string | number, cls = "") => {
  const el = document.createElement(tag);
  el.textContent = String(value);
  el.className = cls;
  return el;
};
let files: Tree = new Map(),
  active = "",
  generatedPath: string | null,
  workspace: string,
  built: Build | null = null,
  revision = 0,
  job = 0,
  runner: Worker | undefined,
  pending = false,
  loading = 0,
  saveJob: number | undefined;
const database = new Promise<IDBDatabase>((resolve, reject) => {
  const request = indexedDB.open("pside-sources", 1);
  request.onupgradeneeded = () => request.result.createObjectStore("projects");
  request.onerror = () => reject(request.error);
  request.onsuccess = () => resolve(request.result);
});
async function stored<T=unknown>(key: string, value?: unknown): Promise<T> {
  const db = await database;
  return new Promise((resolve, reject) => {
    const t = db.transaction("projects", value ? "readwrite" : "readonly");
    const s = t.objectStore("projects");
    const req = value ? s.put(value, key) : s.get(key);
    t.oncomplete = () => resolve(req.result);
    t.onabort = () => reject(t.error);
  });
}
let repo: Repo|null = null, fileGeneration: string|undefined, savedRevision = -1;
const generationKey = (key: string) => "file-generation/" + key;
// Capture the checkout, its ref and its optimistic write token together.
async function readProject(key: string, migrate = true): Promise<Stored> {
  const db = await database.catch(() => null);
  if (!db) return {};
  return new Promise<Stored>((resolve,reject)=>{
    const transaction = db.transaction("projects", migrate ? "readwrite" : "readonly");
    const store = transaction.objectStore("projects");
    const copy = store.get(key), version = store.get(generationKey(key));
    let history: Repo|undefined;
    readRepo(store, repoKey(key), (value: Repo) => { history = value; });
    transaction.oncomplete = () => resolve({files:copy.result,repo:history,version:version.result});
    // Even a device too full to migrate must be able to open the old
    // checkout and export it. Never silently replace a failed read.
    transaction.onabort = () => migrate && transaction.error?.name === "QuotaExceededError"
      ? resolve(readProject(key, false)) : reject(storeError(transaction));
  });
}
// Keep GitHub checkouts and recent-project pointers scoped to the Home user.
// The origin already identifies the network. This prevents accidental display
// across accounts, not direct disk access by the browser profile's owner.
const privatePrefix = "user-gh:";
const ownerOf = (key: string) => key?.startsWith(privatePrefix) ? key.split(":")[1] : null;
const listKey = (owner: string|null|undefined) => owner ? "github-projects/" + owner : "names";
const lastKey = (owner: string|null|undefined) => owner ? "recent-project/" + owner : "lastProject";
const currentOwner = () => github.vault()?.localUser() || null;
function checkOwner(key: string) {
  if (ownerOf(key) && ownerOf(key) !== currentOwner())
    throw Error("Sign in to the Home account that cloned this project.");
}
const repoKey = (key: string) => "git/" + key;
const branch = (dirty: boolean) => {
  $("branch").textContent = repo
    ? repo.branch+" · " + repo.head.slice(0, 8) + (dirty ? " · modified" : "")
    : "Git · Commit changes";
};
async function refreshBranch() {
  const current = repo,
    at = revision;
  if (!current) return branch(true);
  const id = await workingTreeId(current,files);
  if (at === revision && current === repo) branch(id !== current.tree);
}
// The active head can stay the same through a checkout or fetch. Compare the
// repository generation as well before updating objects, refs and working files.
// A second tab can never silently replace this project's commit history.
async function saveCommit(key: string, next: Repo, previous: Repo | null | undefined, copy: Tree, sync?: Sync, opening?: Opening) {
  const db = await database;
  const editing = workspace === key, write = crypto.randomUUID(), currentRevision = revision;
  return new Promise<void>((resolve, reject) => {
    const tx = db.transaction("projects", "readwrite"),
      store = tx.objectStore("projects");
    const stamp = store.get(generationKey(key)),
      names = opening && store.get(listKey(opening.owner)),
      working = sync && store.get(key),
      remote = sync?.before && store.get(remoteKey(key, sync.before.localBranch)),
      prior = store.get(repoKey(key));
    let stale = false;
    prior.onsuccess = () => {
      if (opening?.signal?.aborted || (opening?.owner && opening.owner !== currentOwner()) ||
          stamp.result !== (editing ? fileGeneration : undefined) ||
          (editing && (workspace !== key || currentRevision !== revision)) ||
          !sameRepo(prior.result,previous) || (sync && (
        sync.signal.aborted || revision !== sync.revision || workspace !== key ||
        (sync.before && remote?.result?.version !== sync.before.version) ||
        !sameContents(working?.result,sync.files)
      ))) {
        stale = true;
        tx.abort();
        return;
      }
      // A new GitHub checkout, its history and its name become visible together.
      if (opening) store.put({ ...names?.result, [key]: opening.name }, listKey(opening.owner));
      store.put(write, generationKey(key));
      store.put(copy, key);
      if (sync?.after) store.put(sync.after, remoteKey(key, sync.after.localBranch));
      writeRepo(store, repoKey(key), {...next,writeID:write}, prior.result);
    };
    tx.oncomplete = () => {
      next.writeID = write;
      if (editing && workspace === key) {
        fileGeneration = write;
        savedRevision = currentRevision;
      }
      resolve();
    };
    tx.onabort = () =>
      reject(
        stale
          ? Error(
              "Git history or working files changed. Save a copy and reopen the project.",
            )
          : storeError(tx),
      );
  });
}
function sameContents(map: unknown, snapshot: Tree) {
  if (!(map instanceof Map) || map.size !== snapshot.size) return false;
  for (const [name,data] of snapshot) {
    const other=map.get(name);
    if (other?.length!==data.length || data.some((byte,i)=>other[i]!==byte)) return false;
  }
  return true;
}
// Existing browser projects used a single snapshot on main.
const remoteKey = (id: string, branch = "main") =>
  branch === "main" ? "github/" + id : "github-branch/" + id + "/" + branch;
// A fetch in another tab must never redirect an already reviewed push.
async function rememberRemote(key: string, before: Remote|undefined, next?: Remote) {
  const ref=remoteKey(key, (before || next)?.localBranch);
  const db = await database;
  return new Promise<void>((resolve, reject) => {
    const tx = db.transaction("projects", "readwrite"),
      store = tx.objectStore("projects"),
      request = store.get(ref);
    request.onsuccess = () => {
      if (request.result?.version !== before?.version) return tx.abort();
      if (next) store.put(next, ref);
      else store.delete(ref);
    };
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error || Error("GitHub link changed in another tab. Reopen Git history."));
  });
}
async function addWorkspace(name: string, copy: Tree, imported?: Imported, signal?: AbortSignal, owner?: string|null) {
  const id = (owner ? privatePrefix + owner + ":" : "user-") + crypto.randomUUID();
  const opening = imported?.gitRepo && {name, signal, owner};
  checkOwner(id);
  if (imported?.gitRepo) {
    await saveCommit(id, imported.gitRepo, undefined, copy, undefined, opening);
    if(imported.link)await rememberRemote(id, undefined, imported.link);
  } else await stored(id, copy);
  if (!opening) await stored("names", { ...(await stored<Record<string,string>>("names")), [id]: name });
  signal?.throwIfAborted();
  checkOwner(id);
  if (![...select.options].some(o => o.value === id)) select.add(new Option(name, id));
  await activate(id, copy);
}
$("starter-type").onchange = () => {
  const type = $("starter-type").value;
  $("starter-info").textContent =
    type === "react"
      ? "React with TypeScript and CSS."
      : type === "rust"
        ? "React with a standalone Rust Wasm module. Uses the Rust SDK."
        : "React with a freestanding C++20 Wasm module. Use Tickets for a C++23 Psibase service with Boost.";
};
$("new-project").onclick = () => {
  $("starter-type").dispatchEvent(new Event("change"));
  $("app-name").value = "";
  $("new-error").textContent = "";
  $("starter").showModal();
};
$("create").onsubmit = async (e) => {
  e.preventDefault();
  const account = $("app-name").value.trim();
  const btn = $("create").querySelector("button")!;
  btn.disabled = true;
  try {
    const project = await createProject(account, $("starter-type").value);
    await addWorkspace(account, project);
    $("starter").close();
    run(false);
  } catch (err) {
    $("new-error").textContent = messageOf(err);
  } finally {
    btn.disabled = false;
  }
};
for (const el of document.querySelectorAll<HTMLButtonElement>("button.dismiss"))
  el.onclick = () => el.closest("dialog")?.close();
const gitStatus = (s: string) => {
  $("git-status").textContent = s;
};
function drawHistory() {
  $("branch-detail").textContent =
    projectName() + " · "+ (repo?.branch||"main") +" · " + files.size + " files in this browser";
  branchPanel.draw(repo);
  $("bundle").disabled = !repo;
  $("receipt").disabled =
    !repo || !built || !built.sdk || built.tree !== repo?.tree;
  $("receipt").title = !repo || !built?.sdk ? "Commit and build with a locked SDK." :
    repo.tree !== built.tree ? "The complete Git tree must match the build inputs. Hidden files and executable modes can prevent a match." : "Download a detached build record.";
  $("pin").hidden = files.has("pside.lock") || !files.has("pside.json");
  $("commits").replaceChildren();
  for (const h of repo?.history || []) {
    const row = node("div", "", "commit-row");
    const detail = node("div", h.message);
    const meta = node(
      "span",
      h.oid.slice(0, 9) +
        " · " +
        h.author +
        " · " +
        new Date(h.epoch * 1000).toLocaleDateString(),
    );
    detail.append(meta);
    detail.title = h.oid + (h.parents?.length ? "\nParents " + h.parents.join(" · ") : "");
    if(h.parents?.length>1)meta.append(" · "+h.parents.length+" parents");
    const branchHere=node("button","Branch…");
    branchHere.title="Create a branch from "+h.oid;
    branchHere.onclick=()=>branchPanel.create(h.oid);
    const restore = node("button", "Restore");
    restore.onclick = async () => {
      const local=currentGit();
      if (
        !(await branchPanel.confirmRestore(h.oid))
      )
        return;
      try {
        if(!local.repo)throw Error("Open a repository first.");
        const restored = await checkout(local.repo, h.oid);
        await persistGit(local, local.repo, restored, new AbortController().signal);
        $("repository").close();
      } catch (err) {
        gitStatus(messageOf(err));
      }
    };
    row.dataset.oid=h.oid;
    const diff=node("button","Diff");
    diff.title="Compare this revision to its first parent";
    diff.onclick=()=>branchPanel.diff(h);
    row.append(detail,diff,branchHere,restore);
    $("commits").append(row);
  }
}
const currentGit=()=>({key:workspace,files,repo,revision});
async function checkLocal(local: Local,signal: AbortSignal){
 signal.throwIfAborted();
 if(!sameRepo(await stored(repoKey(local.key)),local.repo)||workspace!==local.key||repo!==local.repo||revision!==local.revision)throw Error("The repository changed. Reopen Git history.");
 signal.throwIfAborted();
}
async function persistGit(local: Local,next: Repo,copy: Tree,signal: AbortSignal){
  await checkLocal(local,signal);
  if(saveJob)await save();
  await checkLocal(local,signal);
  if(!copy.size)throw Error("This revision has no editable project files.");
  const change=!sameContents(copy,local.files);
  const snapshot={...next};
  await saveCommit(local.key,snapshot,local.repo,copy,{signal,revision:local.revision,files:local.files});
  if(workspace!==local.key||revision!==local.revision)return;
  if(change)await activate(local.key,copy,false,snapshot);
  else {repo=snapshot;await refreshBranch();}
  drawHistory();
}
const branchPanel=attachBranches({current:currentGit,persist:persistGit,status:gitStatus});
const github = attachGitHub({
  onVaultChange: () => {
    openGitHub.changed();
    if (libraryReady) void updateAccountProjects();
  },
  current: currentGit,
  checkLocal,
  persistGit,
  nameBranch:branchPanel.nameRemote,
  finishGit:(message: string,target?: RemoteTarget)=>{
    github.reset();
    $("author").value = repo?.userAuthor || "PsiDE User";
    drawHistory();
    if(target){
      const item=Array.from($("git-base").options).find(o=>o.dataset.label===target.repo+" / "+target.branch);
      if(item){item.selected=true;$("git-base").dispatchEvent(new Event("change"));}
    }
    gitStatus(message);
    say(message);
  },
  read: (key: string, branch: string) => stored(remoteKey(key, branch)),
  localHead: async (key: string) => (await stored<Repo>(repoKey(key)))?.head,
  remember: rememberRemote,
  create: (name: string, copy: Tree, imported: Imported) => addWorkspace(name, copy, imported, undefined, currentOwner()),
  async update(local: Local, next: Repo, copy: Tree, sync: Sync) {
    clearTimeout(saveJob);
    await saveCommit(local.key, next, local.repo, copy, sync);
    if (workspace===local.key && revision===local.revision) {
      await activate(local.key, copy, false, next);
      say("GitHub  Updated to " + sync.after?.head);
    }
  },
});
$("git").onclick = async () => {
  github.reset();
  $("message").value = "";
  $("author").value = repo?.userAuthor || "PsiDE User";
  drawHistory();
  gitStatus(
    repo
      ? "HEAD " + repo.head
      : "First commit starts local history. Review files for secrets before committing.",
  );
  $("repository").showModal();
};
$("github-view").onclick = () => {
  $("git").click();
  github.browseProject();
};
$("pin").onclick = async () => {
  try {
    const data = await localInput("sdk/" + profile(files) + ".lock");
    if (!files.has("pside.lock")) files.set("pside.lock", data);
    invalidate();
    tree();
    await save();
    drawHistory();
    gitStatus("Added pside.lock. Commit it, then build.");
  } catch (err) {
    gitStatus(messageOf(err));
  }
};
$("commit").onsubmit = async (e) => {
  e.preventDefault();
  const btn = $("commit-btn");
  btn.disabled = true;
  const at = revision,
    key = workspace,
    previous = repo,
    copy = new Map(files);
  try {
    const next = await commit(
      copy,
      previous,
      $("message").value,
      $("author").value,
      undefined,
      await signingOptions(),
    );
    if (at !== revision || key !== workspace)
      throw Error("The project changed. Review the source and try again.");
    clearTimeout(saveJob);saveJob=undefined;
    next.userAuthor = $("author").value.trim();
    await saveCommit(key, next, previous, copy);
    if (key !== workspace) return;
    repo = next;
    $("message").value = "";
    drawHistory();
    await refreshBranch();
    gitStatus("Committed " + repo.head);
    say("Git  " + repo.head);
  } catch (err) {
    gitStatus(messageOf(err));
  } finally {
    btn.disabled = false;
  }
};
$("bundle").onclick = async () => {
  try {
    if (!repo) throw Error("Commit a version first.");
    downloadBlob(
      new Blob([await bundle(repo)], { type: "application/octet-stream" }),
      projectName() + ".bundle",
    );
  } catch (err) {
    gitStatus(messageOf(err));
  }
};
$("receipt").onclick = async () => {
  try {
    if (!repo || !built?.sdk || built.tree !== repo.tree)
      throw Error("Commit changes and build the locked project first.");
    const obj = await record(
      new Map(files),
      built,
      repo.head,
      repo.tree,
      built.sdk,
    );
    downloadBlob(
      new Blob([recordText(obj)], { type: "application/json" }),
      built.account + ".pside.json",
    );
  } catch (err) {
    gitStatus(messageOf(err));
  }
};
function save() {
  const key = workspace,
    n = revision;
  if (!key) return true;
  clearTimeout(saveJob);saveJob=undefined;
  if (savedRevision === n) return true;
  const copy = new Map(files), write=crypto.randomUUID();
  $("saved").textContent = "Saving…";
  // A delayed editor save must not undo a branch switch in another tab.
  return database.then(db=>new Promise<void>((resolve,reject)=>{
    const tx=db.transaction("projects","readwrite"),store=tx.objectStore("projects"),r=store.get(generationKey(key));
    r.onsuccess=()=>{
      if (r.result!==fileGeneration || workspace!==key) return tx.abort();
      store.put(copy,key);
      store.put(write,generationKey(key));
    };
    tx.oncomplete=()=>{
      if (workspace===key) {fileGeneration=write;savedRevision=n;}
      resolve();
    };
    tx.onabort=()=>reject(tx.error||Error("Project changed in another tab."));
  }))
    .then(() => {
      if (n === revision) $("saved").textContent = "Saved locally";
      return true;
    })
    .catch((error) => {
      $("saved").textContent = "Could not save · download source";
      say(messageOf(error) + " Download Source to keep your edits before reloading.");
      return false;
    });
}
function schedule() {
  clearTimeout(saveJob);
  $("saved").textContent = "Editing";
  saveJob = setTimeout(save, 450);
}
function pane(value: string) {
  main.dataset.pane = value;
  document
    .querySelectorAll<HTMLButtonElement>("[data-pane]:is(button)")
    .forEach((el) => el.classList.toggle("current", el.dataset.pane === value));
}
$("mobile").onclick = (e) => {
  if (e.target instanceof HTMLElement && e.target.dataset.pane) pane(e.target.dataset.pane);
};
pane("code");
function projectName() {
  return select.selectedOptions[0]?.textContent || "project";
}
function status(label: string, mode = "") {
  $("state").textContent = label;
  $("state").className = mode;
}
const lab = playground({ say });
function box(title: string, info: string) {
  lab.pause();
  const d = node("div", "", "message");
  d.append(node("strong", title), node("div", info));
  $("frame").replaceChildren(d);
}
function invalidate() {
  debugPanel.invalidate();
  stopCheck();
  $("ui-test").hidden = true;
  $("stats").style.color = "";
  ++revision;
  branch(true);
  if (built) {
    built = null;
    if (generatedPath && files.has(active)) openFile(active, false);
    tree();
  }
  // Never let an obsolete cold build swallow the next :build or ⌘Enter.
  if (pending) {
    cancel();
    say("Source changed · stopped the previous build");
    box("Source changed", "Choose Build to preview your edits.");
  }
  status("Changed");
  for (const key of ["export", "rerun"] as const) $(key).disabled = true;
  $("deploy").disabled = !files.has("pside.json");
  $("stats").textContent = "Build to preview the current source.";
  if ($("frame").querySelector("iframe") || !$("sandbox-tools").hidden)
    box("Preview paused", "Build your changes with ⌘ or Ctrl + Enter.");
}
function paint() {
  const v = edit.value;
  const html = (s: string) =>
    s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
  let pos = 0,
    output = "";
  const pattern =
    /\/\/[^\n]*|\/\*[\s\S]*?\*\/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|\b(?:from|as|import|fn|use|const|let|var|function|export|default|return|await|async|pub|type|class|new|interface|if|else|true|false|null|for|while|typeof|extern|u32|u64|bool)\b|\b\d+(?:\.\d+)?\b|<\/?[\w-]+|\b[A-Z][a-zA-Z]*\b/g;
  if (v.length <= 150000)
    for (const m of v.matchAll(pattern)) {
      const t = m[0],
        cls =
          t[0] === "/"
            ? "com"
            : /['"`]/.test(t[0])
              ? "str"
              : /^\d/.test(t)
                ? "num"
                : /^[<A-Z]/.test(t)
                  ? "tag"
                  : "kw";
      output +=
        html(v.slice(pos, m.index)) +
        '<i class="' +
        cls +
        '">' +
        html(t) +
        "</i>";
      pos = m.index + t.length;
    }
  $("paint").innerHTML = output + html(v.slice(pos)) + "\n";
  $("numbers").textContent =
    v
      .split("\n")
      .map((_, i) => i + 1)
      .join("\n") + "\n";
  sync();
  cursor();
}
function cursor() {
  if (!vimEditor) showCursor(edit.selectionStart);
}
function showCursor(offset: number) {
  const s = edit.value.slice(0, offset);
  const line = s.split("\n").length;
  debugPanel.cursor(line);
  $("cursor").textContent = edit.readOnly
    ? "Read only"
    : "Ln " +
      line +
      "   Col " +
      (s.length - s.lastIndexOf("\n"));
}
function sync() {
  debugPanel.scroll();
  $("numbers").scrollTop = $("paint").scrollTop = edit.scrollTop;
  $("paint").scrollLeft = edit.scrollLeft;
}
edit.onscroll = sync;
edit.onclick = edit.onkeyup = edit.onselect = cursor;
edit.oninput = () => {
  if (active && !edit.readOnly) {
    files.set(active, encode(edit.value));
    invalidate();
    if (/(?:^|\/)(?:pside\.json|psibase\.json|Cargo\.toml)$/.test(active))
      tree();
    if (!vimEditor) paint();
    intelligence.changed();
    schedule();
  }
};
edit.onkeydown = (e) => {
  if (e.key === "Tab" && !edit.readOnly) {
    e.preventDefault();
    edit.setRangeText("  ", edit.selectionStart, edit.selectionEnd, "end");
    edit.dispatchEvent(new Event("input"));
  }
};
// Vim is an editor preference. Plain editing still works with storage blocked
// or when the optional module cannot be loaded by a hosted installation.
let vimEditor: ReturnType<typeof import("./vim.mjs").mount>|undefined,
  vimRevision = 0;
async function readSetting(name: string, key: string) {
  try {
    const value = localStorage.getItem(name);
    if (value != null) return value;
  } catch {}
  return stored<string>(key).catch(() => null);
}
let vimEnabled = (await readSetting("pside.vim", "settings/editor-keys")) === "on";
const threads = $("build-threads");
const savedThreads = await readSetting("pside.buildThreads", "settings/build-threads");
threads.options[0].textContent = "Auto (" + threadLimit("auto") + ")";
threads.value = savedThreads && /^[1-4]$/.test(savedThreads) ? savedThreads : "auto";
setBuildThreads(threads.value);
threads.onchange = () => {
  setBuildThreads(threads.value);
  saveSetting("pside.buildThreads", "settings/build-threads", threads.value);
};
async function openEditor(toggle = false) {
  const turn = ++vimRevision;
  const parent = $("vim-editor");
  const previous = vimEditor?.close();
  vimEditor = undefined;
  parent.hidden = true;
  if (toggle && previous) {
    edit.setSelectionRange(previous.offset, previous.offset);
    edit.scrollTop = previous.scrollTop;
    edit.scrollLeft = previous.scrollLeft;
  }
  $("vim").disabled = edit.readOnly;
  $("vim").setAttribute("aria-pressed", String(vimEnabled));
  paint();
  intelligence.refresh();
  debugPanel.gutter();
  if (!vimEnabled || edit.readOnly) {
    if (toggle) edit.focus();
    return;
  }
  try {
    const { mount } = await import("./vim.mjs");
    // A different file may have been selected while the module loaded.
    if (turn !== vimRevision) return;
    parent.hidden = false;
    vimEditor = mount({
      parent,
      path: active,
      source: edit,
      save,
      run,
      onChange(value: string) {
        if (turn !== vimRevision) return;
        edit.value = value;
        edit.dispatchEvent(new Event("input"));
      },
      onCursor: showCursor,
      onLine: debugPanel.sourceClick,
    });
    debugPanel.gutter();
    if (
      !$("editor-settings").open &&
      (toggle || matchMedia("(pointer: fine)").matches)
    )
      vimEditor.focus();
  } catch (err) {
    if (turn !== vimRevision) return;
    parent.replaceChildren();
    parent.hidden = true;
    $("vim").setAttribute("aria-pressed", "false");
    vimEnabled = false;
    say("Using the standard editor. Vim could not start. " + messageOf(err));
  }
}
function saveSetting(name: string, key: string, value: string|boolean) {
  let local = false;
  try {
    localStorage.setItem(name, String(value));
    local = true;
  } catch {}
  stored(key, value)
    .then(
      () => true,
      () => local,
    )
    .then((saved) => {
      $("settings-status").textContent = saved
        ? "Saved for all projects in this browser."
        : "Storage is unavailable. This choice lasts until you close the editor.";
    });
}
function setVim(on: boolean) {
  vimEnabled = on;
  $("binding").value = on ? "vim" : "standard";
  saveSetting("pside.vim", "settings/editor-keys", on ? "on" : "off");
  openEditor(true);
}
$("vim").onclick = () => setVim(!vimEnabled);
$("settings").onclick = () => {
  $("binding").value = vimEnabled ? "vim" : "standard";
  $("editor-settings").showModal();
};
$("binding").onchange = () => setVim($("binding").value === "vim");
for (const [id, options] of [
  ["clean-build", { clean: true }],
  ["clear-cache", { clearCache: true }],
] as const) {
  $(id).onclick = () => {
    if (pending) {
      $("settings-status").textContent = "Finish or cancel the current build first.";
      return;
    }
    $("editor-settings").close();
    run(true, undefined, undefined, options);
  };
}
$("close-settings").onclick = () => $("editor-settings").close();
const ext = (name: string) =>
  name.split("/").pop()!.split(".").pop()!.replace(/^_/, "").toLowerCase();
function language(path: string) {
  const suffix = ext(path);
  if (suffix === "rs") return "Rust";
  if (suffix === "cpp") return "C++";
  if (suffix === "graphql") return "GQL";
  return suffix.slice(0, 5).toUpperCase();
}
let view:string | null;
try {
  view = localStorage.getItem("pside.view");
} catch {}
view ??= await stored<string>("settings/view").catch(() => null);
if (view !== "files") view = "app";
function chooseView(next: string) {
  if (next === view) return;
  closeAccountApi();
  view = next;
  try {
    localStorage.setItem("pside.view", next);
  } catch {}
  stored("settings/view", next).catch(() => {});
  if (generatedPath) openFile(active, false);
  tree(true);
}
$("app-view").onclick = () => chooseView("app");
$("file-view").onclick = () => chooseView("files");
$("implementation").onchange = () => {
  try {
    const path = selectImplementation(files, $("implementation").value);
    invalidate();
    openFile(path);
    tree(true);
    save();
    const message = language(path) + " service selected. Build to run it.";
    $("stats").textContent = message;
    say(message + "  " + path);
  } catch (error) {
    tree();
    say(messageOf(error));
  }
};
function highlightFile(reveal = false) {
  for (const b of $("tree").querySelectorAll("button")) {
    const selected = dependency
      ? b.dataset.account === dependency
      : generatedPath
        ? b.dataset.generated === generatedPath
        : b.dataset.path === active;
    b.classList.toggle("active", selected);
    if (selected) b.setAttribute("aria-current", "true");
    else b.removeAttribute("aria-current");
    if (selected && reveal) {
      for (
        let p = b.parentElement;
        p instanceof HTMLDetailsElement;
        p = p.parentElement
      )
        p.open = true;
      b.scrollIntoView({ block: "nearest" });
    }
  }
}
let dependency:string|null,
  catalog = { index: {}, clients: {} };
const reference = $("account-api");
function closeAccountApi() {
  if (!dependency) return;
  dependency = null;
  reference.hidden = true;
  reference.replaceChildren();
  reference.parentElement!.classList.remove("show-api");
  highlightFile();
}
function dependencyPicker() {
  const parts = projectInfo(files).parts;
  const lookup = (name: string) =>
    linkedAccounts(files, parts, catalog.index).find((d) => d.name === name);
  showDependencies({
    files,
    parts,
    current: (snapshot?: Tree) => snapshot === files,
    network: bridge.network,
    ...catalog,
    inspect(name: string) {
      openApi(lookup(name) || { name, methods: [], sources: [] });
    },
    changed(path: string, name: string) {
      const row = lookup(name);
      invalidate();
      if (active === path || !row || !files.has(active) || active.startsWith("deps/")) openFile(path);
      tree();
      if (row) openApi(row);
      say(
        "Updated " + path + " · @" + name + ". Rebuild to include this change.",
      );
      save();
    },
  });
}
function openApi(row: Dependency, service?: unknown) {
  if (generatedPath) openFile(active, false);
  dependency = row.name;
  showApi({
    panel: reference,
    row,
    ...(service
      ? { index: { accounts: { [row.name]: service } }, clients: {}, own: true }
      : catalog),
    files,
    changed(path: string) {
      invalidate();
      if (active === path) {
        edit.value = text(files.get(path));
        openEditor();
      }
      tree();
      save();
      say(
        "Saved " + path + " in project source. Build to refresh the release.",
      );
    },
    open(path: string, line: number) {
      openFile(path);
      if (Number.isInteger(line) && line > 0) {
        const at = edit.value
          .split("\n")
          .slice(0, line - 1)
          .reduce((n: number, l: string) => n + l.length + 1, 0);
        edit.setSelectionRange(at, at);
        edit.scrollTop =
          Math.max(0, line - 5) * parseFloat(getComputedStyle(edit).lineHeight);
        sync();
        cursor();
      }
    },
    back: closeAccountApi,
    filename: generatedPath || active,
  });
  reference.hidden = false;
  reference.parentElement!.classList.add("show-api");
  highlightFile(true);
  pane("code");
}
function openFile(path: string, switchPane = true, generated = false, at = 0) {
  closeAccountApi();
  const data = (generated ? built?.files : files)?.get(path);
  generatedPath = generated ? path : null;
  if (!generated) active = path;
  $("filename").textContent = path || "No file";
  $("filename").title = path || "";
  $("badge").textContent = path ? language(path) : "";
  $("badge").className = "type " + ext(path || "");
  $("read-only").hidden = !generated;
  // The project auditor also handles module and C++ extensions outside
  // the default web build profile. Open those as editable project text.
  const editable = textFile(path) || (!generated && /\.(?:[cm]?[jt]sx?|cxx|cc|h|cpp|hpp|rs)$/i.test(path));
  edit.readOnly = generated || !path || !editable;
  edit.value = !path
    ? "Choose a file or create one."
    : editable
      ? text(data)
      : "Binary " +
        (generated ? "output" : "asset") +
        " · " +
        size(data?.length ?? 0);
  if (generated && !editable) {
    const header = edit.value;
    binaryDetails(path, data)
      .then((details) => {
        if (generatedPath === path && built?.files.get(path) === data) {
          edit.value = header + details;
          paint();
        }
      })
      .catch((error) => say(messageOf(error)));
  }
  $("rename").disabled = $("remove").disabled = !path || generated;
  edit.scrollTop = edit.scrollLeft = 0;
  edit.setSelectionRange(at, at);
  const ready = openEditor();
  highlightFile(true);
  if (switchPane) pane("code");
  return ready;
}
const intelligence = attachIntelliSense({
  source: edit,
  current: () => ({ files, path: generatedPath ? null : active, revision }),
  vim: () => vimEditor,
  reveal(path, offset) {
    if (path !== active) openFile(path, true, false, offset);
  },
  replace(changes, offset) {
    // The controller validates every span and the editor revision before
    // applying a single local rename. Save through the normal project path.
    for (const [path, value] of changes) files.set(path, new Uint8Array(value));
    invalidate();
    openFile(active, true, false, offset);
    schedule();
    say("Renamed symbol in " + changes.size + (changes.size === 1 ? " file." : " files."));
  },
});
const debugPanel = attachDebugger({
  current: () => ({
    files,
    key: workspace,
    path: generatedPath || dependency ? null : active,
  }),
  showCode() {
    closeAccountApi();
    pane("code");
  },
  say,
  vim: () => vimEditor,
  reveal(path: string, line: number, column = 1) {
    const content = text(files.get(path)).replace(/\r\n?/g, "\n");
    const lines = content.split("\n");
    if (!Number.isSafeInteger(line) || line < 1 || line > lines.length) return;
    const at =
      lines.slice(0, line - 1).reduce((n, l) => n + l.length + 1, 0) +
      Math.max(0, Math.min(lines[line - 1].length, column - 1));
    if (path !== active || generatedPath) openFile(path, true, false, at);
    if (vimEditor) vimEditor.reveal(at);
    else {
      edit.setSelectionRange(at, at);
      const height = parseFloat(getComputedStyle(edit).lineHeight);
      edit.scrollTop = Math.max(0, (line - 1) * height + 18 - edit.clientHeight / 3);
      edit.scrollLeft = 0;
      sync();
      showCursor(at);
    }
  },
});
const expanded = new Map();
function folder(name: string, id: string, open: boolean, depth = 0, count?: string|number) {
  const details = node("details", "");
  const key = JSON.stringify([workspace, view, id]);
  details.open = expanded.get(key) ?? open;
  details.ontoggle = () => expanded.set(key, details.open);
  const row = node("summary", "");
  row.style.setProperty("--indent", String(depth));
  row.append(node("span", name));
  if (count) row.append(node("span", count, "count"));
  details.append(row);
  return details;
}
function fileRow({ path, name, role, generated, target }: FileItem, depth = 1) {
  const b = node("button", "");
  b.dataset[generated ? "generated" : "path"] = path;
  b.title = [
    role,
    path,
    generated ? "Generated · Read only" : target ? "Selected for build" : null,
  ]
    .filter(Boolean)
    .join(" · ");
  b.append(
    node("span", language(path), "type " + ext(path)),
    node("span", name, "filename"),
  );
  if (target) b.append(node("span", "✓", "role target"));
  else if (role === "Query service" || role === "Verifier")
    b.append(node("span", role.split(" ")[0], "role"));
  b.style.setProperty("--indent", String(depth));
  b.onclick = () => openFile(path, true, generated);
  return b;
}
function tree(reveal = false) {
  debugPanel.refresh();
  const info = projectInfo(files);
  // The hosted offline panel can recommend a kit without reading project files.
  try {
    const kind = profile(files);
    document.body.dataset.projectSdk = kind === "cargo"
      ? (info.service?.language === "cpp" ? "both" : "rust")
      : kind;
  } catch {
    delete document.body.dataset.projectSdk;
  }
  $("service-picker").hidden = !info.switchable;
  if (info.switchable) $("implementation").value = info.service.language;
  $("app-view").setAttribute("aria-pressed", String(view === "app"));
  $("file-view").setAttribute("aria-pressed", String(view === "files"));
  const root = $("tree");
  root.classList.toggle("application", view === "app");
  const content = document.createDocumentFragment();
  if (view === "files") sourceTree(content);
  else {
    const groups: [string,(FileItem & Dependency)[]][] = applicationGroups(files, built?.files, info, catalog.index);
    // Keep linked accounts in sight with the services that call them.
    const rank = ([name]: [string,unknown]) =>
      name === "Services" ? 0 : name === "Dependencies" ? 1 : 2;
    for (const [name, rows] of groups.sort((a, b) => rank(a) - rank(b))) {
      const group = folder(
        name,
        name,
        name === "Services" ||
          name === "Dependencies" ||
          (name === "User Interface" && !info.switchable),
        0,
        rows.length,
      );
      if (name === "Dependencies") {
        const add = node("button", "+ Add dependency", "add-dependency");
        add.id = "add-dependency";
        add.title =
          "Browse SDK accounts and manage this project’s dependencies";
        add.onclick = dependencyPicker;
        group.append(add);
      } else if (!rows.length)
        group.append(node("div", "Build to inspect the output files.", "note"));
      for (const row of rows) {
        if (row.sources) {
          const dep = node("button", "", "account-row");
          dep.dataset.account = row.name;
          dep.style.setProperty("--indent", "1");
          dep.title = [row.reason, "Required by " + row.sources.join(", ")]
            .filter(Boolean)
            .join("\n");
          dep.append(
            node("span", "@" + row.name, "filename"),
            node("span", "API ›", "role"),
          );
          dep.onclick = () => openApi(row);
          group.append(dep);
        } else group.append(fileRow(row));
      }
      if (name === "Services")
        for (const item of builtAccounts(built?.files)) {
          const ref = node("button", "", "account-row");
          ref.dataset.account = item.name;
          ref.title =
            "Explore and document @" + item.name + " from " + item.path;
          ref.style.setProperty("--indent", "1");
          ref.append(
            node("span", "@" + item.name, "filename"),
            node("span", "API docs ›", "role"),
          );
          ref.onclick = async () => {
            try {
              const sources = info.parts
                .filter(
                  (i: {account:string;role:string}) =>
                    i.account === item.name &&
                    ["service", "verify", "query"].includes(i.role),
                )
                .map((i: {source:string}) => i.source);
              const service = await projectService(item);
              if (ref.isConnected)
                openApi({ name: item.name, methods: [], sources }, service);
            } catch (e) {
              say("Cannot read " + item.path + " · " + messageOf(e));
            }
          };
          group.append(ref);
        }
      content.append(group);
    }
  }
  root.replaceChildren(content);
  if (reveal) root.scrollTop = 0;
  highlightFile(reveal);
}
function sourceTree(root: DocumentFragment) {
  const dirs = new Map<string,DocumentFragment|HTMLElement>([["", root]]);
  const rank = (name: string) =>
    /^(src|ui)\//.test(name) ? 0 : name.includes("/") ? 1 : 2;
  for (const path of [...files.keys()].sort(
    (a, b) => rank(a) - rank(b) || a.localeCompare(b),
  )) {
    let parent = "";
    const parts = path.split("/");
    const name = parts.pop()!;
    parts.forEach((part, i) => {
      const child = parent + part + "/";
      if (!dirs.has(child)) {
        const d = folder(part, child, rank(child) === 0 && i === 0, i);
        dirs.get(parent)!.append(d);
        dirs.set(child, d);
      }
      parent = child;
    });
    dirs.get(parent)!.append(fileRow({ path, name }, parts.length));
  }
}
function change(action: string) {
  if ((!active || generatedPath) && action !== "add") return;
  try {
    let path;
    if (action === "delete") {
      if (!confirm("Remove " + active + " from this local project?")) return;
      files.delete(active);
      path = files.keys().next().value ?? "";
    } else {
      path = prompt(
        action === "add" ? "New text file" : "Rename file",
        action === "add"
          ? files.has("ui/index.html")
            ? "ui/Component.tsx"
            : "src/component.tsx"
          : active,
      );
      if (!path || path === active) return;
      safePath(path);
      if (files.has(path)) throw Error("A file with that name already exists.");
      files.set(path, action === "add" ? encode("") : files.get(active)!);
      if (action === "rename") files.delete(active);
    }
    invalidate();
    active = path;
    tree();
    openFile(path);
    save();
  } catch (e) {
    alert(messageOf(e));
  }
}
$("add").onclick = () => change("add");
$("rename").onclick = () => change("rename");
$("remove").onclick = () => change("delete");
function cancel() {
  if (runner) runner.terminate();
  runner = undefined;
  pending = false;
  ++job;
  $("deploy").disabled = !files.has("pside.json");
  $("build").disabled = false;
}
let pendingPreviewCheck:(()=>void)|null, stopSelfPreview:(()=>void)|null;
function stopCheck() {
  stopSelfPreview?.();
  stopSelfPreview = null;
  if (pendingPreviewCheck) pendingPreviewCheck();
  pendingPreviewCheck = null;
}
const testInput = (name: string) =>
  files.get("tests/" + name) ?? files.get("test/" + name);
function checkScript(frame: HTMLIFrameElement) {
  const key = crypto.randomUUID(),
    steps = decodeChecks(testInput("ui.json"));
  const finish = (ok: boolean, msg: string) => {
    stopCheck();
    $("ui-test").disabled = false;
    $("stats").textContent = "UI test · " + msg;
    $("stats").style.color = ok ? "var(--accent)" : "#ff9989";
    say("UI test  " + msg);
  };
  const listen = (e: MessageEvent) => {
    if (
      e.source !== frame.contentWindow ||
      e.data?.key !== key ||
      typeof e.data.text !== "string"
    )
      return;
    finish(e.data.ok === true, e.data.text.slice(0, 210));
  };
  const timeout = setTimeout(
    () => finish(false, "No result within 8 seconds."),
    8000,
  );
  window.addEventListener("message", listen);
  pendingPreviewCheck = () => {
    clearTimeout(timeout);
    window.removeEventListener("message", listen);
  };
  $("stats").textContent = "Running the UI test in a fresh preview…";
  $("ui-test").disabled = true;
  const source =
    "(" +
    inPreview.toString() +
    ")(" +
    JSON.stringify(steps) +
    "," +
    JSON.stringify(key) +
    ");";
  return (
    '<script src="data:text/javascript;base64,' +
    b64(encode(source)) +
    '"></script>'
  );
}
$("ui-test").onclick = () => {
  if (!built) return;
  try {
    present(built, true);
  } catch (e) {
    $("stats").textContent = messageOf(e);
    say(messageOf(e));
  }
};
const primaryScript = "tests/chain.json";
const showChain = attachChainPanel({
  current(selected: string) {
    const paths = [...files.keys()]
      .filter((name) => /^tests?\/(?:[a-zA-Z0-9_-]+\.)?chain\.json$/.test(name))
      .sort();
    const path = [
      selected,
      active,
      primaryScript,
      "test/chain.json",
      ...paths,
    ].find((name) => paths.includes(name));
    return path
      ? { project: projectName(), path, paths, script: text(files.get(path)) }
      : { project: "Tickets", script: null, paths: [] };
  },
  async editScenario(chainPath = primaryScript) {
    // Returning from a failed check should preserve the caret and Vim undo.
    if (!generatedPath && active === chainPath && files.has(chainPath)) {
      pane("code");
      return;
    }
    if (!files.has(chainPath) && workspace !== "tickets")
      await activate("tickets");
    if (
      !files.has(chainPath) &&
      chainPath === primaryScript &&
      files.has("test/chain.json")
    )
      chainPath = "test/chain.json";
    // Old local copies of Tickets predate the scenario. Add only this file
    // and preserve all the user's other edits, Git history and SDK locks.
    if (!files.has(chainPath)) {
      const scenario = await localInput("examples/tickets/" + chainPath);
      if (workspace !== "tickets")
        throw Error("Open Tickets to edit the test.");
      files.set(chainPath, scenario);
      invalidate();
      schedule();
    }
    active = chainPath;
    tree();
    openFile(chainPath);
  },
  focusScenario() {
    if (matchMedia("(pointer: fine)").matches) (vimEditor || edit).focus();
  },
  downloadBlob,
});
const reviewPreview = attachAssistant({
  snapshot: () => ({files, active, key: workspace, name: projectName(), revision, repo, history: repo?.history?.slice(0,25).map(({oid,message})=>({oid,message}))}),
  openCopy: async (name: string, copy: Tree, checked?: Build, gitRepo?: Repo) => {
    await addWorkspace(name, copy, gitRepo ? {gitRepo} : undefined);
    run(true,undefined,checked);
  }
});
attachCapture({ review: reviewPreview });
$("prompt-body").value = promptText;
$("lab").onclick = () => {
  $("lab-status").textContent = "";
  $("lab-dialog").showModal();
};
$("copy-prompt").onclick = async () => {
  const box = $("prompt-body");
  box.select();
  try {
    await navigator.clipboard.writeText(box.value);
    $("lab-status").textContent =
      "Prompt copied. Paste it into your chat and return the JSON here.";
  } catch {
    $("lab-status").textContent =
      "Prompt selected. Use your usual Copy command.";
  }
};
async function labProject(input: string|null) {
  const recipe = examples.find((p) => p.folder === "oneseat");
  const project = await fetchProject(recipe);
  if (input) {
    const reply = parseReply(input);
    project.set("src/main.tsx", encode(reply.main));
    project.set("src/style.css", encode(reply.css));
    // A reference screenshot is never evidence for a newly generated UI.
    project.delete("release/appstore/img/screenshot-1.jpg");
    project.delete("src/rules.mjs");
    project.set(
      "test/project.test.mjs",
      encode(
        text(project.get("test/project.test.mjs")).split(
          "import { attempt }",
        )[0],
      ),
    );
    project.set(
      "README.md",
      encode(
        "# One Seat\n\nOpen this project in PsiDE. Choose Build, then Test UI to exercise the simulated booking flow from test/ui.json. Review the listing and capture an updated screenshot before publication. No network accounts are used.\n",
      ),
    );
    project.set(
      "SCREENSHOT.md",
      encode(
        "Capture the updated app at 375 × 667 CSS pixels with 2× scale. Add the resulting JPEG as release/appstore/img/screenshot-1.jpg before publishing.\n",
      ),
    );
  }
  await addWorkspace(input ? "One Seat · draft" : "One Seat · sample", project);
  $("lab-dialog").close();
  run(true);
}
for (const id of ["try-sample", "use-reply"])
  $(id).onclick = async () => {
    try {
      const input = id === "try-sample" ? null : $("lab-response").value.trim();
      if (input === "") throw Error("Paste the JSON reply first.");
      for (const key of ["try-sample", "use-reply"] as const) $(key).disabled = true;
      await labProject(input);
    } catch (e) {
      $("lab-status").textContent = messageOf(e);
    } finally {
      for (const key of ["try-sample", "use-reply"] as const) $(key).disabled = false;
    }
  };
async function fetchProject(item: Example|undefined): Promise<Tree> {
  if (!item) throw Error("Missing the project in the local examples catalog.");
  return new Map(
    await Promise.all(
      item.files.map(async (name: string) => {
        const r = await fetch("./examples/" + item.folder + "/" + name);
        if (!r.ok) throw Error("Missing " + name);
        return [name, new Uint8Array(await r.arrayBuffer())] as const;
      }),
    ),
  );
}
function present(result: Build, test = false) {
  stopCheck();
  const profile = files.has("pside.json") && JSON.parse(text(files.get("pside.json"))).cargo;
  const native = profile === "service-v1" ||
    (profile === "funding-v1" && files.has("tests/home.json"));
  const home = native || result.account === "tickets";
  const steps = testInput(home ? "home.json" : "ui.json");
  $("ui-test").hidden = !native && !steps;
  $("ui-test").title = steps
    ? "Run this project's UI checks"
    : "Open interactive testing";
  $("ui-test").disabled = false;
  $("stats").style.color = "";
  if (!home) renderReport("data-efficiency", result.checkedService?.efficiency);
  if (home) {
    if (test) return steps ? lab.test(steps) : lab.expand();
    lab.show(result);
    return;
  }
  const frame = node("iframe", "");
  frame.setAttribute("sandbox", "allow-scripts allow-forms");
  frame.title = "App preview";
  const recipe = files.has("pside.json") && JSON.parse(text(files.get("pside.json"))).selfHost?.app;
  if (recipe) {
    const fail = (message: string) => { box("Preview unavailable", message); say("Preview  " + message); };
    $("ui-test").hidden = true;
    $("stats").textContent = "Sandbox · in-memory demo only. No Home, Vault or network access. Use sample data.";
    $("frame").replaceChildren(homeShell({frame, account:result.account, name:result.account}));
    try { stopSelfPreview = selfPreview(frame, result, recipe, b64, fail, files); }
    catch (error) { fail(messageOf(error)); }
    return;
  }
  const code = b64(result.preview ?? result.files.get("site/app.js")!),
    css = b64(result.files.get("site/app.css") || new Uint8Array());
  const raw = text(result.files.get("site/index.html"));
  const policy =
    "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src data: 'wasm-unsafe-eval'; style-src data: 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'\">";
  frame.srcdoc =
    policy +
    raw
      .replace(
        'src="./app.js"',
        'src="data:text/javascript;base64,' + code + '"',
      )
      .replace('href="./app.css"', 'href="data:text/css;base64,' + css + '"');
  if (test) frame.srcdoc += checkScript(frame);
  const icon = result.files.get("appstore/img/icon.svg");
  $("frame").replaceChildren(
    homeShell({
      frame,
      icon: icon ? "data:image/svg+xml;base64," + b64(icon) : undefined,
      account: result.account,
      name: result.name,
    }),
  );
}
function run(show = true, ready?: ()=>void, checked?: Build, options = {}) {
  if (show) debugPanel.close();
  stopCheck();
  $("ui-test").hidden = true;
  if (pending) return;
  if (generatedPath) openFile(active, false);
  const seq = ++job,
    at = revision;
  pending = true;
  $("build").disabled = $("deploy").disabled = true;
  status("Building…");
  $("log").textContent = "";
  const { service } = projectInfo(files);
  const variant = service ? " · " + language(service.source) + " service" : "";
  say("Build  " + projectName() + variant);
  const native = files.has("core/Cargo.toml");
  box(
    native ? "Building " + projectName() + variant : "Building…",
    native
      ? "Preparing the local compiler and SDK…"
      : "Preparing the app locally in a browser worker.",
  );
  const building = $("frame").querySelector(".message")!;
  if (native) {
    const progress = node("div", "", "compiling");
    progress.setAttribute("role", "status");
    const stop = node("button", "Cancel build");
    stop.onclick = () => {
      if (seq !== job || !pending) return;
      cancel();
      status("Cancelled");
      say("Build cancelled");
      box(
        "Build cancelled",
        "Your edits are saved. Choose Build to start again.",
      );
    };
    building.append(progress, stop);
  }
  const failed = (e: string) => {
    cancel();
    status("Build failed", "error");
    say(e);
    box("Build failed", "See the build output below your source.");
    pane("code");
  };
  runner ??= new Worker(new URL("./worker.mjs", import.meta.url), {
    type: "module",
  });
  runner.onerror = (e) =>
    failed(
      e.message || "Cannot load the compiler. Check that the SDK is available.",
    );
  runner.onmessage = ({ data }) => {
    if (seq !== data.seq) return;
    if (data.line) {
      if (native) building.querySelector(".compiling")!.textContent = data.line;
      return say(data.line);
    }
    pending = false;
    $("deploy").disabled = !files.has("pside.json");
    $("build").disabled = false;
    if (at !== revision) {
      status("Changed");
      box("Source changed", "Build again to update this preview.");
      return;
    }
    if (data.error) return failed(data.error);
    const r = (built = data.result);
    intelligence.built(r.files);
    tree();
    status("Passed", "ok");
    say(
      "Built  " +
        r.files.size +
        " files · " +
        size(byteCount(r.files)) +
        " · " +
        r.hash.slice(0, 12),
    );
    for (const key of ["deploy", "export", "rerun"] as const) $(key).disabled = false;
    $("stats").textContent =
      "@" +
      r.account +
      variant +
      "  ·  " +
      r.files.size +
      " files  ·  " +
      size(byteCount(r.files));
    if (r.account === "tickets")
      ticketsBuildNote(files).then((note) => {
        if (at === revision) say(note);
      });
    present(r);
    if (show) pane("preview");
    ready?.();
  };
  if(checked)runner.dispatchEvent(new MessageEvent("message",{data:{seq,result:checked}}));
  else runner.postMessage({ seq, files, ...options, runServiceChecks: !files.has("tests/home.json"), buildThreads: buildThreads() });
}
$("build").onclick = () => run();
$("rerun").onclick = () => built && present(built);
$("clear").onclick = () => {
  $("log").textContent = "";
};
async function activate(key: string, sourceFiles?: Tree, reset = false, updatedRepo?: Repo, deferBuild = false) {
  checkOwner(key);
  const turn = ++loading;
  document.querySelector<HTMLDialogElement>("dialog#dependencies")?.close();
  document.querySelector<HTMLDialogElement>(".api-writer")?.close();

  cancel();
  clearTimeout(saveJob);
  // A confirmed GitHub update already saved both files and history atomically.
  // Saving the old editor contents here would undo that update.
  if (!updatedRepo && !(await save())) {
    select.value = workspace;
    throw Error("The working files could not be saved. Download Source before reloading.");
  }
  const state = updatedRepo ? { version:fileGeneration, repo:updatedRepo } : await readProject(key);
  const item = examples.find((p) => p.folder === key);
  let data = sourceFiles || (!reset && state.files);
  const pristine = !data;
  if (!data) data = await fetchProject(item);
  const gitRepo = state.repo;
  const added =
    !gitRepo && !pristine && !sourceFiles ? await upgradeExample(item, data) : 0;
  if (turn !== loading) return;
  checkOwner(key);
  cancel();
  lab.end();
  repo = gitRepo ? normalizeRepo(gitRepo):null;
  document.querySelector<HTMLDialogElement>("dialog#dependencies")?.close();
  document.querySelector<HTMLDialogElement>(".api-writer")?.close();

  workspace = key;
  fileGeneration = state.version;
  files = data;
  generatedPath = null;
  invalidate();
  select.value = key;
  $("restore").hidden = !item;
  document.title = projectName() + " · PsiDE";
  $("saved").textContent = pristine ? "Example" : "Local copy";
  $("log").textContent = "";
  say("Opened  " + projectName() + " · " + files.size + " files");
  status("Ready");
  const { entry } = projectInfo(files);
  active = files.has(entry) ? entry : files.keys().next().value;
  tree();
  openFile(active);
  box("Ready", "Build to run a sandboxed preview.");
  const opened = revision;
  if (!updatedRepo && (reset || added)) await save();
  else savedRevision = revision;
  await refreshBranch();
  if (turn !== loading || key !== workspace) return;
  if (ownerOf(key) && ownerOf(key) !== currentOwner()) return updateAccountProjects();
  const recent = key.startsWith("user-") ? key : "examples";
  // Do not move another account's pointer when the session changes mid-save.
  const owner = currentOwner();
  await stored(lastKey(owner), recent).catch(() => {});
  if (!ownerOf(key) && currentOwner()) await stored("lastProject", recent).catch(() => {});
  if (deferBuild || updatedRepo || turn !== loading || revision !== opened) return;
  if (pristine && item?.folder === "headcount") run(false);
  if (item?.folder === "tickets") run(false);
}
$("restore").onclick = () => {
  if (confirm("Replace local changes with the original example?"))
    activate(workspace, undefined, true);
};
const openGitHub = attachGitHubOpen({
  connection: github.vault,
  folder: () => $("directory").click(),
  report: say,
  async create(name: string, copy: Tree, imported: Imported, signal: AbortSignal) {
    const owner = currentOwner();
    if (!owner) throw Error("Sign in to Home to open this GitHub project.");
    const before = currentGit();
    if (!(await save())) throw Error("Save this project's changes before opening another one.");
    await checkLocal(before, signal);
    await addWorkspace(name, copy, imported, signal, owner);
  },
});
$("open").onclick = openGitHub.show;
$("gh-open-project").onclick = () => {
  $("repository").close();
  openGitHub.show();
};
$("directory").onchange = async (e) => {
  try {
    const list = [...($("directory").files ?? [])],
      copy = new Map();
    const folder = list[0]?.webkitRelativePath.split("/")[0];
    if (!folder) return;
    for (const f of list) {
      const path = f.webkitRelativePath.slice(folder.length + 1);
      if (
        path
          .split("/")
          .some(
            (s: string) => s.startsWith(".") || s === "node_modules" || s === "target",
          )
      )
        continue;
      if (/\.(key|pem|p12|pfx)$/i.test(path))
        throw Error("Keep keys outside the source folder.");
      if (byteCount(copy) + f.size > 33554432)
        throw Error("Choose just the source project (up to 32 MB).");
      copy.set(safePath(path), new Uint8Array(await f.arrayBuffer()));
    }
    if (!copy.has("pside.json"))
      throw Error("Pick a folder containing pside.json.");
    await addWorkspace(folder, copy);
  } catch (err) {
    alert(messageOf(err));
  } finally {
    $("directory").value = "";
  }
};
async function download(data: Tree, name: string) {
  const zip = new JSZip();
  for (const k of [...data.keys()].sort())
    zip.file(safePath(k), data.get(k)!, {
      date: new Date("2000-01-01T00:00:00Z"),
      createFolders: false,
      unixPermissions: 0o100644,
    });
  downloadBlob(
    await zip.generateAsync({
      type: "blob",
      compression: "STORE",
      platform: "UNIX",
    }),
    name + ".zip",
  );
}
function downloadBlob(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const anchor = node("a", "");
  anchor.href = url;
  anchor.download = name;
  anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 30000);
}
$("save").onclick = () => download(files, projectName() + "-source");
$("export").onclick = () =>
  built && download(built.files, built.account + "-" + built.hash.slice(0, 12));
attachAudit({
  current() {
    if (!workspace) return null;
    checkOwner(workspace);
    return { key: workspace, name: projectName(), files: new Map(files) };
  },
  async jump(path: string, line: number) {
    if (!workspace) return;
    checkOwner(workspace);
    const bytes = files.get(path);
    if (!bytes || !Number.isSafeInteger(line) || line < 1) return;
    // CodeMirror and the textarea both use LF and UTF-16 offsets.
    const source = text(bytes).replace(/\r\n?/g, "\n");
    let start = 0;
    for (let n = 1; n < line; n++) {
      const end = source.indexOf("\n", start);
      if (end < 0) return;
      start = end + 1;
    }
    if (path !== active || generatedPath) {
      const ready = openFile(path, true, false, start);
      const turn = vimRevision;
      await ready;
      if (turn !== vimRevision || files.get(path) !== bytes) return;
    } else {
      closeAccountApi();
      pane("code");
      highlightFile(true);
    }
    if (vimEditor) {
      vimEditor.reveal(start);
      vimEditor.focus();
    } else {
      const end = source.indexOf("\n", start);
      edit.focus({ preventScroll: true });
      edit.setSelectionRange(start, end < 0 ? source.length : end, "backward");
      const style = getComputedStyle(edit);
      const y = (line - 1) * parseFloat(style.lineHeight) + parseFloat(style.paddingTop);
      edit.scrollTop = Math.max(0, y - edit.clientHeight / 3);
      edit.scrollLeft = 0;
      sync();
    }
    showCursor(start);
  },
});
const openTests = attachTests({
  stored,
  downloadBlob,
  current() {
    if (!workspace) return null;
    checkOwner(workspace);
    return {name: projectName(), key: workspace, files: new Map(files), artifacts: built?.files};
  },
  source: (path: string) => openFile(path),
  chain: (path: string) => showChain(path),
  preview() {
    if (built) $("ui-test").click();
    else if (!pending) run(true, () => $("ui-test").click());
  },
});
document.onkeydown = (e) => {
  if (document.querySelector("#test-center[open], #audit-center[open]")) return;
  if ((e.metaKey || e.ctrlKey) && e.shiftKey && e.key.toLowerCase()==="u" && !document.querySelector("dialog[open]")) {
    e.preventDefault();
    void openTests();
    return;
  }
  if ($("developer").open || $("dev-import").open || $("review").open || $("ai-dialog").open || $("repository").open) return;
  if (e.metaKey || e.ctrlKey) {
    if (e.key === "Enter") {
      e.preventDefault();
      run();
    }
    if (e.key === "s") {
      e.preventDefault();
      save();
    }
  }
};
window.addEventListener("pagehide", () => {
  if (saveJob) save();
});
let updateDeployment:ReturnType<typeof deployment>;
let libraryReady = false, accountLoad = 0, locking = false, accountLock:HTMLParagraphElement|undefined;
async function updateAccountProjects() {
  const owner = currentOwner();
  const turn = ++accountLoad;
  for (const o of [...select.options]) {
    if (ownerOf(o.value) && ownerOf(o.value) !== owner) o.remove();
  }
  if (ownerOf(workspace) && ownerOf(workspace) !== owner) {
    if (locking) return;
    locking = true;
    ++loading;
    cancel();
    lab.end();
    for (const modal of document.querySelectorAll<HTMLDialogElement>("dialog[open]")) modal.close();
    // Also discard open diffs, output, agent context and preview workers.
    // Keep an unsaved draft in memory if storage is full or a tab conflicts.
    document.title = "PsiDE";
    document.body.style.display = "none";
    accountLock ??= node("p", "Saving your GitHub project…");
    document.documentElement.append(accountLock);
    if (await save()) {
      // Finish the current browser event before replacing the document.
      setTimeout(() => location.reload(), 0);
      return;
    }
    accountLock.textContent = "The project could not be saved. Return to the original Home account to recover the draft.";
    locking = false;
    if (ownerOf(workspace) === currentOwner()) await updateAccountProjects();
    return;
  }
  if (!owner || locking) return;
  const entries = await stored<Record<string,string>>(listKey(owner)).catch(() => null);
  if (turn !== accountLoad || currentOwner() !== owner) return;
  const existing = new Set([...select.options].map(o => o.value));
  for (const [key, name] of Object.entries(entries || {})) {
    if (ownerOf(key) === owner && !existing.has(key)) select.add(new Option(name, key));
  }
  if (ownerOf(workspace) === owner) select.value = workspace;
  if (accountLock && ownerOf(workspace) === owner) {
    accountLock.remove();
    accountLock = undefined;
    document.body.style.removeProperty("display");
    document.title = projectName() + " · PsiDE";
  }
}
const vaultReady = github.startVault();
const bridge = await publisher({ onChange: () => updateDeployment?.() });
await vaultReady;
attachGitApp({
  current: currentGit,
  persist: persistGit,
  status: gitStatus,
  open: addWorkspace,
  reviewAction: github.reviewAction,
});
verification({
  current: () => built,
  save: downloadBlob,
  open: addWorkspace,
  network: () => bridge.network,
});
updateDeployment = deployment({
  bridge,
  b64,
  size,
  say,
  current: () => built,
  commit: (r: Build) => (repo && repo.tree === r.tree && r.sdk ? repo.head : null),
  preferred: () => stored("deployment/" + workspace).catch(() => null),
  remember: (account: string) =>
    stored("deployment/" + workspace, account).catch(() =>
      say("The deployment account could not be saved locally."),
    ),
  rebuild(ready: ()=>void, account: string) {
    if (account) {
      const changed = rebindProject(files, built, account);
      invalidate();
      if (changed.includes(active)) openFile(active, false);
      save();
    }
    run(false, ready);
  },
  editListing() {
    const path = [
      "appstore/listing.md",
      "release/appstore/listing.md",
      "appstore/profile.json",
      "release/profile.json",
    ].find((name) => files.has(name));
    if (path) openFile(path);
  },
});
const examples: Example[] = await fetch("./examples/index.json").then((r) => r.json());
for (const e of examples) select.add(new Option(e.name, e.folder));
for (const [key, name] of Object.entries(
  (await stored("names").catch(() => null)) || {},
))
  if (!ownerOf(key)) select.add(new Option(name, key));
libraryReady = true;
await updateAccountProjects();
const recent = await stored<string>(lastKey(currentOwner())).catch(() => null)
  ?? await stored<string>("lastProject").catch(() => null);
if (
  recent?.startsWith("user-") &&
  [...select.options].some((o) => o.value === recent)
)
  select.value = recent;
select.onchange = () => activate(select.value).catch((e) => say(e.message));
catalog = await apiCatalog();
const exploreOnOpen = new URLSearchParams(location.search).has("explore");
await activate(select.value, undefined, false, undefined, exploreOnOpen);
attachDeveloper({ network: () => bridge.network, open: addWorkspace });
