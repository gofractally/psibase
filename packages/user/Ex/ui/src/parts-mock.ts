// `#parts` of the mock and of the tests (parts.ts says what they are): the mock is ONE FILE, so the landing page, the
// docs, the list of all markets and a market's page are in it, and drawn at once.
export { default as Landing } from "./landing/landing";
export { default as Docs } from "./docs/docs";
export { MarketsHome } from "./components/markets";
export { default as Trade } from "./trade";
export { NewMarket } from "./components/dialogs";
