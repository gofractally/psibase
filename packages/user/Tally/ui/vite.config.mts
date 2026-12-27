import path from "path";
import { defineConfig } from "vite";

import {
  createPsibaseConfig,
  createSharedViteConfig,
  getSharedUIPlugins,
  verifyViteCache,
  warmList,
} from "../../../vite.shared";

const appDirectory = path.resolve(__dirname);
verifyViteCache(appDirectory);

// https://vitejs.dev/config/
export default defineConfig((config) => ({
  plugins: [
    createSharedViteConfig(),
    createPsibaseConfig(config, { appDirectory }),
    ...getSharedUIPlugins(),
    warmList({ plugins: ["tally:plugin"] }),
  ],
  build: {
    minify: true,
    sourcemap: false,
  },
}));
