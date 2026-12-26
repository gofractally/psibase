// Account choice is separate from publication. Always rebuild the source
// snapshot after changing its address; never edit a compiled release.
import { browserUploadIssue, serviceModules } from "./publish.mjs";
import { markdown } from "./doc-markdown.mjs";
import { byteCount } from "./files.mjs";
const decoder = new TextDecoder();
const text = (files, path) => decoder.decode(files.get(path));
const sourceManifest = (files) =>
  files.has("psibase.json") ? "psibase.json" : "release/psibase.json";
function hasServices(build) {
  return [...build.files.keys()].some((path) => path.startsWith("server/"));
}
export function addressLocked(build) {
  const app = JSON.parse(text(build.files, "psibase.json"));
  const project = JSON.parse(text(build.files, "source/pside.json"));
  return (
    hasServices(build) ||
    !!project.cargo ||
    Object.keys(app.code ?? {}).length > 0 ||
    project.components?.some((part) =>
      ["service", "query", "verify"].includes(part.role),
    ) === true
  );
}
export function rebindProject(files, build, account) {
  if (addressLocked(build))
    throw Error("This app has account-specific services.");
  if (
    !/^[a-z][a-z0-9-]{0,23}$/.test(account) ||
    account.endsWith("-") ||
    account.startsWith("x-") ||
    account.includes("--")
  )
    throw Error("Choose a primary app account.");
  const manifest = sourceManifest(files);
  const updates = [];
  function update(path, edit) {
    const raw = text(files, path);
    if (raw !== text(build.files, "source/" + path))
      throw Error("The source changed. Build again to review it.");
    const value = JSON.parse(raw);
    if (!edit(value)) return;
    const indentation = raw.match(/\n([ \t]+)"/)?.[1] ?? 0;
    const json = JSON.stringify(value, null, indentation).replaceAll(
      "\n",
      raw.includes("\r\n") ? "\r\n" : "\n",
    );
    updates.push([
      path,
      new TextEncoder().encode(json + (raw.match(/\s+$/)?.[0] ?? "")),
    ]);
  }
  update(manifest, (app) => {
    if (app.account !== build.account)
      throw Error("Check the account in " + manifest + ".");
    app.account = account;
    return true;
  });
  update("pside.json", (project) => {
    const parts =
      project.components?.filter((p) => p.account === build.account) ?? [];
    for (const part of parts) part.account = account;
    return parts.length > 0;
  });
  for (const [path, bytes] of updates) files.set(path, bytes);
  return updates.map(([path]) => path);
}

const $ = (id) => document.getElementById(id);
function el(tag, label = "", cls = "") {
  const element = document.createElement(tag);
  element.textContent = label;
  element.className = cls;
  return element;
}

export function renderListing(parent, build, b64) {
  const files = build.files;
  const profile = JSON.parse(text(files, "profile.json"));
  if (!profile || typeof profile.name !== "string" || !profile.name.trim())
    throw Error("Set an app name in profile.json before publishing.");
  parent.replaceChildren();
  parent.scrollTop = 0;
  function image(path, alt, cls) {
    const type = {
      svg: "svg+xml",
      jpg: "jpeg",
      jpeg: "jpeg",
      png: "png",
      webp: "webp",
    }[path.split(".").pop().toLowerCase()];
    const img = el("img", "", cls);
    img.alt = alt;
    img.src = "data:image/" + type + ";base64," + b64(files.get(path));
    return img;
  }
  const paths = [...files.keys()];
  const banner = paths.find((p) =>
    /^appstore\/img\/banner\.(?:svg|jpe?g|png|webp)$/i.test(p),
  );
  const icon = paths.find((p) =>
    /^appstore\/img\/icon\.(?:svg|jpe?g|png|webp)$/i.test(p),
  );
  if (banner) parent.append(image(banner, "", "store-banner"));
  const body = el("div", "", "store-content");
  const title = el("div", "", "store-app");
  if (icon) title.append(image(icon, "", "store-icon"));
  const identity = el("div");
  identity.append(
    el("h3", profile.name),
    el(
      "div",
      ["@" + build.account, profile.category].filter(Boolean).join(" · "),
      "store-category",
    ),
  );
  title.append(identity);
  body.append(title);
  if (profile.summary)
    body.append(el("p", profile.summary, "store-description"));
  const shots = paths
    .filter((p) =>
      /^appstore\/img\/screenshot-[\w.-]+\.(?:png|webp|jpe?g)$/i.test(p),
    )
    .sort((a, b) => a.localeCompare(b, "en", { numeric: true }));
  if (shots.length) {
    const rail = el("div", "", "store-shots");
    rail.tabIndex = 0;
    for (const [index, path] of shots.entries())
      rail.append(image(path, "Screenshot " + (index + 1), ""));
    body.append(rail);
  }
  markdown(body, text(files, "appstore/listing.md"));
  const terms = text(files, "terms-of-service.md");
  if (terms) {
    const details = el("details");
    details.append(el("summary", "Terms of service"));
    markdown(details, terms);
    body.append(details);
  }
  parent.append(body);
}

export function deployment({
  bridge,
  current,
  rebuild,
  preferred,
  remember,
  editListing,
  commit,
  b64,
  size,
  say,
}) {
  const dialog = $("review"),
    accounts = $("deploy-account");
  const outcome = $("outcome");
  let release,
    state,
    busy = false,
    generation = 0,
    locked = false,
    pendingRefresh = false,
    sent = false;
  const live = !!bridge.network;
  $("target").textContent = live ? bridge.network : "Local builds";
  $("release-network").textContent = live ? bridge.network : "Offline preview";
  $("check-accounts").hidden = !live;
  const notice = (value = "", error = false) => {
    outcome.textContent = value;
    outcome.className = error ? "error" : "";
  };
  function showError(error) {
    const message = /insufficient resource balance/i.test(error?.message)
      ? "The deployment account needs more fuel. Add fuel in Wallet, then return here and retry. Your live site is unchanged."
      : /over the quota/i.test(error?.message)
        ? "Increase the allowance in Files → Apps → PsiDE, then try again."
        : error?.message || String(error);
    notice(message, true);
    say(message);
  }
  function display() {
    const selected = accounts.value;
    const signedIn = state?.user;
    let unavailable;
    let modules = [];
    try {
      modules = serviceModules(release.files, release.account);
      if (state && !state.local) unavailable = browserUploadIssue(release.files);
      if (state?.siteOnly && modules.length) unavailable = "This publisher accepts site releases only.";
    } catch (error) {
      unavailable = error.message;
    }
    const mismatch = selected !== release.account;
    let message;
    for (const id of ["switch-account", "rebind", "confirm"])
      $(id).hidden = true;
    $("account-options").hidden = !state || !live || sent;
    $("manage-accounts").hidden = !state?.manage;
    $("new-account").hidden = !state?.canCreate || locked;
    $("owned-help").hidden = $("new-account").hidden;
    $("manage-accounts").textContent = state?.acting
      ? "Open Home account menu"
      : "Choose in Home";
    accounts.hidden = !accounts.options.length || !!state?.acting;
    if (sent)
      message =
        "Edit the project and choose Deploy again to publish an update.";
    else if (!live)
      message = locked
        ? "The services in this build are bound to @" +
          release.account +
          ". Open PsiDE in Home or connect a clpsi signer to install them."
        : "Live deployment needs PsiDE in Home or a connected clpsi signer. You can still review this build and save its Release ZIP from Preview.";
    else if (!state) message = "Checking available accounts…";
    else if (unavailable) message = unavailable;
    else if (state.acting)
      message =
        "You’re acting as @" +
        signedIn +
        ". The App Store requires an account with its own sign-in. Choose Return in the Home account menu, then reopen PsiDE and choose Deploy.";
    else if (locked && mismatch)
      message =
        "The services in this build are bound to @" +
        release.account +
        ". Choose that account in Home to continue.";
    else if (!selected)
      message = "Choose an account in Home to publish this app.";
    else if (selected !== signedIn) {
      message = "Switch to @" + selected + " in Home before deploying.";
      $("switch-account").hidden = false;
    } else if (mismatch) {
      message =
        "This build targets @" +
        release.account +
        ". Change the project’s account to @" +
        selected +
        " and rebuild before publishing. Your listing name stays the same.";
      $("rebind").hidden = false;
    } else {
      message =
        "The App Store will publish all files, including source, and replace any live app at @" +
        selected +
        ". " +
        (modules.length ? "This installs on-chain code and schemas for " +
          modules.map(m => "@" + m.target).join(" and ") +
          (modules.length === 2 ? ". The +1 account must belong to this app and will be created if needed to serve queries. " : ". ") : "") +
        "Check for secrets before signing.";
      $("confirm").hidden = false;
      $("confirmLabel").hidden = !state.local;
      $("match").required = !!state.local;
      $("apply").textContent = "Deploy @" + selected;
    }
    $("instruction").textContent = message;
  }
  async function refresh({ preferCurrent = false } = {}) {
    if (!dialog.open || !live || !release || sent) return;
    if (busy) {
      pendingRefresh = true;
      return;
    }
    const seq = ++generation;
    const previous = state?.user;
    const selected = accounts.value;
    try {
      const [next, preferredAccount] = await Promise.all([
        bridge.state(),
        preferred(),
      ]);
      if (seq !== generation || !dialog.open || busy) return;
      const available = [
        ...new Set([next.user, ...(next.accounts || [])].filter(Boolean)),
      ];
      const choice =
        (preferCurrent && selected === accounts.value) ||
        (state && next.user !== previous)
          ? next.user
          : [accounts.value, preferredAccount, release.account, next.user].find(
              (name) => available.includes(name),
            );
      accounts.replaceChildren(
        ...available.map(
          (name) =>
            new Option(
              "@" + name + (name === next.user ? " · Current" : ""),
              name,
            ),
        ),
      );
      if (choice && available.includes(choice)) accounts.value = choice;
      if (next.user !== previous) $("match").value = "";
      state = next;
      $("target").textContent = next.user
        ? "@" + next.user + " · App Store"
        : bridge.network;
      display();
    } catch (error) {
      if (seq !== generation || !dialog.open) return;
      state = null;
      display();
      $("instruction").textContent = "Refresh to check your accounts again.";
      showError(error);
    }
  }
  function open() {
    if (busy || dialog.open) return;
    release = current();
    if (!release) return rebuild(open);
    state = null;
    sent = false;
    pendingRefresh = false;
    accounts.replaceChildren();
    $("match").value = "";
    $("build-details").open = false;
    $("build-summary").textContent =
      "@" +
      release.account +
      " · " +
      release.files.size +
      " files · " +
      size(byteCount(release.files));
    const head = commit(release);
    $("summary").textContent =
      "SHA-256\n" +
      release.hash +
      "\n" +
      (head ? "Git\n" + head : "Includes the source snapshot");
    notice();
    locked = false;
    display();
    dialog.showModal();
    try {
      locked = addressLocked(release);
      renderListing($("listing"), release, b64);
      display();
      refresh();
    } catch (error) {
      $("listing").replaceChildren();
      $("instruction").textContent = "Fix the release metadata, then rebuild.";
      release = null;
      showError(error);
    }
  }
  function lock(value) {
    busy = value;
    for (const control of dialog.querySelectorAll("button,input,select"))
      control.disabled = value;
  }
  async function action(work) {
    if (busy || !release || sent) return;
    ++generation;
    lock(true);
    notice();
    try {
      if (current() !== release)
        throw Error("The build changed. Review it again.");
      await work();
    } catch (error) {
      showError(error);
    } finally {
      lock(false);
      if (pendingRefresh) {
        pendingRefresh = false;
        refresh({ preferCurrent: true });
      }
    }
  }
  function home(work) {
    action(async () => {
      notice("Complete the account selection in Home.");
      await work();
      pendingRefresh = true;
      notice();
    });
  }
  $("deploy").onclick = open;
  $("close").onclick = () => dialog.close();
  dialog.oncancel = (e) => {
    if (busy) e.preventDefault();
  };
  dialog.onclose = () => {
    ++generation;
    release = null;
  };
  $("edit-listing").onclick = () => {
    dialog.close();
    editListing();
  };
  $("check-accounts").onclick = () => {
    notice();
    refresh();
  };
  window.addEventListener("focus", () => {
    if (dialog.open && !busy) refresh();
  });
  $("manage-accounts").onclick = () => home(() => bridge.select());
  $("switch-account").onclick = () => home(() => bridge.select(accounts.value));
  $("new-account").onclick = () => home(() => bridge.create());
  accounts.onchange = () => {
    $("match").value = "";
    notice();
    display();
  };
  $("rebind").onclick = () => {
    if (
      busy ||
      !release ||
      current() !== release ||
      !state ||
      state.acting ||
      state.user !== accounts.value ||
      locked
    )
      return;
    try {
      const account = accounts.value;
      rebuild(open, account);
      remember(account);
      dialog.close();
    } catch (error) {
      showError(error);
    }
  };
  $("confirm").onsubmit = (e) => {
    e.preventDefault();
    if ($("confirm").hidden || !state) return;
    const r = release;
    action(async () => {
      const account = accounts.value,
        confirm = $("match").value;
      if (
        account !== r.account ||
        account !== state.user ||
        (state.local && confirm !== account)
      )
        throw Error("Confirm the exact deployment account.");
      const fresh = await bridge.state();
      if (
        fresh.user !== account ||
        fresh.acting ||
        (fresh.siteOnly && locked)
      ) {
        pendingRefresh = true;
        throw Error("The deployment account changed. Review it again.");
      }
      notice("Uploading the release to Files…");
      const result = await bridge.publish(r, {
        confirm: state.local ? confirm : account,
        progress: notice,
        current: () => current() === r && dialog.open,
      });
      sent = true;
      remember(account);
      display();
      const message =
        "Deployed @" +
        account +
        " through the App Store. " +
        (result.cid || result.folder || "");
      notice(message);
      say(message);
    });
  };
  return refresh;
}
