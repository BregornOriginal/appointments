import type { AuthContextValue } from "./AuthProvider";

let currentAuth: AuthContextValue | undefined;
export function bindAuth(auth: AuthContextValue | undefined): void {
  currentAuth = auth;
}
export async function accessToken(): Promise<string | undefined> {
  return currentAuth?.getToken();
}
export function invalidateSessionIfCurrent(token: string): void {
  currentAuth?.invalidateIfCurrent(token);
}
