import { dock } from "/common/common-lib.js";
import { fetchHistory } from "./github-full.mjs";
import { githubOperation } from "./github-vault.mjs";
import { branchName, importGit } from "./git.mjs";
import { pushGit } from "./git-exchange.mjs";

// Attach inside the account-bound explorer. Changing the active account
// removes the dialog and makes every subsequent plugin call fail closed.
export function cloneDialog(container, call, repo, selected) {
  const dialog = document.createElement("dialog");
  dialog.className = "clone";
  dialog.setAttribute("aria-labelledby", "clone-heading");
  const node = (tag, text) => {
    const e = document.createElement(tag);
    if (text) e.textContent = text;
    return e;
  };
  const title = node("h2", "Clone to Git");
  title.id = "clone-heading";
  const branch = selected.name,
    head = selected.commit.sha;
  const about = node("p", repo + " · " + branch + " · " + head.slice(0, 10));
  const reason = node(
    "p",
    "Copy the selected branch and its reachable history to the Git app on this device. Git must allow this app to create local repositories. Nothing is pushed to GitHub.",
  );
  const label = node("label", "New repository name");
  const input = node("input");
  input.value = repo
    .replace("/", "-")
    .replace(/\.{2,}/g, "-")
    .slice(0, 96)
    .replace(/(\.lock|\.)$/, "");
  input.maxLength = 96;
  input.required = true;
  input.autocomplete = "off";
  label.append(input);
  const path = node("p");
  input.oninput = () => {
    path.textContent = "Local copy · github/" + input.value;
  };
  input.oninput();
  const message = node("div");
  message.setAttribute("role", "status");
  const actions = node("div");
  actions.className = "actions";
  const close = node("button", "Cancel"),
    submit = node("button", "Clone"),
    access = node("button", "Request access in Git");
  access.hidden = true;
  submit.className = "primary";
  actions.append(close, access, submit);
  dialog.append(title, about, reason, label, path, message, actions);
  container.append(dialog);
  const stop = new AbortController();
  let saving = false,
    local;
  const git = (q) => call("git_repo", { request: JSON.stringify(q) });
  const finish = () => {
    stop.abort();
    dialog.close();
    dialog.remove();
  };
  dialog.oncancel = (e) => {
    e.preventDefault();
    if (!saving) finish();
  };
  close.onclick = finish;
  access.onclick = async () => {
    access.disabled = true;
    try {
      const r = await git({ op: "request", access: "create", name: "" });
      if (!r.pending) throw Error();
      message.textContent =
        "Approve creation in Git. Return here and choose Clone again.";
      dock.open("git", "/");
    } catch {
      message.textContent =
        "Couldn’t send the request. Open Git in Home and check app permissions.";
    } finally {
      access.disabled = false;
    }
  };
  const credential = {
    async request({ repo: source, path, method, body, signal }) {
      signal.throwIfAborted();
      if (source !== repo || method !== "GET" || body !== undefined)
        throw Error();
      const reply = await call("browse", {
        repo,
        operation: JSON.stringify(githubOperation(path, method, body)),
      });
      signal.throwIfAborted();
      return new Response(reply.body, {
        status: reply.status,
        headers: reply.headers,
      });
    },
  };
  submit.onclick = async () => {
    const name = input.value.trim();
    if (
      !/^[a-zA-Z0-9][a-zA-Z0-9._-]{0,95}$/.test(name) ||
      /\.\.|\.lock$|\.$/.test(name)
    ) {
      message.textContent =
        "Use letters, numbers, dots, underscores or dashes. Start with a letter or number and avoid double or trailing dots and .lock.";
      return;
    }
    submit.disabled = input.disabled = true;
    access.hidden = true;
    try {
      if (!local) {
        const progress = (s) => {
          message.textContent = s;
        };
        message.textContent = "Checking branch history…";
        branchName(branch);
        const graph = await fetchHistory({
          repo,
          branch,
          head,
          credential,
          signal: stop.signal,
          progress,
        });
        if (graph.anchorCount)
          throw Error(
            "GitHub omitted some original commit bytes. Import a Git bundle to preserve the exact history.",
          );
        local = await importGit(null, graph);
        if (local.head !== head || local.branch !== branch)
          throw Error("The selected branch changed. Refresh the repository.");
      }
      stop.signal.throwIfAborted();
    } catch (e) {
      message.textContent = e.message || "Unable to verify the Git objects.";
      submit.disabled = input.disabled = false;
      return;
    }
    saving = close.disabled = true;
    message.textContent = "Creating the local repository…";
    let created;
    try {
      created = await git({ op: "create", name });
      if (
        !created.write ||
        !created.name?.endsWith("/" + name) ||
        Object.keys(created.refs).length
      )
        throw Error();
    } catch {
      access.hidden = false;
      submit.disabled = input.disabled = close.disabled = saving = false;
      message.textContent =
        "Git couldn’t create this repository. Choose an unused name or request permission to create repositories in Git.";
      return;
    }
    try {
      const result = await pushGit(git, created.name, local, (n) => {
        message.textContent = "Saving Git object " + n + "…";
      });
      if (result.refs?.[branch] !== head) throw Error();
      title.textContent = "Cloned to Git";
      message.textContent =
        created.name + " · " + branch + " · " + head.slice(0, 10);
    } catch {
      title.textContent = "Clone incomplete";
      message.textContent =
        "Check " +
        created.name +
        " in Git. Some objects may have been saved. The branch could not be confirmed.";
    }
    label.hidden = path.hidden = reason.hidden = true;
    close.disabled = saving = false;
    close.textContent = "Done";
    submit.disabled = false;
    submit.textContent = "Open Git";
    submit.onclick = () => {
      finish();
      dock.open("git", "/");
    };
  };
  dialog.showModal();
  input.focus();
}
