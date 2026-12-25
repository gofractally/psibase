// Display and configuration defaults. The client plugin independently
// determines the origin and permitted requests for each provider.
export const cloud = {
  openai: {
    name: "OpenAI",
    origin: "https://api.openai.com",
    model: "gpt-5.4-mini",
  },
  claude: {
    name: "Claude · Anthropic",
    origin: "https://api.anthropic.com",
    model: "claude-sonnet-5-6",
  },
  gemini: {
    name: "Gemini · Google",
    origin: "https://generativelanguage.googleapis.com",
    model: "gemini-3.8-flash",
  },
  grok: { name: "Grok · xAI", origin: "https://api.x.ai", model: "grok-4.7" },
};
export const providerName = (provider) =>
  cloud[provider]?.name || "Local model";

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
    list.append(label);
  }
}
export const selectedModels = (list) =>
  Array.from(list.querySelectorAll("input:checked"), (input) => input.value);
