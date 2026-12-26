import { fetchGit, pushGit } from "./git-exchange.mjs";
import { checkout } from "./git.mjs";
const $ = (id) => document.getElementById(id);
let client;
function connection() {
  const { session, user, service } = client?.state() || {};
  if (!user || service !== "pside")
    throw Error("Sign in to Home and open Git to share a repository.");
  const check = () => {
    const state = client.state();
    if (
      state.session !== session ||
      state.user !== user ||
      state.service !== service
    )
      throw Error("Your Home session changed. Reopen Git.");
  };
  const invoke = async (method, args = {}) => {
    check();
    const result = await client.callAs(user, method, args);
    check();
    return result;
  };
  return {
    invoke,
    call: async (request) =>
      JSON.parse(
        await invoke("git_repo", { request: JSON.stringify(request) }),
      ),
  };
}
function selected() {
  const name = $("git-shared").value;
  if (!name)
    throw Error(
      "Open Git, share a repository with PsiDE and refresh the list.",
    );
  return name;
}
export async function signingOptions() {
  if (!$("git-sign")?.checked) return {};
  const repository = selected(),
    { invoke } = connection();
  if (!/<[^<>\s]+@[^<>\s]+>$/u.test($("author").value.trim()))
    throw Error(
      "Use Name <email> for signing. For GitHub, use an email associated with your account.",
    );
  const expected = await invoke("git_key");
  return {
    sign: async (payload) =>
      invoke("git_sign", { repository, expected, payload }),
  };
}
export async function attachGitApp({
  current,
  persist,
  status,
  open,
  reviewAction,
}) {
  if (
    !document.querySelector('meta[name="pside-host"][content="psibase"]') ||
    !$("git-account")
  )
    return;
  const notice = (message) => {
    $("git-access-status").hidden = !message;
    $("git-access-status").textContent = message;
  };
  let change = 0;
  const resetBranches = () => {
    $("git-shared-branch").replaceChildren();
    $("git-sign").checked = false;
    $("git-sign").disabled = $("git-send").disabled = true;
  };
  const clear = () => {
    ++change;
    $("git-shared").replaceChildren(new Option("Select a repository", ""));
    resetBranches();
    $("git-create-name").value = "";
    $("git-access").value = "create";
    notice("");
  };
  const action = (id, run, report = status) =>
    ($(id).onclick = async () => {
      $(id).disabled = true;
      try {
        await run();
      } catch (err) {
        report(err.message || "Git is unavailable.");
      } finally {
        $(id).disabled = false;
      }
    });
  try {
    const { clientPlugin, dock } = await import("./sdk/deps/common-lib.js");
    client = clientPlugin();
    client.onSession(clear);
    $("git-account").hidden = false;
    action("git-manage", () => dock.open("git", "/"));
    const showBranches = ({ refs, write }) => {
      $("git-sign").disabled = $("git-send").disabled = !write;
      $("git-shared-branch").replaceChildren(
        ...Object.keys(refs).map((b) => new Option(b, b)),
      );
      status(
        write ? "Write access · Vault will ask before signing." : "Read access",
      );
    };
    const branches = async () => {
      const revision = ++change;
      resetBranches();
      if (!$("git-shared").value) return;
      const name = selected();
      const result = await connection().call({ op: "refs", name });
      if (revision === change && $("git-shared").value === name)
        showBranches(result);
    };
    $("git-shared").onchange = () => branches().catch((e) => status(e.message));
    action("git-available", async () => {
      const revision = ++change;
      const names = await connection().call({ op: "list" });
      if (revision !== change) return;
      const before = $("git-shared").value;
      $("git-shared").replaceChildren(
        new Option("Select a repository", ""),
        ...names.map((n) => new Option(n, n)),
      );
      if (names.includes(before)) $("git-shared").value = before;
      else if (names.length === 1) $("git-shared").value = names[0];
      notice(
        !names.length
          ? "No shared repositories yet. Request access or create one after Git approves."
          : !$("git-shared").value
            ? "Choose a shared repository below."
            : "",
      );
      await branches();
    });
    action(
      "git-request",
      async () => {
        const access = $("git-access").value;
        const reply = await connection().call({
          op: "request",
          access,
          name: "",
        });
        if (!reply?.pending) throw Error("Git could not accept the request.");
        notice(
          access === "create"
            ? "Approve in Git, then return here and name your new repository."
            : "Choose a repository in Git, approve access, then return here and click Refresh.",
        );
        dock.open("git", "/");
      },
      notice,
    );
    $("git-create-form").onsubmit = async (event) => {
      event.preventDefault();
      const input = $("git-create-name");
      const name = input.value.trim();
      if (
        !/^[a-zA-Z0-9][a-zA-Z0-9._-]{0,95}$/.test(name) ||
        name.includes("..") ||
        name.endsWith(".") ||
        name.endsWith(".lock")
      ) {
        notice(
          "Use a name like my-project, starting with a letter or number. Leave out the pside/ prefix.",
        );
        input.focus();
        return;
      }
      const button = $("git-create");
      if (button.disabled) return;
      input.disabled = button.disabled = true;
      try {
        const result = await connection().call({ op: "create", name });
        if (result?.name !== "pside/" + name || !result.write || !result.refs)
          throw Error("Refresh to check which repositories Git created.");
        ++change;
        const menu = $("git-shared");
        if (!Array.from(menu.options).some((o) => o.value === result.name))
          menu.add(new Option(result.name, result.name));
        menu.value = result.name;
        resetBranches();
        showBranches(result);
        input.value = "";
        notice(
          "Created " +
            result.name +
            ". " +
            (current().repo
              ? "Click Save branch to Git to copy your commits."
              : "Make a commit, then click Save branch to Git."),
        );
      } catch (err) {
        notice(
          err.message ||
            "Request permission to create repositories in Git first.",
        );
      } finally {
        input.disabled = button.disabled = false;
      }
    };
    action("git-send", async () => {
      const local = current(),
        name = selected(),
        { call } = connection();
      if (!local.repo) throw Error("Commit your work first.");
      if (
        !(await reviewAction(
          new AbortController().signal,
          "Save " + local.repo.branch + " in " + name + "?",
          "All files and earlier versions through " +
            local.repo.head.slice(0, 12) +
            " will be visible to apps with access to this repository.",
          "Save branch",
        ))
      )
        return;
      if (
        local.key !== current().key ||
        local.revision !== current().revision ||
        selected() !== name ||
        current().repo?.head !== local.repo.head
      )
        throw Error("Project changed. Review it again.");
      await pushGit(call, name, local.repo, (n) =>
        status("Sent " + n + " objects…"),
      );
      if ($("git-shared").value === name) {
        const menu = $("git-shared-branch");
        if (
          !Array.from(menu.options).some((o) => o.value === local.repo.branch)
        )
          menu.add(new Option(local.repo.branch, local.repo.branch));
        menu.value = local.repo.branch;
        notice("");
      }
      status("Saved " + local.repo.branch + " in " + name + " on this device.");
    });
    action("git-copy", async () => {
      const name = selected(),
        branch = $("git-shared-branch").value,
        local = current();
      if (!branch) throw Error("Choose a branch to open.");
      const next = await fetchGit(connection().call, name, branch, null, (n) =>
        status("Read " + n + " objects…"),
      );
      const copy = await checkout(next);
      if (!copy.has("pside.json"))
        throw Error("Choose a PsiDE project with a pside.json at its root.");
      if (local.key !== current().key || local.revision !== current().revision)
        throw Error("Workspace changed. Try opening the branch again.");
      await open(name + " · " + branch, copy, { gitRepo: next });
      $("repository").close();
    });
    action("git-receive", async () => {
      const local = current(),
        name = selected(),
        branch = $("git-shared-branch").value;
      if (!branch) throw Error("Choose a shared branch first.");
      if (!local.repo && local.files.size)
        throw Error("Commit this workspace before fetching a branch.");
      const next = await fetchGit(
        connection().call,
        name,
        branch,
        local.repo,
        (n) => status("Read " + n + " objects…"),
      );
      const copy = local.repo ? local.files : await checkout(next);
      await persist(local, next, copy, new AbortController().signal);
      status(
        "Fetched " +
          (local.repo ? "git/" + encodeURIComponent(name) + "/" : "") +
          branch +
          ". Compare, merge or switch in Branches.",
      );
    });
  } catch {
    status("Open Git from Home to use account repositories.");
  }
}
