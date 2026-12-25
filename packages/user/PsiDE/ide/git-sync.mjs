// Remote-tracking tips are independent of editable local branches. History
// fetches never move a local branch. A GitHub ref moves only on explicit push.
import {
  ancestors,
  branchName,
  createBranch,
  importGit,
  checkout,
  workingTreeId,
} from "./git.mjs";
import { fetchHistory, pushHistory } from "./github-full.mjs";

const key = (repo, branch) => repo.toLowerCase() + "#" + branch;
const short = (oid) => oid.slice(0, 10);
function track(local, { repo, branch, head }, linked = false) {
  const tracking = new Map(local.tracking);
  tracking.set(key(repo, branch), { repo, branch, head });
  const upstreams = new Map(local.upstreams);
  if (linked) upstreams.set(local.branch, { repo, branch });
  return { ...local, tracking, upstreams, origin: local.origin || repo };
}
export function githubDestination(local) {
  return (
    local?.upstreams?.get(local.branch) ||
    (local?.origin ? { repo: local.origin, branch: local.branch } : null)
  );
}
export function fullSync({
  gh,
  run,
  local,
  credentials,
  rememberAccepted,
  guard,
  status,
  approve,
  checkLocal,
  persistGit,
  finishGit,
  dialog,
  create,
  nameBranch,
  repository,
}) {
  const remoteBranch = () => gh("publish-name").value.trim();
  function note() {
    const project = local()?.repo;
    if (!project) return;
    const prior = project.tracking?.get(key(repository(), remoteBranch()));
    gh("transfer-note").textContent = prior
      ? "Last fetched " + short(prior.head) + ". Updates must fast-forward."
      : "New branch only. Fetch its full history first to update an existing branch.";
  }
  function render() {
    const project = local()?.repo;
    gh("full-fetch").hidden =
      gh("publish").hidden =
      gh("track").hidden =
        !project;
    gh("full-open").textContent = project
      ? "Open as new project with history"
      : "Open with full history";
    gh("local-ref").textContent = project?.branch || "";
    gh("publish-name").value =
      project?.upstreams?.get(project.branch)?.branch || project?.branch || "";
    note();
  }
  gh("publish-name").oninput = note;
  gh("repo").addEventListener("input", note);
  async function get(signal, kind, branch, head) {
    const before = local();
    guard(signal);
    const prior = kind === "open" ? null : before.repo;
    let name;
    if (kind === "branch") {
      const start = await nameBranch(
        prior,
        "Start at " +
          repository() +
          " · " +
          short(head) +
          ". Fetch every ancestor, then " +
          (prior
            ? "switch to the new local branch."
            : "open a new browser project.") +
          " Nothing will be published.",
        signal,
      );
      if (!start) return;
      name = start.name;
      if (prior && (await workingTreeId(prior, before.files)) !== prior.tree)
        throw Error("Commit working edits before switching to a new branch.");
    }
    if (prior) await checkLocal(before, signal);
    const input = await credentials(signal);
    guard(signal);
    const data = await fetchHistory({
      ...input,
      branch: branch ?? input.branch,
      head,
      local: prior,
    });
    guard(signal);
    const firstName = name || data.branch;
    let next = await importGit(prior, {
      ...data,
      branch: prior ? prior.branch : firstName,
    });
    if (kind === "branch" && prior) next = createBranch(next, name, data.head);
    // A revision selected within a history is not necessarily that branch's tip.
    if (kind !== "branch") next = track(next, data, !prior);
    else if (!next.origin) next = { ...next, origin: data.repo };
    const target =
      kind === "fetch" && prior ? before.files : await checkout(next);
    if (!target.size) throw Error("That revision has no editable files.");
    await rememberAccepted(input, signal);
    guard(signal);
    const notice =
      (kind === "branch"
        ? "Created " + name + " at " + short(data.head) + ". "
        : "Fetched " + data.repo + " / " + data.branch + ". ") +
      data.commitCount +
      " commits" +
      (data.anchorCount
        ? " · " +
          data.anchorCount +
          " original commit IDs held by GitHub. Native bundle export needs the original bytes."
        : ".");
    if (!prior) {
      await create(data.repo + " · " + firstName, target, { gitRepo: next });
      if (!signal.aborted) finishGit(notice);
      return;
    }
    await persistGit(before, next, target, signal);
    if (!signal.aborted)
      finishGit(
        notice +
          (kind === "fetch"
            ? " Working files unchanged. Select the remote branch below to merge or rebase."
            : ""),
        kind === "fetch" ? data : null,
      );
  }
  gh("full-fetch").onclick = () => run((signal) => get(signal, "fetch"));
  gh("full-open").onclick = () => run((signal) => get(signal, "open"));
  gh("full-push").onclick = () =>
    run(async (signal) => {
      const before = local(),
        project = before.repo;
      await checkLocal(before, signal);
      if (!project) throw Error("Create a commit first.");
      if ((await workingTreeId(project, before.files)) !== project.tree)
        throw Error("Commit your changes before publishing.");
      const branch = branchName(remoteBranch());
      const input = await credentials(signal);
      guard(signal);
      if (!input.token)
        throw Error("Enter a fine-grained token with Contents write access.");
      if (!input.repo) throw Error("Enter the destination repository.");
      const previous =
        project.tracking?.get(key(input.repo, branch))?.head || null;
      const all = ancestors(project);
      if (previous === project.head) {
        status(
          "Already at " +
            short(previous) +
            ". Fetch to check for newer commits.",
        );
        return;
      }
      if (previous && !all.has(previous))
        throw Error(
          "This push would replace remote history. Merge the fetched branch first or publish under a new name.",
        );
      const n = all.size - (previous ? ancestors(project, previous).size : 0);
      const ok = await approve(
        signal,
        previous ? "Push full history?" : "Publish a new branch?",
        project.branch +
          " at " +
          short(project.head) +
          " → " +
          input.repo +
          " / " +
          branch +
          "\n\n" +
          n +
          (n === 1 ? " commit" : " commits") +
          " including merged history. " +
          (previous
            ? "Fast-forward from " + short(previous) + "."
            : "Create only if this branch is absent.") +
          "\n\nEarlier commits can contain deleted files, hidden files and author emails. Review them before publishing. A public repository makes this history public.",
        previous ? "Push commits" : "Publish branch",
      );
      if (!ok) return;
      const validate = async () => {
        guard(signal);
        await checkLocal(before, signal);
      };
      await validate();
      const result = await pushHistory({
        ...input,
        branch,
        head: project.head,
        previous,
        local: project,
        beforeUpdate: validate,
      });
      guard(signal);
      if (result.head !== project.head)
        throw Error(
          "Could not confirm the new branch. Fetch it before retrying.",
        );
      try {
        await rememberAccepted(input, signal);
        await persistGit(
          before,
          track(project, result, true),
          before.files,
          signal,
        );
      } catch {
        throw Error(
          "GitHub updated, but local tracking changed. Fetch the branch again.",
        );
      }
      if (!signal.aborted)
        finishGit(
          "Published " +
            project.branch +
            " to " +
            result.repo +
            " / " +
            branch +
            " at " +
            short(result.head) +
            ". " +
            all.size +
            " reachable commits.",
        );
    });
  return {
    render,
    fromRevision: (branch, head) =>
      run((signal) => get(signal, "branch", branch, head)),
    fetchBranch: (branch, head) =>
      run((signal) => get(signal, "fetch", branch, head)),
  };
}
