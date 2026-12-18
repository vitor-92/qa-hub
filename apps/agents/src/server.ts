import { serve } from "@hono/node-server";

import { createApp } from "./http/app.ts";
import { createProviders, replayForced } from "./providers/index.ts";

const token = process.env.AGENTS_TOKEN;
if (token === undefined || token.length < 16) {
  console.error("AGENTS_TOKEN must be set to a secret of at least 16 characters");
  process.exit(1);
}

const port = Number(process.env.AGENTS_PORT ?? 4100);
const app = createApp({
  providers: createProviders(),
  token,
  allowLocalRepositories: process.env.AGENTS_ALLOW_LOCAL_REPOS === "true",
  replayOnly: replayForced(),
});
if (replayForced()) {
  console.log("QA_HUB_REPLAY=true: every run replays a recorded output; no model is called");
}

serve({ fetch: app.fetch, port, hostname: process.env.AGENTS_HOST ?? "127.0.0.1" }, (info) => {
  console.log(`QA Hub agents listening on http://${info.address}:${info.port}`);
});
