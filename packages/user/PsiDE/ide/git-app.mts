import type { ChangeEvent } from "react";
import type { ClientPlugin } from "@psibase/common-lib";
import type { Methods as IdeMethods } from "@psibase/pside";
import type { Methods as GitMethods } from "@psibase/git";
import type { Bytes, Repository, Tree, Sign } from "./git.mjs";
import type { Call, Refs } from "./git-exchange.mjs";

// The client plugin is the caller. These constraints keep its proxies in sync
// with the locked Git schema without introducing another channel to Home.
type Forward<Remote, Local extends Remote> = Local;
type GitAPI = {
  git_repo: Forward<GitMethods["repository"], IdeMethods["git_repo"]>;
  git_key: Forward<GitMethods["public_key"], IdeMethods["git_key"]>;
  git_sign: Forward<GitMethods["sign_commit"], IdeMethods["git_sign"]>;
};
type Method = keyof GitAPI;
type Params<K extends Method> = keyof GitAPI[K]["args"] extends never
  ? [args?: GitAPI[K]["args"]] : [args: GitAPI[K]["args"]];
interface Project {
  key: string;
  revision: number;
  files: Tree;
  repo?: Repository | null;
}
type Reporter = (message: string) => void;
interface Controls {
  current(): Project;
  persist(local: Project, repo: Repository, files: Tree, signal: AbortSignal): Promise<unknown>;
  status: Reporter;
  open(name: string, files: Tree, imported: {gitRepo: Repository}): Promise<unknown>;
  reviewAction(signal: AbortSignal, question: string, detail: string, label: string): Promise<boolean>;
}
type Button = "git-send" | "git-copy" | "git-receive" | "git-available" | "git-manage" |
              "git-create" | "git-request";
type Elements =
  Record<Button, HTMLButtonElement> &
  Record<"git-access" | "git-shared" | "git-shared-branch", HTMLSelectElement> &
  Record<"git-create-name" | "git-sign" | "author", HTMLInputElement> &
  {"git-create-form": HTMLFormElement; "git-access-status": HTMLElement;
   "git-account": HTMLDetailsElement; repository: HTMLDialogElement};
interface Picker {
  reset(): void;
  choose(name: string): void;
  retry(): void;
}

