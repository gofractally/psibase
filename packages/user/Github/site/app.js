import { clientPlugin, dock } from "/common/common-lib.js";
const plugin = clientPlugin();
const $ = (id) => document.getElementById(id);
const say = (message) => {
  $("message").textContent = message;
};
const element = (tag, text, cls) => {
  const el = document.createElement(tag);
  if (text) el.textContent = text;
  if (cls) el.className = cls;
  return el;
};
const scope = (write) => (write ? "Fetch and push" : "Fetch only");
const request = new URLSearchParams(location.search).get("request");
let current;

function repoName() {
  const repo = $("repo").value.trim().toLowerCase();
  return /^[a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?\/[a-z0-9_.-]{1,100}$/.test(
    repo,
  ) && !/\/\.{1,2}$|github_pat_/.test(repo)
    ? repo
    : "";
}
function form() {
  const repo = repoName(),
    write = $("scope-select").value === "write";
  $("connect").disabled = !repo || !!current?.busy;
  $("token").href =
    "https://github.com/settings/personal-access-tokens/new?name=Psibase&expires_in=7&contents=" +
    (write ? "write" : "read");
  $("contents").textContent = write ? "Read and write" : "Read-only";
  const replacing = current?.repos.some((r) => r.repo === repo);
  $("warning").hidden = !replacing;
  $("connect").textContent = replacing
    ? "Replace in Vault"
    : "Connect in Vault";
}
$("repo").oninput = $("scope-select").onchange = form;

function check(ctx) {
  const s = plugin.state();
  if (
    current !== ctx ||
    ctx.user !== s.user ||
    ctx.session !== s.session ||
    s.status !== "live"
  )
    throw Error();
}
async function call(ctx, method, args = {}) {
  check(ctx);
  const result = await plugin.callAs(ctx.user, method, args);
  check(ctx);
  return result && JSON.parse(result);
}
async function run(ctx, fn) {
  if (!ctx || ctx.busy) return;
  ctx.busy = true;
  $("content").inert = true;
  say("");
  try {
    await fn(ctx);
  } catch {
    if (ctx === current)
      say(
        "Unable to complete this request. Check your connection, Vault and the active Home account.",
      );
  } finally {
    if (current === ctx) {
      ctx.busy = false;
      $("content").inert = false;
      form();
    }
  }
}
// Home sandboxes the app without native modal permission. Keep review
// outside the inert content and bind it to the current account session.
const review = $("review");
$("cancel").onclick = () => review.close("cancel");
$("proceed").onclick = () => review.close("approve");
async function confirmChange(ctx, action, repo, detail) {
  check(ctx);
  $("review-title").textContent = action + (action === "Disconnect" ? " " : " for ") + repo + "?";
  $("review-detail").textContent = detail;
  $("proceed").textContent = action;
  review.returnValue = "";
  review.showModal();
  await new Promise((resolve) =>
    review.addEventListener("close", resolve, { once: true }),
  );
  check(ctx);
  return review.returnValue === "approve";
}
function button(ctx, label, action, cls) {
  const b = element("button", label, cls);
  b.onclick = () => run(ctx, action);
  return b;
}
async function list(ctx) {
  const { user, repos } = await call(ctx, "settings");
  if (user !== ctx.user) throw Error();
  ctx.repos = repos;
  $("list").replaceChildren();
  $("count").textContent = repos.length;
  $("empty").hidden = !!repos.length;
  for (const saved of repos) {
    const { repo, write, grants } = saved;
    const card = element("article"),
      row = element("div", "", "row"),
      name = element("strong", repo);
    name.append(element("small", scope(write)));
    const branches = element("ul");
    branches.hidden = true;
    let page = 1;
    async function show() {
      const reply = await call(ctx, "branches", { repo, page });
      if (reply.status !== 200) {
        say(
          "GitHub could not list these branches. Check the repository, token and API limits.",
        );
        return;
      }
      const rows = JSON.parse(reply.body);
      branches.hidden = false;
      for (const r of rows)
        branches.append(
          element(
            "li",
            r.name +
              " · " +
              r.commit.sha.slice(0, 10) +
              (r.protected ? " · protected" : ""),
          ),
        );
      if (!rows.length)
        branches.append(
          element("li", page === 1 ? "No branches yet." : "No more branches."),
        );
      page++;
      if (rows.length === 100) {
        const more = button(ctx, "More branches", async () => {
          more.remove();
          await show();
        });
        branches.append(more);
      }
      browse.textContent = "Hide branches";
    }
    const browse = button(ctx, "Branches", async () => {
      if (branches.hidden) await show();
      else {
        branches.hidden = true;
        branches.replaceChildren();
        page = 1;
        browse.textContent = "Branches";
      }
    });
    row.append(
      name,
      browse,
      button(
        ctx,
        "Disconnect",
        async () => {
          if (
            !(await confirmChange(
              ctx,
              "Disconnect",
              repo,
              "Remove this credential from Vault on this device and revoke access for all apps. The token will stay valid on GitHub.",
            ))
          )
            return;
          await call(ctx, "disconnect", { repo });
          await refresh(ctx);
          say(
            "Repository disconnected. Revoke the token on GitHub to invalidate it everywhere.",
          );
        },
        "danger",
      ),
    );
    card.append(row, branches);
    for (const { app, write } of grants) {
      const grant = element("div", "", "row grant");
      grant.append(
        element("span", "@" + app + " · " + scope(write)),
        button(ctx, "Revoke", async () => {
          await call(ctx, "revoke", { repo, app });
          await refresh(ctx);
          say("Removed @" + app + "’s access to " + repo + ".");
        }),
      );
      card.append(grant);
    }
    $("list").append(card);
  }
}
async function refresh(ctx) {
  await list(ctx);
  if (!ctx.pending) return;
  const r = await call(ctx, "request", { id: request });
  if (r.user !== ctx.user) throw Error();
  ctx.ask = r;
  $("approval").hidden = false;
  $("question").textContent = "Allow @" + r.app + " to access " + r.repo + "?";
  $("scope").textContent = r.write
    ? "This app can read all files and history, upload objects, create branches and push fast-forward updates. Pushing code can trigger automated workflows."
    : "This app can read all files, branches and commit history, including deleted files.";
  $("allow").disabled = !r.usable;
  $("allow").textContent = r.write
    ? "Allow fetch and push"
    : "Allow fetch only";
  $("connection").hidden = r.usable;
  $("repo").value = r.repo;
  $("repo").readOnly = true;
  $("scope-select").value = r.write ? "write" : "read";
  $("scope-select").disabled = true;
  if (!r.usable)
    say("Connect this repository in Vault before granting access.");
}
async function decide(ctx, allow) {
  const app = ctx.ask.app;
  await call(ctx, "decide", { id: request, allow });
  ctx.pending = false;
  $("approval").hidden = true;
  $("back").textContent = "Return to @" + app;
  $("back").onclick = () => dock.open(app, "/");
  $("back").hidden = false;
  $("connection").hidden = false;
  $("repo").readOnly = $("scope-select").disabled = false;
  $("repo").value = "";
  await list(ctx);
  say(
    allow
      ? "Access granted. Return to @" + app + " to continue."
      : "Access declined.",
  );
}
$("allow").onclick = () => run(current, (ctx) => decide(ctx, true));
$("decline").onclick = () => run(current, (ctx) => decide(ctx, false));
$("connect").onclick = () =>
  run(current, async (ctx) => {
    const repo = repoName(),
      write = $("scope-select").value === "write";
    if (!repo) return;
    if (
      ctx.repos.some((r) => r.repo === repo) &&
      !(await confirmChange(
        ctx,
        "Replace token",
        repo,
        "Replacing this token removes every app’s access to the repository. You can grant access again after saving the new token.",
      ))
    )
      return;
    say("Enter your fine-grained token only in Vault.");
    let ticket = "",
      result;
    const until = Date.now() + 300000;
    do {
      if (ticket) await new Promise((resolve) => setTimeout(resolve, 500));
      if (Date.now() > until) throw Error();
      result = await call(ctx, "connect", { repo, write, ticket });
      ticket = result.ticket;
    } while (result.pending);
    if (!result.ready) return say("Vault setup declined.");
    if (!ctx.pending) $("repo").value = "";
    await refresh(ctx);
    say(
      ctx.pending
        ? "Connected. Review the app request above."
        : "Connected " + repo + ". Select Branches to check access.",
    );
  });
plugin.onState((state) => {
  if (
    current &&
    current.user === state.user &&
    current.session === state.session &&
    state.status === "live"
  )
    return;
  current = undefined;
  if (review.open) review.close("cancel");
  $("review-title").textContent = $("review-detail").textContent = "";
  $("content").hidden = $("back").hidden = $("approval").hidden = true;
  $("connection").hidden =
    $("scope-select").disabled =
    $("repo").readOnly =
      false;
  $("repo").value = $("question").textContent = $("scope").textContent = "";
  $("scope-select").value = "read";
  $("list").replaceChildren();
  $("user").textContent = "Home";
  if (!state.user || state.status !== "live" || state.service !== "github")
    return say("Sign in to Home to manage repository access.");
  $("user").textContent = "@" + state.user;
  current = {
    user: state.user,
    session: state.session,
    repos: [],
    pending: /^[a-f0-9]{32}$/.test(request),
  };
  $("content").hidden = false;
  run(current, refresh);
});
