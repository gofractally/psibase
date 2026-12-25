// The installed SDK is the only build environment. Never select executable
// code from a project or from a publisher-supplied bundle.
export { checkSDK as checkPinned } from "./provenance.mjs";
export const toolchain = () => import("./verify.mjs");
