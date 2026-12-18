# 0008. Evidence behind a storage trait, served only through the API

Status: accepted, December 2026

## Context

Testers attach evidence to executions: screenshots of a failure, a PDF
receipt, a log, a short screen recording. These files:

- are larger than anything else the API stores (up to tens of megabytes) and
  do not belong in Postgres rows;
- often show customer-like data, tokens in URLs or internal systems, so they
  must be as private as the workspace they belong to;
- arrive from browsers, which means anything can be uploaded under any name
  and any declared type, including HTML or SVG that would run script if a
  browser rendered it from our origin.

Deployments differ too. The local stack runs MinIO, a single-machine install
may not want another service, and integration tests should not need either.

The options considered for serving files were presigned URLs straight from
the bucket, a public bucket with unguessable keys, and proxying every
download through the API.

## Decision

- **A small `Storage` trait** in `apps/api/src/storage/` with `put`, `get` and
  `delete`, and three backends picked at startup by `STORAGE_BACKEND`:
  - `s3`: any S3-compatible store through the `object_store` crate
    (path-style requests and plain HTTP allowed for a local MinIO endpoint);
  - `fs`: files under `STORAGE_FS_DIR` (default `./data/evidence`,
    git-ignored), written to a temporary file and renamed into place;
  - `memory`: a map, used by the integration tests.
  `fs` is the default, so a fresh clone works without MinIO.
- **Keys are random and namespaced by workspace**:
  `workspaces/{workspace_id}/evidence/{128 random bits}`. Nothing from the
  client goes into a key. The key type only accepts safe path segments, so
  the `fs` backend cannot be steered outside its folder.
- **The type comes from the bytes.** The first bytes are matched against an
  allowlist (PNG, JPEG, GIF, WebP, PDF, MP4, WebM, zip; JSON and other text
  only when the whole file is valid UTF-8 without control characters). The
  declared `Content-Type` and the extension are ignored: the file is stored
  and served with the sniffed type. The file name keeps only its last path
  segment, without control or header-special characters. Anything else is
  `415 unsupported_media_type`.
- **Size is enforced while reading.** Axum's global body limit is off for this
  route only; the handler counts bytes as the multipart field streams in and
  stops with `413 payload_too_large` past `EVIDENCE_MAX_BYTES` (20 MiB by
  default), before the file is fully buffered.
- **A metadata row per file** in `evidence_files`: workspace, execution, run
  (attempt), optional step, object key, file name, sniffed type, size and
  SHA-256. The row is what authorization and listing read; the store is
  only addressed by key.
- **Downloads are proxied.** `GET .../evidence/{id}` checks `Read` on the
  workspace like every other route (a non-member gets 404), then sends the
  object with:
  - `Content-Disposition: inline` for images, so thumbnails work, and
    `attachment` for everything else;
  - `X-Content-Type-Options: nosniff`;
  - `Content-Security-Policy: default-src 'none'; img-src 'self'; media-src
    'self'; style-src 'unsafe-inline'; sandbox`;
  - `Cross-Origin-Resource-Policy: same-origin` and a private cache.
  The bucket stays private and never needs CORS.
- **Ordering between the store and the database.** Upload writes the object
  first, then inserts the row; delete removes the row in a transaction and
  the object after commit. A crash in between leaves an orphaned object at
  worst, never a row that points at nothing.
- **Uploads rely on the session cookie's `SameSite=Lax`** against cross-site
  requests, like every other state-changing route. A multipart form is a
  "simple" request that a foreign page could submit, and Lax cookies are
  not sent on a cross-site POST, so it arrives unauthenticated.

## Consequences

- Every byte of every download passes through the API. For screenshots and
  logs at QA-team scale this is cheap, and it buys one authorization path
  and headers we control. If videos become common, presigned `GET` URLs with
  a short expiry and a forced `Content-Disposition` can be added to the `s3`
  backend without changing the trait or the rows.
- Revoking access is immediate: removing a member stops their downloads on
  the next request. Presigned URLs would have stayed valid until they
  expired.
- Formats outside the allowlist (office documents, HAR files that are not
  valid JSON, tar archives) are refused until they are added deliberately,
  each with its own signature check and test.
- Orphaned objects are possible after a crash or a failed post-commit
  delete. They are unreachable (no row, random key) and can be swept by
  listing keys without a row; no sweeper exists yet.
- The `fs` backend suits one API instance. Several instances need `s3` or a
  shared volume.
- The seed writes demo screenshots through the same trait, so `pnpm db:seed`
  fills whichever backend is configured.

## Update (2026-12)

MinIO stopped publishing community container images, so the local
S3-compatible store is now [RustFS](https://github.com/rustfs/rustfs), behind
the compose profile `s3` (`pnpm infra:s3`). Nothing in the `s3` backend
changed: an upload, an authorized download with identical bytes and a
delete were checked against RustFS. Where this record says "MinIO", read "the
local S3-compatible store".
