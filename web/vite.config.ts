import { defineConfig } from "vitest/config";

export default defineConfig({
  // Relative asset paths, so the build works under a GitHub Pages project path.
  base: "./",
  build: { target: "es2023" },
  test: {
    include: ["test/**/*.test.ts"],
    coverage: {
      provider: "v8",
      // main.ts is DOM wiring; the logic it draws with lives in the other modules.
      include: ["src/**/*.ts"],
      exclude: ["src/main.ts"],
      thresholds: { lines: 80, functions: 80, branches: 80 },
    },
  },
});