import { fetchGit, pushGit } from "./git-exchange.mjs";
import { checkout } from "./git.mjs";
function $<K extends keyof Elements>(id: K): Elements[K] {
  const el = document.getElementById(id);
  if (!el) throw Error("Missing Git control " + id);
  return el as Elements[K];
}
let channel: ClientPlugin<GitAPI> | undefined;
function connection() {
  const client = channel;
  if (!client) throw Error("Open Git from Home first.");
  const { session, user, service } = client.state();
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
  const invoke = async <K extends Method>(method: K, ...args: Params<K>) => {
    check();
    const result = await client.callAs(user, method, ...args);
    check();
    return result;
  };
  const call: Call = async request => JSON.parse(
    await invoke("git_repo", { request: JSON.stringify(request) }),
  );
  return {invoke, call};
}
function selected() {
  const name = $("git-shared").value;
  if (!name) throw Error("Open Git and share a repository with PsiDE.");
  return name;
}
export async function signingOptions(): Promise<{sign?: Sign}> {
  if (!$("git-sign")?.checked) return {};
  const repository = selected(),
    { invoke } = connection();
  if (!/<[^<>\s]+@[^<>\s]+>$/u.test($("author").value.trim()))
    throw Error(
      "Use Name <email> for signing. For GitHub, use an email associated with your account.",
    );
  const expected = await invoke("git_key");
  return {
    sign: async (payload: Bytes) =>
      invoke("git_sign", { repository, expected, payload }),
  };
}
export async function attachGitApp({
  current,
  persist,
  status,
  open,
  reviewAction,
}: Controls) {
  if (
    !document.querySelector('meta[name="pside-host"][content="psibase"]') ||
    !document.getElementById("git-account")
  )
    return;
  const notice = (message: string) => {
    $("git-access-status").hidden = !message;
    $("git-access-status").textContent = message;
  };
  let change = 0;
  let picker: Picker | undefined;
  // Keep selection and grants scoped to the active Home session.
  // The old list call is used only by installations without a live carrier.
  const resetBranches = () => {
    $("git-shared-branch").replaceChildren();
    $("git-sign").checked = false;
    $("git-sign").disabled = $("git-send").disabled = true;
  };
  const clear = () => {
    ++change;
    if (picker) picker.reset();
    else $("git-shared").replaceChildren(new Option("Select a repository", ""));
    resetBranches();
    $("git-create-name").value = "";
    $("git-access").value = "create";
    notice("");
  };
  const action = (id: Button, run: () => unknown, report = status) =>
    ($(id).onclick = async () => {
      $(id).disabled = true;
      try {
        await run();
      } catch (err) {
        report((err instanceof Error && err.message) || "Git is unavailable.");
      } finally {
        $(id).disabled = false;
      }
    });
  try {
    const { clientPlugin, dock } = await import("./sdk/deps/common-lib.js");
    const client = channel = clientPlugin<GitAPI>();
    client.onSession(clear);
    $("git-account").hidden = false;
    action("git-manage", () => dock.open("git", "/"));
    const showBranches = ({ refs, write }: Refs) => {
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
    if (typeof client.live === "function") {
      const [
        { query },
        { createElement: h, useEffect, useState, useRef },
        { createRoot },
      ] = await Promise.all([
        import("./live-query.mjs"),
        import("./sdk/deps/react.js"),
        import("./sdk/deps/react-dom-client.js"),
      ]);
      const holder = document.createElement("span");
      $("git-shared").replaceWith(holder);
      function SharedPicker() {
        const [model, update] = useState<{names: string[]; selected: string}>({ names: [], selected: "" });
        const [attempt, restart] = useState(0);
        const wanted = useRef("");
        const { names, selected } = model;
        useEffect(() => {
          let closed = false,
            stop: (() => void) | undefined,
            epoch = 0;
          const reset = () => {
            ++epoch;
            stop?.();
            stop = undefined;
            wanted.current = "";
            update({ names: [], selected: "" });
            resetBranches();
          };
          const failed = () => {
            reset();
            $("git-available").hidden = false;
            notice("Git is unavailable. Restore the connection and retry.");
          };
          const open = () => {
            reset();
            const session = client.state();
            if (!session.user || session.status !== "live") return;
            const id = epoch;
            const valid = () =>
              !closed &&
              id === epoch &&
              client.state().session === session.session &&
              client.state().user === session.user;
            try {
              stop = client.live(
                query.request({ github: false }),
                (item) => {
                  if (!valid()) return;
                  try {
                    const value = query.read(item.answer);
                    if (
                      value.kind !== "data" ||
                      value.data?.user !== session.user ||
                      value.errors.length
                    )
                      return failed();
                    const names = value.data.repositories;
                    if (!Array.isArray(names)) return failed();
                    $("git-available").hidden = true;
                    const target = wanted.current;
                    if (names.includes(target)) wanted.current = "";
                    update((before) => ({
                      names,
                      selected: names.includes(target)
                        ? target
                        : names.includes(before.selected)
                          ? before.selected
                          : names.length === 1
                            ? names[0]
                            : "",
                    }));
                  } catch {
                    failed();
                  }
                },
                () => {
                  if (valid()) failed();
                },
              );
            } catch {
              failed();
            }
          };
          picker = {
            reset,
            choose(name) {
              wanted.current = name;
              update((prev) =>
                prev.names.includes(name) ? { ...prev, selected: name } : prev,
              );
            },
            retry: () => restart((a) => a + 1),
          };
          const off = client.onState(open);
          return () => {
            closed = true;
            ++epoch;
            stop?.();
            off();
          };
        }, [attempt]);
        useEffect(() => {
          if (selected) notice("");
          branches().catch((e) => notice(e.message));
        }, [selected, names]);
        return h(
          "select",
          {
            id: "git-shared",
            "aria-label": "Account repository",
            value: selected,
            onChange: (e: ChangeEvent<HTMLSelectElement>) => {
              wanted.current = "";
              update({ names, selected: e.target.value });
            },
          },
          h(
            "option",
            { value: "" },
            names.length ? "Select a repository" : "No shared repositories",
          ),
          names.map((name) => h("option", { key: name, value: name }, name)),
        );
      }
      $("git-available").textContent = "Retry";
      $("git-available").hidden = true;
      createRoot(holder).render(h(SharedPicker));
    }
    action("git-available", async () => {
      if (picker) return picker.retry();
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
        if (access !== "create" && access !== "read" && access !== "write")
          throw Error("Choose a Git permission.");
        const reply = await connection().call({
          op: "request",
          access,
          name: "",
        });
        if (!reply?.pending) throw Error("Git could not accept the request.");
        notice(
          access === "create"
            ? "Approve in Git, then return here and name your new repository."
            : "Choose a repository and approve it in Git. It will appear here automatically.",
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
        if (picker) picker.choose(result.name);
        else if (!Array.from(menu.options).some((o) => o.value === result.name))
          menu.add(new Option(result.name, result.name));
        if (!picker) menu.value = result.name;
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
          (err instanceof Error && err.message) ||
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
      const repo = local.repo;
      if (!repo) throw Error("Commit your work first.");
      if (
        !(await reviewAction(
          new AbortController().signal,
          "Save " + repo.branch + " in " + name + "?",
          "All files and earlier versions through " +
            repo.head.slice(0, 12) +
            " will be visible to apps with access to this repository.",
          "Save branch",
        ))
      )
        return;
      if (
        local.key !== current().key ||
        local.revision !== current().revision ||
        selected() !== name ||
        current().repo?.head !== repo.head
      )
        throw Error("Project changed. Review it again.");
      await pushGit(call, name, repo, (n) =>
        status("Sent " + n + " objects…"),
      );
      if ($("git-shared").value === name) {
        const menu = $("git-shared-branch");
        if (
          !Array.from(menu.options).some((o) => o.value === repo.branch)
        )
          menu.add(new Option(repo.branch, repo.branch));
        menu.value = repo.branch;
        notice("");
      }
      status("Saved " + repo.branch + " in " + name + " on this device.");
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
