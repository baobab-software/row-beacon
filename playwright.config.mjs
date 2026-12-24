import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./tests/ui",
  testMatch: "**/*.pw.ts",
  use: {
    baseURL: "http://localhost:1421",
    viewport: { width: 1400, height: 980 },
    channel: process.env.ROWBEACON_BROWSER_CHANNEL || undefined,
  },
  webServer: {
    command: "npm run build && npm run preview -- --port 1421 --strictPort",
    url: "http://localhost:1421",
    reuseExistingServer: !process.env.CI,
  },
});
