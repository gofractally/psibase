import { modelChoice } from "./model-info.js";
// Display and configuration defaults. The client plugin independently
// determines the origin and permitted requests for each provider.
export const cloud = {
  openai: {
    name: "OpenAI",
    origin: "https://api.openai.com",
  },
  claude: {
    name: "Claude · Anthropic",
    origin: "https://api.anthropic.com",
  },
  gemini: {
    name: "Gemini · Google",
    origin: "https://generativelanguage.googleapis.com",
  },
  grok: { name: "Grok · xAI", origin: "https://api.x.ai" },
};
export const providerName = (provider) =>
  provider === "apple" ? "Apple Intelligence" : cloud[provider]?.name || "Local model";

export function modelOptions(list, models, app) {
  list.replaceChildren();
  for (const item of models) {
    const label = document.createElement("label");
    label.className = "model-option";
    const check = document.createElement("input");
    check.type = "checkbox";
    check.value = item.connection;
    check.dataset.model = item.model;
    check.dataset.provider = item.provider;
    check.checked = !!app && item.apps.includes(app);
    const text = document.createElement("span");
    const name = document.createElement("bdi");
    name.textContent = item.model;
    const caption = document.createElement("span");
    caption.textContent =
      item.provider === "local" ? item.origin : providerName(item.provider);
    text.append(name, caption);
    label.append(check, text);
    list.append(modelChoice(label, text, item));
  }
}
export const selectedModels = (list) =>
  Array.from(list.querySelectorAll("input:checked"), (input) => input.value);
