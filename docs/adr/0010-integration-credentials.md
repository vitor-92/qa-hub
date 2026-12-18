# 0010. Integration credentials encrypted at rest, sites limited to Atlassian Cloud

Status: accepted, December 2026

## Context

To file Jira bugs, push test cases and publish Confluence pages, the API
calls an Atlassian Cloud site on the workspace's behalf. Atlassian Cloud
authenticates scripts with an account e-mail and an API token over HTTP
Basic. That is what every plan supports, the free one included. The token
acts with all of its account's permissions, and it does not expire unless
someone revokes it. So the API has to keep a long-lived secret that is worth
more than anything else in its database.

Two other things follow from storing a URL that the server will call:

- A workspace admin types the site address. If any address were accepted,
  the API would make authenticated requests to hosts of the admin's
  choosing, including internal ones (server-side request forgery).
- Tests and demos need a site that isn't Atlassian: a wiremock server in the
  Rust tests, and a small mock in the end-to-end suite.

These options were considered:

- **OAuth 2.0 (3LO) apps.** They need an app registered with Atlassian, and a
  callback URL reachable from the browser. That is heavy for a self-hosted
  app, and refresh tokens still have to be stored.
- **Plaintext tokens in Postgres, protected by database access.** Any backup,
  replica or SQL-injection read would leak them.
- **An external secret manager** (Vault, a cloud KMS). It adds a service that
  a single-machine install doesn't have.
- **Application-level encryption with a key from the environment.**

## Decision

- **API tokens are encrypted with AES-256-GCM** before they reach the
  database (`apps/api/src/integrations/crypto.rs`, using the `aes-gcm` crate).
  The stored value is:

  ```
  key version (1 byte) | nonce (12 random bytes) | ciphertext and tag
  ```

  - A new random 96-bit nonce is used for every encryption.
  - The associated data is `qa-hub/connection/` followed by the connection
    id and the workspace id. A ciphertext copied to another row or another
    workspace fails authentication instead of decrypting.
- **The key comes from `INTEGRATIONS_ENCRYPTION_KEY`**: 32 random bytes in
  base64, generated with `openssl rand -base64 32`.
  - An optional `N:` prefix gives the key a version from 1 to 255.
  - Earlier keys go in `INTEGRATIONS_ENCRYPTION_OLD_KEYS` as `N:BASE64`
    pairs, each with an explicit, unique version. The version byte picks the
    key to decrypt with.
  - Every write encrypts with the current key. So rotating means: put the
    new key in front, move the old one to the old-keys list, and save each
    connection again, by changing its credentials or entering the token
    again.
- **No key, no integrations.** Without the variable, the API starts and every
  integration endpoint answers `503 integrations_disabled`, and the message
  says what to set. A token that no key can decrypt answers
  `409 integration_secret_unreadable` and asks for the token again. It never
  falls back to anything weaker.
- **Secrets never leave the API.**
  - Responses carry `token_hint`, which is `•••• ` plus the last four
    characters, and only for tokens of 12 characters or more.
  - The keyring's `Debug` output names versions, never key bytes.
  - `AtlassianSite` redacts the token, and the HTTP client never logs
    headers.
  - Audit entries record that a token was replaced, never the token.
  - The token is checked against Atlassian (`GET /myself`) before it is
    stored, so a wrong one is never saved.
- **Only Atlassian Cloud addresses are accepted.**
  - A site must be `https://<name>.atlassian.net`: no other host, port,
    path, query, fragment or credentials in the URL.
  - The stored address is checked again on every use, so a row edited in
    the database can't point the API elsewhere.
  - `INTEGRATIONS_ALLOW_INSECURE_BASE_URL=true` lifts the check for tests
    only. It defaults to false, the API logs a warning at startup when it is
    on, and the Integrations page shows a "test mode" badge.
- **Calls are bounded.**
  - Timeouts are 15 s per call, 5 s to connect and 25 s per upload.
  - The client retries once on 429 or 503, waiting at most 5 s.
  - Evidence uploads are capped by `JIRA_ATTACHMENT_MAX_BYTES` (10 MiB by
    default) and 10 files per bug.
  - Upstream failures map to stable codes (`jira_unauthorized`,
    `jira_forbidden`, `jira_validation` with field messages,
    `jira_rate_limited`, `jira_unreachable`, and the `confluence_*`
    equivalents), and their messages carry no secret.
- **Who may do what** follows the role matrix:
  - `manage_integrations` (owner, admin) connects, changes and disconnects
    the site, and sets the per-project settings.
  - `read` sees the status.
  - `execute_tests` files a bug from an execution.
  - `write_tests` links and pushes test cases, and writes and publishes
    documents.

## Consequences

- A database dump alone doesn't reveal any token. Reading the tokens needs
  the dump and the key, which lives only in the API's environment.
- Losing the key loses the tokens, not the data. Every connection then asks
  for its token again. Back up the key with the deployment's other secrets.
- Rotation re-encrypts a token only when its connection is saved again.
  There is no bulk re-encryption command yet, so old keys must stay in
  `INTEGRATIONS_ENCRYPTION_OLD_KEYS` until every connection has been saved.
- One shared account per workspace acts in Jira and Confluence. Issues and
  pages show that account as their author, and QA Hub records who actually
  asked in its audit log. Per-user OAuth would fix this, at the cost
  described above.
- Self-hosted Jira (Data Center) and custom domains aren't supported. Adding
  them means an allowlist of hosts per deployment, not loosening the
  check.
- The integration has been verified against wiremock and the end-to-end
  mock, not yet against a live Atlassian site.
