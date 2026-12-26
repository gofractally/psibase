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

const scopeName = (repo) => repo === "*" ? "all repositories this token can access" : repo;
function normalize(value, allowUrl = false) {
  if (typeof value !== "string") return "";
  const raw = value.trim().toLowerCase();
  const match = allowUrl && /^https:\/\/github\.com\/([a-z0-9-]+\/[a-z0-9_.-]+)\/?$/.exec(raw);
  const repo = match ? match[1].replace(/\.git$/, "") : raw;
  return /^[a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?\/[a-z0-9_.-]{1,100}$/.test(repo)
    && !/\/\.{1,2}$|github_pat_|gh[pousr]_/.test(repo) ? repo : "";
}
function repoName() {
  return $("coverage").value === "all" ? "*" : normalize($("repo").value, true);
}
function form() {
  const repo = repoName(),
    write = $("scope-select").value === "write";
  const broad = repo === "*";
  $("repo-field").hidden = broad;
  $("connect").disabled = !repo || !current || current.busy;
  $("token").href =
    "https://github.com/settings/personal-access-tokens/new?name=Psibase&expires_in=7&contents=" +
    (write ? "write" : "read");
  $("contents").textContent = write ? "Read and write" : "Read-only";
  $("hint").textContent = broad
    ? "Includes repositories the token gains access to later. Each app still needs your approval."
    : repo ? "This connection is limited to " + repo + "."
    : "Enter owner/repository or a GitHub repository URL. Enter the token only in Vault.";
  $("repo-tip").textContent = broad ? "Choose All repositories or select a subset."
    : "Choose Only select repositories and select " + (repo || "your repository") + ".";
  const replacing = current?.repos.some((r) => r.repo === repo);
  $("warning").hidden = !replacing;
  $("connect").textContent = replacing ? "Replace token in Vault" : "Add token in Vault";
}
$("repo").oninput = () => {
  if (/github_pat_|gh[pousr]_/i.test($("repo").value)) {
    $("repo").value = "";
    say("Enter tokens only in Vault. This field is for a repository name or URL.");
  }
  form();
};
$("coverage").onchange = $("scope-select").onchange = form;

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
  $("review-title").textContent = action + (action === "Disconnect" ? " " : " for ") + scopeName(repo) + "?";
  $("review-detail").textContent = detail;
  $("proceed").textContent = action;
  $("proceed").className = action === "Continue to Vault" ? "primary" : "danger";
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
function browserFor(ctx, repo) {
  const all = repo === "*";
  const results = element("div", "", "catalog");
  const rows = element("ul");
  const search = element("input");
  search.type = "search";
  search.placeholder = "Filter loaded repositories";
  search.setAttribute("aria-label", search.placeholder);
  search.autocomplete = "off";
  search.oninput = () => {
    const query = search.value.trim().toLowerCase();
    for (const el of rows.children)
      if (el.dataset.repo) el.hidden = !el.dataset.repo.includes(query);
  };
  if (all) results.append(search);
  results.append(rows);
  results.hidden = true;
  let page = 1;
  async function show() {
    const reply = await call(ctx, "branches", { repo, page });
    if (reply.status !== 200) {
      say("GitHub could not list " + (all ? "repositories" : "branches") +
        ". Check the token, repository permissions and API limits.");
      return false;
    }
    const data = JSON.parse(reply.body);
    if (!Array.isArray(data) || data.length > 100) throw Error();
    const added = document.createDocumentFragment();
    for (const item of data) {
      if (all) {
        const target = normalize(item.full_name);
        if (!target) continue;
        const row = element("li");
        row.dataset.repo = target;
        const bar = element("div", "", "row");
        const name = element("span", target + (item.private === true ? " · private" : ""));
        const child = browserFor(ctx,target);
        bar.append(name, child.toggle);
        row.append(bar, child.results);
        added.append(row);
      } else {
        if (typeof item.name !== "string" || !/^[0-9a-f]{40,64}$/.test(item.commit?.sha)) continue;
        added.append(element("li",item.name.slice(0,256) + " · " +
          item.commit.sha.slice(0,10) + (item.protected ? " · protected" : "")));
      }
    }
    if (!data.length) added.append(element("li", page > 1 ? "End of list." :
      all ? "No repositories available." : "No branches yet."));
    rows.append(added);
    search.oninput();
    results.hidden = false;
    toggle.textContent = all ? "Hide repositories" : "Hide branches";
    page++;
    if (data.length === 100) {
      const more = button(ctx,all ? "More repositories" : "More branches",async () => {
        if (await show()) more.remove();
      });
      results.append(more);
    }
    return true;
  }
  const label = all ? "List repositories" : "Branches";
  const toggle = button(ctx, label, async () => {
    if (results.hidden) await show();
    else {
      results.hidden = true;
      search.value = "";
      rows.replaceChildren();
      results.querySelector(":scope > button")?.remove();
      page = 1;
      toggle.textContent = label;
    }
  });
  return {toggle,results};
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
      name = element("strong", repo === "*" ? "All accessible repositories" : repo);
    name.append(element("small", scope(write)));
    const browse = browserFor(ctx,repo);
    row.append(
      name,
      browse.toggle,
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
    card.append(row, browse.results);
    for (const { app, write, repo:allowed = repo } of grants) {
      const grant = element("div", "", "row grant");
      grant.append(
        element("span", "@" + app + " · " + scopeName(allowed) + " · " + scope(write)),
        button(ctx, "Revoke", async () => {
          await call(ctx, "revoke", { repo:allowed, app });
          await refresh(ctx);
          say("Removed this permission for @" + app + ". Other grants may still provide access.");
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
  $("question").textContent = "Allow @" + r.app + " to access " + scopeName(r.repo) + "?";
  $("permission-source").textContent = r.repo === "*"
    ? "This includes private repositories and any repositories the token gains access to later."
    : r.connection === "*" ? "This request covers only " + r.repo + ", using your existing shared token."
    : "This request covers one repository.";
  $("scope").textContent = r.write
    ? "This app can read all files and history, upload objects, create branches and push fast-forward updates. Pushing code can trigger automated workflows."
    : "This app can read all files, branches and commit history, including deleted files.";
  $("allow").disabled = !r.usable;
  $("allow").textContent = r.write
    ? "Allow fetch and push"
    : "Allow fetch only";
  $("connection").hidden = r.usable;
  $("coverage").value = r.repo === "*" ? "all" : "one";
  $("coverage").disabled = r.repo === "*" || r.connection === r.repo;
  $("repo").value = r.repo === "*" ? "" : r.repo;
  $("repo").readOnly = true;
  $("scope-select").value = r.write ? "write" : "read";
  $("scope-select").disabled = true;
  if (!r.usable)
    say("Add a token in Vault below, then review the app request.");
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
  $("coverage").disabled = $("repo").readOnly = $("scope-select").disabled = false;
  $("scope-select").value = "read";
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
    const replacing = ctx.repos.some((r) => r.repo === repo);
    if (repo === "*" && !replacing && !(await confirmChange(
      ctx, "Continue to Vault", repo,
      "Use this token for " + (write ? "fetch and push" : "fetch only") +
      " across all its repositories, including private and future ones. Each app still needs your permission."
    ))) return;
    if (
      replacing &&
      !(await confirmChange(
        ctx,
        "Replace token",
        repo,
        "Replacing this token removes all permissions granted through this connection. Review app requests again after saving the new token.",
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
    if (!ctx.pending) {
      $("repo").value = "";
      $("scope-select").value = "read";
    }
    await refresh(ctx);
    say(
      ctx.pending
        ? "Connected. Review the app request above."
        : repo === "*" ? "Token saved. Choose List repositories to check access."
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
  $("permission-source").textContent = $("hint").textContent = "";
  $("coverage").value = "all";
  $("coverage").disabled = false;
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
