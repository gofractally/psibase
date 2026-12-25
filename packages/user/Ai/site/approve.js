import { specs, rates } from "./model-info.js";
import { clientPlugin } from "/common/common-lib.js";
import { cloud, modelOptions, selectedModels } from "./providers.js";
const $ = (name) => document.getElementById(name);
const query = new URLSearchParams(location.search);
const id = query.get("request");
const plugin = clientPlugin();
function close(message) {
  $("decision").hidden = true;
  $("message").textContent = message;
}
const choices = $("share-options");
let decided = false,
  sharing = false,
  loadedFor;
choices.onchange = () => {
  $("allow").disabled = decided || !selectedModels(choices).length;
};
plugin.onState(async (state) => {
  if (state.status === "starting" || decided) return;
  if (!state.user || state.status !== "live" || !/^[0-9a-f]{32}$/.test(id))
    return close("Open the requesting app in Home and try again.");
  if (loadedFor === state.user) return;
  loadedFor = state.user;
  try {
    const { kind, scope, connection, user, bytes, models } = JSON.parse(
      await plugin.call("request", { id }),
    );
    if (
      decided ||
      user !== plugin.state().user ||
      (query.has("user") && query.get("user") !== user)
    )
      return close("This request belongs to a different account.");
    $("who").textContent = "@" + user;
    sharing = kind === "share";
    if (sharing) {
      $("title").textContent = "Which models can @" + scope.app + " see?";
      $("details").textContent =
        "This app can see the selected models, their capabilities and prices. You’ll approve requests to use them separately.";
      $("inference").hidden = true;
      choices.hidden = false;
      modelOptions(
        choices,
        models.filter((item) => item.ready),
      );
      $("allow").textContent = "Share models";
      $("allow").disabled = true;
      $("budget").textContent = choices.childElementCount
        ? "Sharing continues across sessions on this device. Change it anytime in AI."
        : "No models are available. Decline this request and connect a model in AI first.";
      $("message").textContent = "";
      $("decision").hidden = false;
      return;
    }
    const provider = cloud[connection.provider];
    const apple =
      connection.provider === "apple" &&
      connection.origin === "on-device" &&
      connection.model === "apple-on-device";
    if (apple) {
      $("tokens").hidden = true;
      $("tokens").disabled = true;
      document.querySelector('label[for="tokens"]').hidden = true;
      $("token-note").textContent =
        "Apple Intelligence runs on this Mac. Limit calls and time. Token counts are unavailable.";
    }
    if (
      !apple &&
      connection.provider !== "local" &&
      (!provider || provider.origin !== connection.origin)
    )
      return close("Check the model connection in AI and try again.");
    $("title").textContent =
      "Let @" + scope.app + " use " + connection.model + "?";
    if (connection.capabilities || connection.pricing) {
      $("model-info").replaceChildren(specs(connection), rates(connection));
    }
    $("purpose").textContent = scope.purpose;
    $("details").textContent = apple
      ? "Text goes to the on-device model through the Psibase AI Safari extension. No cloud provider or API key is used."
      : provider
        ? `Data goes to ${provider.name} (${provider.origin}). Each call may cost money. Token limits do not cap spending.`
        : `Data goes to your local server at ${connection.origin}.`;
    $("scope").textContent =
      "The app controls the data sent. Requests may include " +
      [
        "text",
        scope.tools ? "function definitions" : "",
        scope.images ? "inline images" : "",
      ]
        .filter(Boolean)
        .join(", ") +
      ". The first request is " +
      Math.ceil(bytes / 1024) +
      " KiB.";
    $("budget").textContent =
      "Revoke anytime in AI. Signing out ends this permission. Model sharing stays in place.";
    $("message").textContent = "";
    $("decision").hidden = false;
  } catch {
    close("This request has expired or was already answered.");
  }
});
async function decide(allow) {
  if (decided) return;
  const ids = allow && sharing ? selectedModels(choices) : [];
  if (allow && (sharing ? !ids.length : !$("tokens").reportValidity())) return;
  decided = true;
  $("allow").disabled = $("decline").disabled = true;
  try {
    if (sharing) {
      await plugin.call("decide_share", {
        id,
        connections: JSON.stringify(ids),
      });
      return close(allow ? "Model list shared." : "Sharing declined.");
    }
    const args = {
      id,
      calls: allow ? Number($("calls").value) : 0,
      seconds: Number($("seconds").value),
    };
    if (allow && $("tokens").value !== "")
      await plugin.call("decide_tokens", {
        ...args,
        tokens: $("tokens").valueAsNumber,
      });
    else await plugin.call("decide", args);
    close(allow ? "Access allowed." : "Access declined.");
  } catch (e) {
    close(e.message);
  }
}
$("allow").onclick = () => decide(true);
$("decline").onclick = () => decide(false);
