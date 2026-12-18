import path from "node:path";

import type { NextConfig } from "next";
import createNextIntlPlugin from "next-intl/plugin";

const apiUrl = process.env.API_URL ?? "http://127.0.0.1:4000";

const nextConfig: NextConfig = {
  output: "standalone",
  // The app lives in a pnpm workspace: trace from the repository root so the
  // standalone bundle keeps the `apps/web` layout and its hoisted dependencies.
  outputFileTracingRoot: path.join(import.meta.dirname, "../.."),
  reactStrictMode: true,
  poweredByHeader: false,
  typedRoutes: true,
  // The default corner (bottom left) sits on top of the rail's sign-out button.
  devIndicators: { position: "bottom-right" },
  // The dev server only serves its scripts to the host it started on. Allow
  // 127.0.0.1 too, which is what the repository's .env uses (on Windows,
  // localhost costs an IPv6 fallback on every connection).
  allowedDevOrigins: ["127.0.0.1"],
  async rewrites() {
    // The browser only ever talks to this origin. `/api/*` is forwarded to the
    // Rust API, so its httpOnly session cookie is first-party and no CORS setup
    // is needed. Rewrites are resolved at build time: container images bake
    // API_URL in through a build argument.
    return [{ source: "/api/:path*", destination: `${apiUrl}/:path*` }];
  },
};

const withNextIntl = createNextIntlPlugin("./src/i18n/request.ts");

export default withNextIntl(nextConfig);
