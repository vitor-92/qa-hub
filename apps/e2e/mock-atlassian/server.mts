/**
 * A stand-in for an Atlassian Cloud site (Jira REST v3 and Confluence v2),
 * for the end-to-end suite and the screenshots. It answers only the calls QA
 * Hub makes, keeps everything in memory, and never talks to Atlassian.
 *
 * The API accepts its http://127.0.0.1 address only with the test-only
 * INTEGRATIONS_ALLOW_INSECURE_BASE_URL=true.
 *
 * Any Basic credentials sign in, except the API token `invalid-token`, which
 * gets 401 like a revoked token. Test hooks live under `/__mock`:
 * - `GET /__mock/health`
 * - `GET /__mock/requests?path=/rest/api/3/issue`: requests received, newest last
 * - `POST /__mock/pages/{id}/edit`: someone edits the page in Confluence
 *
 * Run with `node mock-atlassian/server.mts` (Node strips the types).
 * Port: MOCK_ATLASSIAN_PORT, default 4150.
 */
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";

const PORT = Number(process.env.MOCK_ATLASSIAN_PORT ?? 4150);
const HOST = "127.0.0.1";
const ORIGIN = `http://${HOST}:${PORT}`;
const REVOKED_TOKEN = "invalid-token";

interface Issue {
  id: string;
  key: string;
  project: string;
  summary: string;
  status: string;
  category: "new" | "indeterminate" | "done";
  issueType: string;
  assignee: string | null;
  fields: Record<string, unknown>;
}

interface Page {
  id: string;
  title: string;
  spaceId: string;
  parentId: string | null;
  version: number;
  body: string;
}

interface Recorded {
  method: string;
  path: string;
  /** JSON bodies parsed; multipart and others as their byte length. */
  body: unknown;
}

const PROJECTS = [
  { id: "10000", key: "PAY", name: "Payments" },
  { id: "10001", key: "WEB", name: "Storefront" },
];
const ISSUE_TYPES = [
  { id: "10004", name: "Bug", description: "A problem which impairs or prevents the functions of the product.", subtask: false },
  { id: "10010", name: "Test", description: "A test case.", subtask: false },
  { id: "10002", name: "Task", description: "A task that needs to be done.", subtask: false },
  { id: "10005", name: "Sub-task", description: "A small piece of work.", subtask: true },
];
const SPACES = [
  { id: "98304", key: "QA", name: "Quality Assurance" },
  { id: "98305", key: "ENG", name: "Engineering" },
];

const issues = new Map<string, Issue>();
const pages = new Map<string, Page>();
const requests: Recorded[] = [];
const nextNumber = new Map<string, number>();
let nextIssueId = 10100;
let nextPageId = 3_000_000;

function addIssue(issue: Omit<Issue, "id" | "fields">): Issue {
  const stored: Issue = { ...issue, id: String(nextIssueId++), fields: {} };
  issues.set(stored.key, stored);
  return stored;
}

addIssue({
  key: "PAY-7",
  project: "PAY",
  summary: "Coupon total rounds down on the order summary",
  status: "In Progress",
  category: "indeterminate",
  issueType: "Bug",
  assignee: "Ana Souza",
});
addIssue({
  key: "PAY-12",
  project: "PAY",
  summary: "Pix QR code expires before the countdown ends",
  status: "To Do",
  category: "new",
  issueType: "Bug",
  assignee: null,
});
addIssue({
  key: "PAY-15",
  project: "PAY",
  summary: "Order confirmation e-mail delayed under load",
  status: "Done",
  category: "done",
  issueType: "Bug",
  assignee: "Rafael Lima",
});
nextNumber.set("PAY", 100);
nextNumber.set("WEB", 1);

/** Writes a JSON response. Returns true, so handlers can `return send(...)`. */
function send(res: ServerResponse, status: number, body: unknown): true {
  const text = JSON.stringify(body);
  res.writeHead(status, { "Content-Type": "application/json", "Content-Length": Buffer.byteLength(text) });
  res.end(text);
  return true;
}

function errors(res: ServerResponse, status: number, ...messages: string[]): true {
  return send(res, status, { errorMessages: messages, errors: {} });
}

async function readBody(req: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of req) {
    chunks.push(chunk as Buffer);
  }
  return Buffer.concat(chunks);
}

/** The API token of a Basic Authorization header, or null without one. */
function tokenOf(req: IncomingMessage): string | null {
  const header = req.headers.authorization ?? "";
  if (!header.startsWith("Basic ")) {
    return null;
  }
  const decoded = Buffer.from(header.slice(6), "base64").toString("utf8");
  const colon = decoded.indexOf(":");
  return colon > 0 ? decoded.slice(colon + 1) : null;
}

