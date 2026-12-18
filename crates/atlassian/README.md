# qa-hub-atlassian

An async Rust client for **Jira Cloud REST API v3** and **Confluence Cloud
REST API v2**, plus the converters QA Hub needs to write to them: Markdown
to ADF (Jira), Markdown to storage format (Confluence), and a bug report
builder for failed executions. The QA Hub API uses it for its Jira and
Confluence integrations.

```rust
use qa_hub_atlassian::{AtlassianClient, AtlassianSite, BugReport, bug_report_adf};
use qa_hub_atlassian::jira::{CreateIssue, IdOrName};

let site = AtlassianSite::new("https://acme.atlassian.net", "qa@acme.com", token)?;
let client = AtlassianClient::new(site)?;

let me = client.jira().myself().await?; // connection test
let bug = client.jira().create_issue(&CreateIssue {
    project_key: "QA".into(),
    issue_type: IdOrName::Name("Bug".into()),
    summary: "Checkout fails with Pix".into(),
    description: bug_report_adf(&report),
    labels: vec!["qa-hub".into()],
    priority: None,
    extra_fields: Default::default(),
}).await?;
client.jira().add_remote_link(&bug.key, execution_url, "Execution #7").await?;

let page = client.confluence().get_page("98765").await?;
let body = qa_hub_atlassian::markdown_to_storage("# Cycle report\n\n...");
client.confluence().update_page(&page.id, &page.title, &body, page.version).await?;
```

