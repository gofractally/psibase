import { appAccount, displayFile, inspectRelease } from "./developer.mjs";
import { byteCount, safePath } from "./files.mjs";
import { commit } from "./git.mjs";
import { releaseRepository } from "./release-git.mjs";

const encode = new TextEncoder();
const utf8 = new TextDecoder("utf-8", {fatal:true});
const read = (files, path) => JSON.parse(utf8.decode(files.get(path)));

export function forkIssue(release) {
  const { source, project, account } = release;
  if (!source.size) return "No source snapshot was published for this release.";
  if (!project || !source.has("pside.json"))
    return "You can inspect these files. A local fork requires a PsiDE project manifest.";
  try {
    if (source.size > 4096 || byteCount(source) > 64 * 1024 * 1024)
      return "This snapshot exceeds the local project limit.";
    for (const path of source.keys()) {
      safePath(path);
      if (/\.(key|pem|p12|pfx)$/i.test(path)) return "This snapshot contains a key file.";
    }
    const app = read(source, source.has("psibase.json") ? "psibase.json" : "release/psibase.json");
    if (app.account !== account) return "The snapshot targets another app account.";
    if (project.components && !Array.isArray(project.components))
      return "This project uses an unsupported component manifest.";
    if (project.selfHost && (project.selfHost.format !== 1 ||
        !["git", "github", "pside"].includes(project.selfHost.app)))
      return "This project requires a different version of PsiDE.";
  } catch {
    return "This source is available for inspection but has an unsupported project layout.";
  }
  return "";
}

// Only rewrite known first-party identity checks in the corresponding recipe.
// In particular, @git and @github are *dependencies* of a forked PsiDE. Never
// rewrite those calls, SDK names, Git URLs, or any fixed companion allowlist.
function targetUI(files, role, previous, next) {
  const patch = (name, edits) => {
    const path = "ui/" + name;
    if (!files.has(path)) return;
    const text = utf8.decode(files.get(path));
    const result = edits.reduce((data, [before, after]) =>
      data.replaceAll(before, after), text);
    if (result !== text) files.set(path, encode.encode(result));
  };
  const host = [
    'hostname.startsWith("' + previous + '.")',
    'hostname.startsWith("' + next + '.")',
  ];
  const cut = (field) => [
    field + ".slice(" + (previous.length + 1) + ")",
    field + ".slice(" + (next.length + 1) + ")",
  ];
  const service = (prefix) => [prefix + '"' + previous + '"', prefix + '"' + next + '"'];
  if (role === "git") {
    for (const file of ["app.js", "install.mjs"])
      patch(file, [host, cut("home.hostname")]);
  } else if (role === "github") {
    patch("app.js", [service("state.service !== ")]);
  } else if (role === "pside") {
    patch("ai-panel.mjs", [host, cut("location.host")]);
    patch("ai-capture.mjs", [
      host,
      ['location.origin.replace("https://' + previous + '.",', 'location.origin.replace("https://' + next + '.",'],
    ]);
    patch("offline-panel.mjs", [
      host,
      ["home.hostname.replace(/^" + previous + "\\./", "home.hostname.replace(/^" + next + "\\./"],
    ]);
    patch("store-read.mjs", [service("here === host(")]);
    patch("git-app.mjs", [service("service !== ")]);
    patch("github-vault.mjs", [host, cut("origin.hostname"), service("state?.service === "),service("[page.location.origin, ")]);
  }
}

// The first commit is the untouched release. The fork changes only declared
// app accounts, never an upstream URL, SDK recipe or arbitrary source text.
export async function forkRelease(release, next) {
  const issue = forkIssue(release);
  if (issue) throw Error(issue);
  const { account, cid, source, manifest } = release;
  if (!appAccount(next) || next === account)
    throw Error("Choose a different account starting with a lowercase letter. Use up to 24 letters, numbers or hyphens.");
  const initial = manifest?.snapshot
    ? await releaseRepository(source, manifest)
    : await commit(source, null, "Import @" + account + " from the App Store\n\nRelease " + cid, "PsiDE Import");
  const files = new Map(source);
  const path = files.has("psibase.json") ? "psibase.json" : "release/psibase.json";
  const write = (path, value) => files.set(path, encode.encode(JSON.stringify(value,null,2) + "\n"));
  const app = read(files, path);
  app.account = next;
  write(path, app);
  const project = read(files, "pside.json");
  let changed = false;
  for (const part of project.components || []) {
    if (part?.account === account) { part.account = next; changed = true; }
  }
  if (changed) write("pside.json", project);
  targetUI(files, project.selfHost?.app, account, next);
  const gitRepo = await commit(files, initial, "Fork @" + account + " as @" + next + "\n\nRelease " + cid);
  return {files, gitRepo};
}

