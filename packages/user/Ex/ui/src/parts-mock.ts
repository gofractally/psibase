// `#parts` of the mock and of the tests (parts.ts says what they are): the mock is ONE FILE, so the landing page, the
// docs and the list of all markets are in it, and drawn at once.
export { default as Landing } from "./landing/landing";
export { default as Docs } from "./docs/docs";
export { MarketsHome } from "./components/markets";