function issueJson(issue: Issue) {
  return {
    id: issue.id,
    key: issue.key,
    self: `${ORIGIN}/rest/api/3/issue/${issue.id}`,
    fields: {
      summary: issue.summary,
      status: { name: issue.status, statusCategory: { key: issue.category } },
      issuetype: { name: issue.issueType },
      priority: { name: "Medium" },
      assignee: issue.assignee ? { displayName: issue.assignee } : null,
    },
  };
}

function pageJson(page: Page) {
  return {
    id: page.id,
    title: page.title,
    spaceId: page.spaceId,
    parentId: page.parentId,
    status: "current",
    version: { number: page.version },
    body: { storage: { value: page.body, representation: "storage" } },
    _links: { webui: `/spaces/QA/pages/${page.id}`, base: `${ORIGIN}/wiki` },
  };
}

/** Words of `summary ~ "..."` and keys of `key = "..."` in QA Hub's picker JQL. */
function matches(jql: string, issue: Issue): boolean {
  const project = /project = "([^"]+)"/.exec(jql)?.[1];
  if (project && issue.project !== project) {
    return false;
  }
  const key = /key = "([^"]+)"/.exec(jql)?.[1];
  if (key && issue.key === key) {
    return true;
  }
  const words = (/summary ~ "([^"]*)"/.exec(jql)?.[1] ?? "").toLowerCase().split(/\s+/).filter(Boolean);
  return words.length > 0 && words.every((word) => issue.summary.toLowerCase().includes(word));
}

