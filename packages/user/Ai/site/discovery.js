// The provider directory belongs to this settings view. Only explicitly
// added models enter the user's catalog, and all begin private.
import {
  features,
  meetsRequirements,
  modelChoice,
  rateSummary,
} from "./model-info.js";
import { selectedModels } from "./providers.js";

export function modelBrowser(call, perform, added) {
  const $ = (id) => document.getElementById(id);
  const list = $("discovery-list");
  const search = $("discovery-search");
  const error = $("discovery-error");
  const status = $("discovery-status");
  const filters = $("discovery-filters");
  const context = $("min-context");
  const inputPrice = $("max-input-price");
  const outputPrice = $("max-output-price");
  const minInput = $("min-input-tokens");
  const minOutput = $("min-output-tokens");
  const bounds = [context, minInput, minOutput, inputPrice, outputPrice];
  const featuresList = Object.keys(features).map((key) => {
    const label = document.createElement("label");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.id = "require-" + key;
    box.value = key;
    label.append(box, features[key]);
    $("requirements").append(label);
    return box;
  });
  function resetFilters() {
    for (const field of bounds) field.value = "";
    for (const box of featuresList) box.checked = false;
    $("filter-count").textContent = "";
  }
  function bound(field) {
    return field.value === "" ? null : field.valueAsNumber;
  }
  let active;

  function count() {
    const size = selectedModels(list).length;
    const hidden = list.querySelectorAll("[hidden] input:checked").length;
    $("selection-count").textContent =
      size + " selected" + (hidden ? " · " + hidden + " hidden" : "");
    $("discovery-add").disabled = size === 0;
  }

  function filter() {
    if (!active?.models) return;
    const term = search.value.trim().toLowerCase();
    const requirements = {
      capabilities: featuresList
        .filter((box) => box.checked)
        .map((box) => box.value),
      context: bound(context),
      minInput: bound(minInput),
      minOutput: bound(minOutput),
      input: bound(inputPrice),
      output: bound(outputPrice),
    };
    const invalid = bounds.some((field) => !field.validity.valid);
    const filterCount =
      requirements.capabilities.length +
      bounds.filter((field) => field.value !== "").length;
    $("filter-count").textContent = filterCount ? " · " + filterCount : "";
    let matches = 0,
      i = 0;
    for (const row of list.children) {
      const item = active.models[i++];
      row.hidden =
        invalid ||
        !row.dataset.search.includes(term) ||
        (filterCount > 0 && !meetsRequirements(item, requirements));
      if (!row.hidden) {
        matches++;
        if (item.pricing?.longContext) {
          const summary = row.querySelector(".model-rates summary");
          const text = rateSummary(item.pricing, requirements.minInput);
          if (summary.textContent !== text) summary.textContent = text;
        }
      }
    }
    list.hidden = !matches;
    count();
    const total = active.models.length;
    const caption = total === 1 ? "1 model" : total + " models";
    status.textContent =
      (!total
        ? "The provider returned no models. Try refreshing or enter a model ID."
        : invalid
          ? "Enter positive whole tokens and nonnegative prices."
          : !matches
            ? "No matching models."
            : term || filterCount
              ? matches + " of " + caption
              : caption + " from this provider") +
      (active.truncated ? " Showing a partial list." : "") +
      (active.partialMetadata
        ? " Some local model details are unavailable."
        : "");
  }

  function render(checked) {
    const rows = document.createDocumentFragment();
    for (const item of active.models) {
      const { id, name } = item;
      const existing = active.existing.has(id);
      const row = document.createElement("label");
      row.className = "model-option";
      const box = document.createElement("input");
      box.type = "checkbox";
      box.dataset.model = box.value = id;
      box.disabled = existing;
      box.checked = !existing && checked.has(id);
      const text = document.createElement("span");
      const title = document.createElement("bdi");
      title.textContent = name || id;
      text.append(title);
      if (name && name !== id) {
        const caption = document.createElement("bdi");
        caption.className = "model-id";
        caption.textContent = id;
        text.append(caption);
      }
      row.append(box, text);
      if (existing) {
        const badge = document.createElement("small");
        badge.textContent = "Added";
        row.append(badge);
      }
      const choice = modelChoice(row, text, item);
      choice.dataset.search = [id, name].join(" ").toLowerCase();
      rows.append(choice);
    }
    list.replaceChildren(rows);
    filters.hidden = $("discovery-actions").hidden = !active.models.length;
    filter();
  }

  async function load() {
    const request = active;
    if (!request) return;
    const checked = new Set(selectedModels(list));
    error.textContent = "";
    status.textContent = "Loading models…";
    request.models = undefined;
    list.replaceChildren();
    list.hidden = filters.hidden = $("discovery-actions").hidden = true;
    $("discovery-refresh").disabled = true;
    try {
      const data = JSON.parse(
        await call("list_models", { provider: request.provider }),
      );
      // Provider, key, local endpoint or signed-in account changed.
      if (request !== active) return;
      if (data.version !== undefined && data.version !== request.version)
        throw Error("Your connection changed. Reopen the provider to refresh.");
      request.models = data.models;
      request.truncated = data.truncated;
      request.partialMetadata = data.partialMetadata;
      render(checked);
    } catch (e) {
      if (request !== active) return;
      status.textContent = "Couldn’t load models. " + e.message;
    } finally {
      if (request === active) $("discovery-refresh").disabled = false;
    }
  }

  function add(models) {
    if (!active || !models.length) return;
    if (models.some((id) => !id || /^(?:sk-|xai-|AIza)/.test(id))) {
      error.textContent = "Enter a model ID. API keys belong only in Vault.";
      return;
    }
    if (models.some((id) => active.existing.has(id))) {
      error.textContent =
        "Already in Your models. Use Reconnect there if needed.";
      return;
    }
    error.textContent = "";
    const { provider, origin, version } = active;
    const config = JSON.stringify({ provider, origin, version, models });
    perform(
      () => call("add_models", { config }),
      () => added({ provider, origin, models }),
      (e) => {
        error.textContent = e.message;
      },
    );
  }

  list.onchange = count;
  search.oninput = filter;
  filters.oninput = filter;
  $("clear-filters").onclick = () => {
    resetFilters();
    filter();
  };
  $("discovery-refresh").onclick = load;
  $("discovery-add").onclick = () => add(selectedModels(list));
  $("manual-add").onclick = () => add([$("model").value.trim()]);
  $("model").onkeydown = (e) => {
    if (e.key === "Enter" && !e.isComposing) $("manual-add").click();
  };

  return function browse(provider, connection, models) {
    $("discovery").hidden = !connection;
    const existing = new Set(
      models?.filter((m) => m.provider === provider).map((m) => m.model),
    );
    if (
      active &&
      connection &&
      provider === active.provider &&
      active.version === connection.version &&
      active.origin === connection.origin
    ) {
      const changed =
        active.existing.size !== existing.size ||
        [...existing].some((id) => !active.existing.has(id));
      active.existing = existing;
      if (changed && active.models) render(new Set(selectedModels(list)));
      return;
    }
    if (!active && !connection) return;
    active = undefined;
    resetFilters();
    filters.open = false;
    list.replaceChildren();
    $("manual").open = false;
    $("model").value =
      search.value =
      error.textContent =
      status.textContent =
        "";
    if (connection) {
      active = {
        provider,
        origin: connection.origin,
        version: connection.version,
        existing,
      };
      void load();
    }
  };
}
