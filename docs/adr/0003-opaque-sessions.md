# 0003. Opaque server-side sessions instead of JWTs

Status: accepted, December 2026

## Context

The only client is QA Hub's own web app on the same origin. Users must be
able to sign out for real, and removing a member must take effect at once.

## Decision

- A 256-bit random token in an `httpOnly`, `SameSite=Lax` cookie (`Secure`
  behind HTTPS). Only its SHA-256 is stored, so a database leak does not
  yield usable sessions.
- Each request looks the session up. Sign-out deletes the row; the old cookie
  is rejected immediately (tested).
- Passwords use Argon2id on Tokio's blocking pool. Unknown emails spend the
  same hashing time as wrong passwords, and both return the same response.

## Consequences

- One indexed lookup per request, which is negligible next to the work the
  request does anyway.
- Machine-to-machine access (CI uploading results) will need API tokens,
  stored the same way, in a later phase.
