import rootConfig from "../../../eslint.config.mjs";

export default [{ ignores: ["mock-dist", "e2e"] }, ...rootConfig];
