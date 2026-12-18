import rootConfig from "../../../eslint.config.mjs";

export default [{ ignores: ["mock-dist", "mock-build", "e2e"] }, ...rootConfig];
