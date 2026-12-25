# syntax=docker/dockerfile:1.7
#
# Web image. Build from the repository root so the pnpm workspace is visible:
#   docker build -f apps/web/Dockerfile --build-arg API_URL=http://api:4000 .

FROM node:26-alpine AS base
ENV PNPM_HOME=/pnpm \
    PATH=/pnpm:$PATH \
    NEXT_TELEMETRY_DISABLED=1
RUN corepack enable
WORKDIR /repo

# Download every dependency in the lockfile into the pnpm store. This layer is
# rebuilt only when the lockfile changes.
FROM base AS deps
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
RUN --mount=type=cache,id=pnpm-store,target=/pnpm/store pnpm fetch

FROM deps AS build
# Workspace packages the web app depends on are copied along with it.
COPY packages/api-client packages/api-client
COPY apps/web apps/web
RUN --mount=type=cache,id=pnpm-store,target=/pnpm/store \
    pnpm install --offline --frozen-lockfile --filter "@qa-hub/web..."
# Next.js resolves the `/api` rewrite while building, so the address of the API
# is fixed in the image.
ARG API_URL=http://api:4000
ENV API_URL=$API_URL
RUN pnpm --filter @qa-hub/web build

FROM node:26-alpine AS runner
ENV NODE_ENV=production \
    NEXT_TELEMETRY_DISABLED=1 \
    HOSTNAME=0.0.0.0 \
    PORT=3100
WORKDIR /app
RUN addgroup -S -g 1001 nodejs && adduser -S -u 1001 -G nodejs nextjs
# The standalone output mirrors the workspace layout: the server lands in apps/web.
COPY --from=build --chown=nextjs:nodejs /repo/apps/web/.next/standalone ./
COPY --from=build --chown=nextjs:nodejs /repo/apps/web/.next/static ./apps/web/.next/static
USER nextjs
EXPOSE 3100
HEALTHCHECK --interval=15s --timeout=3s --start-period=10s --retries=5 \
  CMD node -e "fetch('http://127.0.0.1:3100/login').then((r) => process.exit(r.ok ? 0 : 1)).catch(() => process.exit(1))"
CMD ["node", "apps/web/server.js"]
