import { NextResponse, type NextRequest } from "next/server";

import { resolveAuthRedirect } from "@/lib/auth/route-guard";
import { SESSION_COOKIE } from "@/lib/auth/session-cookie";

/**
 * Keeps signed-out visitors on the auth pages and signed-in visitors off them.
 * It only looks at whether the session cookie exists; the API decides whether
 * the session is actually valid.
 */
export function proxy(request: NextRequest): NextResponse {
  const { pathname, search } = request.nextUrl;

  const target = resolveAuthRedirect({
    pathname,
    search,
    hasSession: request.cookies.has(SESSION_COOKIE),
  });

  if (target === null) {
    return NextResponse.next();
  }

  return NextResponse.redirect(new URL(target, request.nextUrl));
}

export const config = {
  // Skip the API rewrite, session housekeeping routes, Next.js internals and
  // any path that looks like a static file.
  matcher: ["/((?!api/|auth/|_next/static|_next/image|.*\\.[\\w]+$).*)"],
};