> **Verification status.** No Atlassian site was available while this crate
> was written. Every method is tested against a local
> [wiremock](https://crates.io/crates/wiremock) server that mirrors the
> request and response shapes in Atlassian's REST documentation, not
> against a live site. Expect small adjustments on first contact with a real
> one.

## What is covered

### Jira (`client.jira()`)

| Method | Endpoint |
|---|---|
| `myself()` | `GET /rest/api/3/myself`, the connection test |
| `list_projects()` | `GET /rest/api/3/project/search`, every page |
| `issue_types(project)` | `GET /rest/api/3/issue/createmeta/{project}/issuetypes`, every page |
| `create_issue(&CreateIssue)` | `POST /rest/api/3/issue`; returns id, key and browse URL |
| `get_issue(key)` | `GET /rest/api/3/issue/{key}`: summary, status and its category, type, priority, assignee, URL |
| `search_issues(jql, fields, &PageRequest)` | `POST /rest/api/3/search/jql` with `nextPageToken` (the old `/search` was removed in 2025) |
| `search_all_issues(jql, fields, limit)` | the same, page by page up to `limit` |
| `add_attachment(key, filename, bytes, content_type)` | `POST /rest/api/3/issue/{key}/attachments`, multipart, `X-Atlassian-Token: no-check` |
| `add_remote_link(key, url, title)` | `POST /rest/api/3/issue/{key}/remotelink`; the URL is the `globalId`, so relinking updates instead of duplicating |
| `add_comment(key, &Adf)` | `POST /rest/api/3/issue/{key}/comment` |
| `transitions(key)`, `transition_issue(key, id)` | `GET`/`POST /rest/api/3/issue/{key}/transitions` |

### Confluence (`client.confluence()`)

| Method | Endpoint |
|---|---|
| `list_spaces()` | `GET /wiki/api/v2/spaces`, following the cursor |
| `get_page(id)` | `GET /wiki/api/v2/pages/{id}?body-format=storage`: title, space, parent, version, storage body, URL |
| `create_page(space_id, parent_id, title, storage)` | `POST /wiki/api/v2/pages` |
| `update_page(id, title, storage, current_version)` | `PUT /wiki/api/v2/pages/{id}`, sending `current_version + 1` |
| `find_page_by_title(space_id, title)` | `GET /wiki/api/v2/pages?space-id=..&title=..` |

## Authentication

HTTP Basic with the account e-mail and an **API token**. It works on every
Atlassian Cloud plan, the free one included, and needs no app registration.
The account's own permissions apply, so use an account that can see the
projects and spaces QA Hub should reach.

To create a token:

1. Sign in at <https://id.atlassian.com/manage-profile/security/api-tokens>.
2. Choose **Create API token**, name it (for example `QA Hub`) and pick an
   expiry.
3. Copy the token; Atlassian shows it once.

`AtlassianSite::new` accepts only `https://<name>.atlassian.net` (no port,
path, query or credentials in the URL) and requires an e-mail and a
non-empty token. `AtlassianSite::with_custom_base_url` (alias `for_testing`)
skips the host check for mock servers and proxies; HTTPS is enforced only
for validated sites.

The token never leaves the `Authorization` header: `Debug` prints
`[REDACTED]`, request logs carry only method, path, status and timing, and
transport errors drop the URL (it may carry JQL).

## HTTP behaviour

- `User-Agent: qa-hub/<crate version>` and `Accept: application/json`.
- Timeouts (`ClientOptions`): 30 s per request, 10 s to connect, 120 s for
  attachment uploads.
- One retry on 429 and 503. It waits for `Retry-After` (seconds) or 1 s
  when absent. If the server asks for more than `max_retry_delay` (10 s),
  the call fails at once with `Error::RateLimited { retry_after }`, so a
  user request is never held for a minute. Multipart bodies are rebuilt for
  the retry.
- At most 3 redirects.
- Path segments (issue keys, page ids) are percent-encoded; `.`, `..` and
  empty segments are refused.
- Paginated listings stop after 200 pages as a safety net.

Errors are one `Error` enum:

| Variant | When |
|---|---|
| `InvalidInput` | bad site URL, credentials or arguments; nothing was sent |
| `Unauthorized` | 401 |
| `Forbidden { messages }` | 403 |
| `NotFound { messages }` | 404 |
| `Conflict { messages }` | 409, e.g. a Confluence version conflict: re-read and retry |
| `RateLimited { retry_after }` | 429 (or 503 with `Retry-After`) after the retry |
| `Validation { messages, field_errors }` | 400/422, from Jira's `errorMessages`/`errors` or Confluence's `errors[]` |
| `Timeout` | the request timed out |
| `Http { status, message }` | any other status, or a transport failure (`status: None`) |
| `Decode` | the response did not have the documented shape |

## Markdown to ADF (`adf::markdown_to_adf`)

Also a builder: `doc`, `paragraph`, `heading`, `bullet_list`,
`ordered_list`, `list_item`, `code_block`, `blockquote`, `panel`, `rule`,
`table`/`table_row`/`table_header`/`table_cell`, `status`, `text` with
`.strong()`, `.em()`, `.code()`, `.strike()`, `.link(href)`, and
`hard_break`.

| Markdown | ADF |
|---|---|
| `#`..`######` | `heading` (inside a quote: a bold paragraph, as ADF quotes cannot hold headings) |
| paragraphs, soft breaks | `paragraph`; a soft break is a space |
| `*em*`, `**strong**`, `~~strike~~`, `` `code` `` | `em`, `strong`, `strike`, `code` marks (`code` keeps only `link` beside it, as ADF requires) |
| `[text](url)` | `link` mark |
| fenced and indented code | `codeBlock` with `language` from the fence |
| `-`, `1.` lists, nested, with a start number | `bulletList`, `orderedList` (`order`) |
| GitHub tables | `table` with a header row |
| two trailing spaces, `\`, `<br>` | `hardBreak` |
| `---` | `rule` |
| `>` | `blockquote` |
| `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]` | `panel` info, success, note, warning, error |

Limits: images become a link with the alt text (ADF media needs an upload
first); task markers become ☐/☑ text; raw HTML stays literal text; links
with schemes other than `http`, `https` and `mailto` keep their text and
lose the link; footnotes and other extensions stay as typed. Nested quotes
are flattened. A table inside a list item is passed through, and Jira may
reject it. The converter never panics; malformed input still yields a
document.

`bug_report_adf(&BugReport)` builds the description QA Hub files from a
failed execution: a summary line (case key, title, cycle), an environment
table, a steps table with a status lozenge per step, an "Expected vs
actual" section with green/red panels for each failed or blocked step, the
tester's notes (Markdown) and links.

## Markdown to storage format (`storage::markdown_to_storage`)

Confluence stores pages as XHTML with `ac:` macros. The converter supports
headings, paragraphs, emphasis, strong, strikethrough, inline code, links,
images by URL (`ac:image`), nested bullet and ordered lists with a start
number, tables (header row as `th`), hard breaks, rules and quotes.

- Code blocks become the `code` macro with a `language` parameter
  (`ts` → `typescript`, `sh` → `bash`, ...) and a CDATA body. A `]]>` in the
  code is split across two CDATA sections.
- `> [!NOTE]` becomes an `info` panel, `[!TIP]` a `tip`, `[!IMPORTANT]` a
  `note`, `[!WARNING]` and `[!CAUTION]` a `warning`.
- All text and attributes are escaped, and characters XML forbids are
  dropped. Raw HTML in the Markdown is escaped and shows as text (except
  `<br>`), so untrusted Markdown cannot inject markup or macros. Unsafe link
  schemes are dropped as in ADF.

Limits: task lists render as ☐/☑ text rather than Confluence tasks, local
images (relative paths) render as their alt text, and a code language
Confluence does not know may render without highlighting.

## Tests

```sh
cargo test -p qa-hub-atlassian
```

Unit tests compare literal expected JSON (ADF) and XHTML (storage) for each
construct, and check site validation, token redaction and error-body
parsing. Integration tests under `tests/` run every client method against
wiremock and check the auth header, user agent, paths, query parameters and
body shapes, error mapping for 400/401/403/404/409/500, the retry on 429 and
503 with `Retry-After`, timeouts, `nextPageToken` and cursor pagination, and
the multipart attachment headers. No test touches the network.
