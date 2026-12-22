import rootConfig from "../../../eslint.config.mjs";

export default [
    // (What this package's other builds leave beside `dist`: pages built for a walk, and a faults run's copies. No sources.)
    { ignores: ["mock-dist", "mock-build", "played-dist", ".tmp"] },
    ...rootConfig,
];