const $ = (id) => document.getElementById(id);
function node(tag, value) {
  const el = document.createElement(tag);
  el.textContent = value;
  return el;
}
export function attachDeveloper({ network, open, readRelease = inspectRelease }) {
  const dialog = $("developer"), importer = $("dev-import");
  const status = $("dev-status"), content = $("dev-content");
  const account = $("dev-account"), history = $("dev-history");
  let release, sequence = 0, busy = false;
  const section = (name) => {
    const buttons = $("dev-views").querySelectorAll("button");
    for (const button of buttons) {
      button.setAttribute("aria-pressed", String(button.dataset.view === name));
      const key = button.dataset.view;
      if (key !== "git") button.disabled = !release[key].length;
    }
    $("dev-browser").hidden = name === "git";
    $("dev-git").hidden = name !== "git";
    if (name === "git") return;
    const items = release[name];
    const list = $("dev-list");
    list.replaceChildren();
    function select(item, button) {
      list.querySelector('[aria-pressed="true"]')?.setAttribute("aria-pressed", "false");
      button.setAttribute("aria-pressed","true");
      $("dev-path").textContent = item;
      $("dev-text").classList.toggle("dev-prose", release.docs.includes(item));
      $("dev-text").textContent = displayFile(release.files.get(item), item);
      $("dev-text").scrollTop = $("dev-text").scrollLeft = 0;
    }
    for (const path of items) {
      const button = node("button", path.replace(/^source\//,""));
      button.onclick = () => select(path, button);
      list.append(button);
    }
    if (items.length) {
      const entry = name === "paths" ? items.indexOf("source/" + release.project?.entry) : -1;
      const index = Math.max(0,entry);
      select(items[index], list.children[index]);
      if (index > 0) list.children[index].scrollIntoView({block:"nearest"});
    }
  };
  const show = (data) => {
    release = data;
    const issue = forkIssue(data);
    status.textContent = issue || "@" + data.account + " · " + data.source.size + (data.source.size === 1 ? " source file · " : " source files · ") +
      data.schemas.length + (data.schemas.length === 1 ? " schema" : " schemas") + " · Rebuild with Verify to check the release.";
    $("dev-fork").disabled = !!issue;
    $("dev-cid").textContent = data.cid;
    history.replaceChildren(...data.versions.map(({version,label,origin}) =>
      new Option(label + " · " + origin + " · " + version.slice(0,14),version)));
    history.hidden = false;
    history.value = data.cid;
    const git = $("dev-git"), repo = data.repository;
    git.replaceChildren(node("h3", "Git information"));
    for (const [label, value] of [
      ["Repository", repo.url], ["Project folder", repo.path],
      ["Publisher’s commit", repo.commit], ["Release snapshot", repo.head],
    ]) {
      if (value) git.append(node("strong",label), node("code",value));
    }
    if (!repo.commit && !repo.head) git.append(node("p", "This release has no Git commit ID."));
    git.append(node("p", "Repository details come from the publisher. A local fork starts from the released files. It does not download earlier commits or connect to a remote."));
    content.hidden = false;
    section(data.paths.length ? "paths" : data.docs.length ? "docs" : data.schemas.length ? "schemas" : data.metadata.length ? "metadata" : "git");
  };
  const load = async (name, version) => {
    const id = ++sequence;
    release = undefined;
    content.hidden = true;
    history.hidden = true;
    account.value = name;
    status.textContent = "Checking the release folder…";
    try {
      const chain = network();
      if (!chain) throw Error("Open PsiDE on your network to browse the App Store.");
      const result = await readRelease(chain, name, version, (line) => {
        if (sequence === id) status.textContent = line;
      });
      if (dialog.open && id === sequence) show(result);
    } catch (error) {
      if (id === sequence) status.textContent = (version
        ? "This revision may no longer be available. Press Explore for the current release. " : "") + error.message;
    }
  };
  $("dev-form").onsubmit = (event) => { event.preventDefault(); load(account.value); };
  history.onchange = () => { if (release) load(release.account, history.value); };
  $("dev-views").onclick = (event) => {
    const name = event.target.dataset.view;
    if (release && name) section(name);
  };
  $("dev-close").onclick = () => dialog.close();
  dialog.onclose = () => { ++sequence; };
  $("explore").onclick = () => dialog.showModal();
  $("dev-verify").onclick = () => {
    const cid = release.cid;
    dialog.close();
    $("verify").click();
    $("verify-mode").value = "network";
    $("verify-mode").dispatchEvent(new Event("change"));
    $("verify-network").value = network();
    $("verify-account").value = cid;
  };
  $("dev-fork").onclick = () => {
    $("fork-error").textContent = "";
    $("fork-account").value = "";
    $("fork-source").textContent = "Create a separate project from @" + release.account + " · " + release.cid;
    importer.showModal();
  };
  importer.oncancel = (event) => { if (busy) event.preventDefault(); };
  $("fork-cancel").onclick = () => importer.close();
  $("fork-form").onsubmit = async (event) => {
    event.preventDefault();
    if (busy) return;
    busy = true;
    const next = $("fork-account").value.trim();
    $("fork-create").disabled = $("fork-cancel").disabled = $("fork-account").disabled = true;
    try {
      const { files, gitRepo } = await forkRelease(release, next);
      await open(next, files, {gitRepo});
      importer.close();
      dialog.close();
    } catch (error) {
      $("fork-error").textContent = error.message;
    } finally {
      busy = false;
      $("fork-create").disabled = $("fork-cancel").disabled = $("fork-account").disabled = false;
    }
  };
  const launch = () => {
    const query = new URLSearchParams(location.search);
    if (!query.has("explore") || importer.open) return;
    if (!dialog.open) dialog.showModal();
    load(query.get("explore"), query.get("revision") ?? undefined);
  };
  if (!network()) $("explore").hidden = true;
  window.addEventListener("popstate", launch);
  launch();
}
