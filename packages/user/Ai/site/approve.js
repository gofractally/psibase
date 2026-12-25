import { clientPlugin } from "/common/common-lib.js";
const $ = (name) => document.getElementById(name);
const query = new URLSearchParams(location.search);
const id = query.get("request");
const plugin = clientPlugin();
function close(message) {
  $("decision").hidden = true;
  $("message").textContent = message;
}
let decided = false;
plugin.onState(async (state) => {
  if (state.status === "starting" || decided) return;
  if (!state.user || state.status !== "live" || !/^[0-9a-f]{32}$/.test(id))
    return close("Open the requesting app in Home and try again.");
  try {
    const { scope, connection, user, bytes } = JSON.parse(
      await plugin.call("request", { id }),
    );
    if (
      decided ||
      user !== plugin.state().user ||
      (query.has("user") && query.get("user") !== user)
    )
      return close("This request belongs to a different account.");
    const cloud = connection.provider === "openai";
    $("who").textContent = "@" + user;
    $("title").textContent =
      "Let @" + scope.app + " use " + connection.model + "?";
    $("purpose").textContent = scope.purpose;
    $("details").textContent = cloud
      ? "The app can send data to OpenAI. You may be charged for each request."
      : "The app can send data to your local model.";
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
      "Revoke this app at any time in AI. Access ends when the limit is reached, you sign out or the connection changes.";
    $("message").textContent = "";
    $("decision").hidden = false;
  } catch {
    close("This request has expired or was already answered.");
  }
});
async function decide(allow) {
  if (decided) return;
  decided = true;
  $("allow").disabled = $("decline").disabled = true;
  try {
    await plugin.call("decide", {
      id,
      calls: allow ? Number($("calls").value) : 0,
      seconds: Number($("seconds").value),
    });
    close(allow ? "Access allowed." : "Access declined.");
  } catch (e) {
    close(e.message);
  }
}
$("allow").onclick = () => decide(true);
$("decline").onclick = () => decide(false);
