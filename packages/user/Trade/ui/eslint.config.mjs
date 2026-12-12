import rootConfig from "../../../eslint.config.mjs";

// (dist-mock: the page built over its test double, `yarn build:mock`.)
export default [{ ignores: ["dist-mock/**"] }, ...rootConfig];
