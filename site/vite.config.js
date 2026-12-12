// Vite config for the landing page only. The app has its own config at the repo root;
// this one is passed with --config so the two never mix (see package.json "site" scripts).
import { fileURLToPath } from "node:url";

export default {
  root: fileURLToPath(new URL(".", import.meta.url)),
  server: { port: 5180, strictPort: true },
  preview: { port: 5181, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true },
};
