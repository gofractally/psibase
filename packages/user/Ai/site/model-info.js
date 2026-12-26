// Use the same units and strict treatment of unknowns in both the picker
// and permissions. A missing price must never pass a cost filter as zero.
export const features = {
  chat: "Chat",
  tools: "Tools",
  vision: "Vision",
  structuredOutput: "Structured output",
  reasoning: "Reasoning",
};
const quantity = new Intl.NumberFormat("en-US", {
  maximumSignificantDigits: 10,
});
const knownPrice = (n) => Number.isFinite(n) && n >= 0;
const knownLimit = (n) => Number.isSafeInteger(n) && n > 0;
const price = (n) => (knownPrice(n) ? "$" + quantity.format(n) : "Unknown");
const tokens = (n) => (knownLimit(n) ? quantity.format(n) : "Unknown");

function tier(pricing, minInput) {
  const long = pricing?.longContext;
  return knownLimit(long?.minInputTokens) && minInput >= long.minInputTokens
    ? long
    : pricing;
}

export function meetsRequirements(model, requirements) {
  const { capabilities, context, input, output } = requirements;
  if (!capabilities.every((key) => model.capabilities?.[key] === true))
    return false;
  for (const [limit, min] of [
    [model.contextWindow, context],
    [model.maxInputTokens, requirements.minInput],
    [model.maxOutputTokens, requirements.minOutput],
  ]) {
    if (min != null && (!knownLimit(limit) || limit < min)) return false;
  }
  const rates = tier(model.pricing, requirements.minInput);
  for (const [key, max] of [
    ["input", input],
    ["output", output],
  ]) {
    if (max !== null && (!knownPrice(rates?.[key]) || rates[key] > max))
      return false;
  }
  return true;
}

function featureNames(item, match) {
  return Object.keys(features)
    .filter((key) => match(item.capabilities?.[key]))
    .map((key) => features[key]);
}
export function specs(item) {
  const summary = document.createElement("span");
  summary.className = "model-specs";
  const supported = featureNames(item, (v) => v === true);
  const context = knownLimit(item.contextWindow)
    ? tokens(item.contextWindow) + " context"
    : knownLimit(item.maxInputTokens)
      ? tokens(item.maxInputTokens) + " max input"
      : "Context unknown";
  summary.textContent = [context, ...supported].join(" · ");
  return summary;
}

function pair({ input, output }) {
  return price(input) + " input · " + price(output) + " output";
}
export function rateSummary(priceInfo, minInput) {
  const quote = tier(priceInfo, minInput);
  if (!knownPrice(quote.input) && !knownPrice(quote.output))
    return "Rates unknown · Details";
  return (
    (quote === priceInfo ? "Est. " : "Long context · Est. ") +
    pair(quote) +
    " / 1M tokens"
  );
}
export function rates(item) {
  const priceInfo = item.pricing ?? {};
  const { input, output } = priceInfo;
  const details = document.createElement("details");
  details.className = "model-rates";
  const summary = document.createElement("summary");
  summary.textContent = rateSummary(priceInfo);
  details.append(summary);
  // Build the full limits and source on demand for large directories.
  details.addEventListener("toggle", () => {
    if (!details.open || details.childElementCount > 1) return;
    const facts = document.createElement("dl");
    function add(key, value) {
      if (!value) return;
      const term = document.createElement("dt");
      const description = document.createElement("dd");
      term.textContent = key;
      description.textContent = value;
      facts.append(term, description);
    }
    add("Context", tokens(item.contextWindow));
    if (
      knownLimit(item.maxContextWindow) &&
      item.maxContextWindow !== item.contextWindow
    )
      add("Max context", tokens(item.maxContextWindow));
    add("Max input", tokens(item.maxInputTokens));
    add("Max output", tokens(item.maxOutputTokens));
    add("Unsupported", featureNames(item, (v) => v === false).join(", "));
    add(
      "Unconfirmed",
      featureNames(item, (v) => typeof v !== "boolean").join(", "),
    );
    add("Model data", item.metadataSource);
    add(
      "Rates",
      [priceInfo.source, priceInfo.asOf].filter(Boolean).join(" · "),
    );
    const long = priceInfo.longContext;
    if (knownLimit(long?.minInputTokens)) {
      add("Standard", pair(priceInfo));
      add(
        "Long context",
        pair(long) + " from " + tokens(long.minInputTokens) + " input tokens",
      );
    }
    add("Conditions", priceInfo.note);
    details.append(facts);
    if (knownPrice(input) || knownPrice(output)) {
      const note = document.createElement("p");
      note.textContent =
        "Estimates use standard text rates in USD per million tokens. Actual charges may vary.";
      details.append(note);
    }
  });
  return details;
}

export function modelChoice(label, text, item) {
  const option = document.createElement("div");
  option.className = "model-choice";
  text.append(specs(item));
  option.append(label, rates(item));
  return option;
}
