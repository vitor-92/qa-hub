"use server";

import { cookies } from "next/headers";
import { redirect } from "next/navigation";

import { revokeSession } from "@/lib/api/server";

import { SIGN_IN_PATH } from "./route-guard";
import { SESSION_COOKIE } from "./session-cookie";

/** Signs the current browser out and sends it to the sign-in page. */
export async function signOut(): Promise<never> {
  const cookieStore = await cookies();
  const token = cookieStore.get(SESSION_COOKIE)?.value;

  if (token) {
    try {
      await revokeSession(token);
    } catch {
      // Revoking on the API is best effort: with the API down, clearing the
      // cookie below still signs this browser out.
    }
  }

  cookieStore.delete(SESSION_COOKIE);
  redirect(SIGN_IN_PATH);
}
