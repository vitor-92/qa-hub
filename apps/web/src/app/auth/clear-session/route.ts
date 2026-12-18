import { NextResponse } from "next/server";

import { SIGN_IN_PATH } from "@/lib/auth/route-guard";
import { SESSION_COOKIE } from "@/lib/auth/session-cookie";

/**
 * Drops the session cookie and sends the visitor to sign in.
 *
 * Server Components cannot modify cookies, so a session the API has rejected is
 * cleared here. Without this step the stale cookie would bounce the visitor
 * between the app and the sign-in page. Being reachable by GET is acceptable:
 * the worst a third party can cause is a sign-out.
 */
export function GET(): NextResponse {
  // A relative Location keeps the redirect correct behind any proxy or host.
  const response = new NextResponse(null, { status: 307, headers: { Location: SIGN_IN_PATH } });
  response.cookies.delete(SESSION_COOKIE);
  return response;
}
