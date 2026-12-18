import { defineConfig } from "vite";

export default defineConfig(({ mode }) => ({
  define: {
    __MOCK_MODE__: JSON.stringify(mode === "mock"),
  },
  server: {
    port: 5173,
    strictPort: true,
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
  },
}));
