const AUTH_PAGES: ReadonlySet<string> = new Set(["/login", "/register"]);

export const SIGN_IN_PATH = "/login";
export const HOME_PATH = "/";

interface GuardInput {
  pathname: string;
  search: string;
  hasSession: boolean;
}

/**
 * Decides where a request should be sent based only on whether a session
 * cookie is present. Returns the redirect target, or `null` to let it through.
 *
 * This is a routing convenience, not the security boundary: the API validates
 * the session on every call.
 */
export function resolveAuthRedirect({ pathname, search, hasSession }: GuardInput): string | null {
  const isAuthPage = AUTH_PAGES.has(pathname);

  if (!hasSession && !isAuthPage) {
    if (pathname === HOME_PATH) {
      return SIGN_IN_PATH;
    }
    return `${SIGN_IN_PATH}?next=${encodeURIComponent(`${pathname}${search}`)}`;
  }

  if (hasSession && isAuthPage) {
    return HOME_PATH;
  }

  return null;
}

/**
 * Sanitizes the `next` parameter used after sign-in. Only same-origin paths
 * are accepted, which rules out open redirects such as `//evil.example`.
 */
export function safeNextPath(next: string | null | undefined): string {
  if (!next || !next.startsWith("/") || next.startsWith("//") || next.includes("\\")) {
    return HOME_PATH;
  }

  return AUTH_PAGES.has(next.split("?")[0] ?? "") ? HOME_PATH : next;
}