async function handle(req: IncomingMessage, res: ServerResponse): Promise<true> {
  const url = new URL(req.url ?? "/", ORIGIN);
  const path = url.pathname;
  const method = req.method ?? "GET";
  const raw = await readBody(req);
  const isJson = (req.headers["content-type"] ?? "").includes("application/json");
  let body: unknown = raw.length;
  if (isJson && raw.length > 0) {
    try {
      body = JSON.parse(raw.toString("utf8"));
    } catch {
      return errors(res, 400, "Malformed JSON");
    }
  }

  // Test hooks.
  if (path === "/__mock/health") {
    return send(res, 200, { ok: true });
  }
  if (path === "/__mock/requests") {
    const prefix = url.searchParams.get("path") ?? "";
    return send(
      res,
      200,
      requests.filter((request) => request.path.startsWith(prefix)),
    );
  }
  const edit = /^\/__mock\/pages\/(\d+)\/edit$/.exec(path);
  if (edit && method === "POST") {
    const page = pages.get(edit[1] ?? "");
    if (!page) {
      return errors(res, 404, "No such page");
    }
    page.version += 1;
    page.body += "<p>Edited in Confluence.</p>";
    return send(res, 200, pageJson(page));
  }
  if (path.startsWith("/browse/") || path.startsWith("/wiki/spaces/")) {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    res.end(`<!doctype html><title>Mock Atlassian</title><p>Mock Atlassian: ${path}</p>`);
    return true;
  }

  requests.push({ method, path, body });

  const token = tokenOf(req);
  if (token === null || token === REVOKED_TOKEN) {
    return errors(res, 401, "Client must be authenticated to access this resource.");
  }

  // Jira.
  if (method === "GET" && path === "/rest/api/3/myself") {
    return send(res, 200, {
      accountId: "5b10ac8d82e05b22cc7d4ef5",
      displayName: "QA Bot",
      emailAddress: "qa-bot@example.com",
      active: true,
    });
  }
  if (method === "GET" && path === "/rest/api/3/project/search") {
    return send(res, 200, { values: PROJECTS, isLast: true, startAt: 0, total: PROJECTS.length });
  }
  const createmeta = /^\/rest\/api\/3\/issue\/createmeta\/([A-Z][A-Z0-9_]*)\/issuetypes$/.exec(path);
  if (method === "GET" && createmeta) {
    if (!PROJECTS.some((project) => project.key === createmeta[1])) {
      return errors(res, 404, "No project could be found with key.");
    }
    return send(res, 200, { issueTypes: ISSUE_TYPES, startAt: 0, total: ISSUE_TYPES.length, maxResults: 50 });
  }
  if (method === "POST" && path === "/rest/api/3/issue") {
    const fields = (body as { fields?: Record<string, unknown> }).fields ?? {};
    const projectKey = (fields.project as { key?: string } | undefined)?.key ?? "";
    if (!PROJECTS.some((project) => project.key === projectKey)) {
      return send(res, 400, { errorMessages: [], errors: { project: "valid project is required" } });
    }
    if (typeof fields.summary !== "string" || !fields.summary.trim()) {
      return send(res, 400, { errorMessages: [], errors: { summary: "You must specify a summary of the issue." } });
    }
    const number = nextNumber.get(projectKey) ?? 1;
    nextNumber.set(projectKey, number + 1);
    const typeRef = fields.issuetype as { id?: string; name?: string } | undefined;
    const type = ISSUE_TYPES.find((candidate) => candidate.id === typeRef?.id || candidate.name === typeRef?.name);
    const issue = addIssue({
      key: `${projectKey}-${number}`,
      project: projectKey,
      summary: fields.summary,
      status: "To Do",
      category: "new",
      issueType: type?.name ?? "Bug",
      assignee: null,
    });
    issue.fields = fields;
    return send(res, 201, { id: issue.id, key: issue.key, self: `${ORIGIN}/rest/api/3/issue/${issue.id}` });
  }
  const attachments = /^\/rest\/api\/3\/issue\/([A-Z][A-Z0-9_]*-\d+)\/attachments$/.exec(path);
  if (method === "POST" && attachments) {
    if (req.headers["x-atlassian-token"] !== "no-check") {
      return errors(res, 403, "XSRF check failed");
    }
    const filename = /filename="([^"]+)"/.exec(raw.toString("latin1"))?.[1] ?? "file";
    return send(res, 200, [{ id: String(20_000 + requests.length), filename, size: raw.length, mimeType: "application/octet-stream" }]);
  }
  const remoteLink = /^\/rest\/api\/3\/issue\/([A-Z][A-Z0-9_]*-\d+)\/remotelink$/.exec(path);
  if (method === "POST" && remoteLink) {
    return send(res, 201, { id: requests.length, self: `${ORIGIN}${path}/${requests.length}` });
  }
  const issuePath = /^\/rest\/api\/3\/issue\/([A-Z][A-Z0-9_]*-\d+)$/.exec(path);
  if (method === "GET" && issuePath) {
    const issue = issues.get(issuePath[1] ?? "");
    return issue ? send(res, 200, issueJson(issue)) : errors(res, 404, "Issue does not exist or you do not have permission to see it.");
  }
  if (method === "POST" && path === "/rest/api/3/search/jql") {
    const jql = (body as { jql?: string }).jql ?? "";
    const max = (body as { maxResults?: number }).maxResults ?? 50;
    const found = [...issues.values()].filter((issue) => matches(jql, issue)).slice(0, max);
    return send(res, 200, { issues: found.map(issueJson), isLast: true });
  }

  // Confluence.
  if (method === "GET" && path === "/wiki/api/v2/spaces") {
    return send(res, 200, { results: SPACES, _links: {} });
  }
  const pagePath = /^\/wiki\/api\/v2\/pages\/(\d+)$/.exec(path);
  if (method === "GET" && pagePath) {
    const page = pages.get(pagePath[1] ?? "");
    return page ? send(res, 200, pageJson(page)) : errors(res, 404, "Page not found");
  }
  if (method === "POST" && path === "/wiki/api/v2/pages") {
    const input = body as { spaceId?: string; title?: string; parentId?: string; body?: { value?: string } };
    if (!SPACES.some((space) => space.id === input.spaceId)) {
      return errors(res, 404, "Space not found");
    }
    if ([...pages.values()].some((page) => page.spaceId === input.spaceId && page.title === input.title)) {
      return errors(res, 400, "A page with this title already exists in this space.");
    }
    const page: Page = {
      id: String(nextPageId++),
      title: input.title ?? "Untitled",
      spaceId: input.spaceId ?? "",
      parentId: input.parentId ?? null,
      version: 1,
      body: input.body?.value ?? "",
    };
    pages.set(page.id, page);
    return send(res, 200, pageJson(page));
  }
  if (method === "PUT" && pagePath) {
    const page = pages.get(pagePath[1] ?? "");
    if (!page) {
      return errors(res, 404, "Page not found");
    }
    const input = body as { title?: string; body?: { value?: string }; version?: { number?: number } };
    if (input.version?.number !== page.version + 1) {
      return errors(res, 409, `Version must be incremented to ${page.version + 1}.`);
    }
    page.version += 1;
    page.title = input.title ?? page.title;
    page.body = input.body?.value ?? page.body;
    return send(res, 200, pageJson(page));
  }

  return errors(res, 404, `No mock for ${method} ${path}`);
}

const server = createServer((req, res) => {
  handle(req, res).catch((error: unknown) => {
    console.error(error);
    if (!res.headersSent) {
      errors(res, 500, "Mock failure");
    }
  });
});

server.listen(PORT, HOST, () => {
  console.log(`Mock Atlassian site on ${ORIGIN}`);
});

for (const signal of ["SIGINT", "SIGTERM"] as const) {
  process.on(signal, () => server.close(() => process.exit(0)));
}
