import type { ApiErrorPayload, ApiSuccessResponse } from "../types/api";

export const DEFAULT_API_BASE_URL = "/api/v1";
const CSRF_COOKIE_NAME = "_appointments_csrf";
const MUTATING_METHODS = new Set(["POST", "PUT", "PATCH", "DELETE"]);

let cachedCsrfToken: string | null = null;

export class ApiClientError extends Error {
  public readonly status: number;
  public readonly code: string;
  public readonly details?: Record<string, string[]>;

  constructor(
    status: number,
    code: string,
    message: string,
    details?: Record<string, string[]>
  ) {
    super(message);
    this.name = "ApiClientError";
    this.status = status;
    this.code = code;
    this.details = details;
  }

  get isSlotUnavailable(): boolean {
    return this.status === 409 && this.code === "slot_unavailable";
  }

  formatDetails(): string {
    if (!this.details) return this.message;
    const entries = Object.entries(this.details)
      .map(([field, msgs]) => `${field}: ${Array.isArray(msgs) ? msgs.join(", ") : String(msgs)}`)
      .join(" | ");
    return entries ? `${this.message} (${entries})` : this.message;
  }
}

export function setCsrfToken(token: string | null): void {
  cachedCsrfToken = token;
}

export function readCsrfCookie(): string | null {
  if (typeof document === "undefined") return null;
  const match = document.cookie
    .split("; ")
    .find((entry) => entry.startsWith(`${CSRF_COOKIE_NAME}=`));
  return match ? decodeURIComponent(match.split("=").slice(1).join("=")) : null;
}

export async function ensureCsrfToken(
  baseUrl = DEFAULT_API_BASE_URL,
  fetchImpl: typeof fetch = fetch
): Promise<string | null> {
  const fromCookie = readCsrfCookie();
  if (fromCookie) {
    cachedCsrfToken = fromCookie;
    return fromCookie;
  }
  if (cachedCsrfToken) {
    return cachedCsrfToken;
  }

  const response = await fetchImpl(`${baseUrl}/auth/csrf`, {
    method: "GET",
    headers: { Accept: "application/json" },
    credentials: "include"
  });

  if (!response.ok) return null;
  const payload = (await response.json()) as ApiSuccessResponse<{ csrf_token: string }>;
  cachedCsrfToken = payload.data?.csrf_token ?? readCsrfCookie();
  return cachedCsrfToken;
}

export interface RequestOptions {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  body?: unknown;
  /** @deprecated Legacy parameter kept only for Phase 4-5 transition compatibility. */
  token?: string;
  baseUrl?: string;
  fetchImpl?: typeof fetch;
  skipCsrf?: boolean;
}

export async function apiRequest<T>(
  path: string,
  options: RequestOptions = {}
): Promise<T> {
  const {
    method = "GET",
    body,
    token,
    baseUrl = DEFAULT_API_BASE_URL,
    fetchImpl = fetch,
    skipCsrf = false
  } = options;

  const headers: Record<string, string> = {
    Accept: "application/json"
  };

  if (body !== undefined) {
    headers["Content-Type"] = "application/json";
  }

  if (token) {
    headers.Authorization = `Bearer ${token}`;
  }

  if (!skipCsrf && MUTATING_METHODS.has(method)) {
    const csrfToken = await ensureCsrfToken(baseUrl, fetchImpl);
    if (csrfToken) {
      headers["X-CSRF-Token"] = csrfToken;
    }
  }

  const response = await fetchImpl(`${baseUrl}${path}`, {
    method,
    headers,
    credentials: "include",
    body: body !== undefined ? JSON.stringify(body) : undefined
  });

  if (response.status === 204) {
    return undefined as T;
  }

  const text = typeof response.text === "function" ? await response.text() : null;
  const payload = (
    text !== null ? (text ? JSON.parse(text) : {}) : await response.json()
  ) as ApiSuccessResponse<T> | ApiErrorPayload;

  if (!response.ok) {
    const errorBody = (payload as ApiErrorPayload).error;
    throw new ApiClientError(
      response.status,
      errorBody?.code ?? "unknown_error",
      errorBody?.message ?? "La solicitud no pudo completarse.",
      errorBody?.details
    );
  }

  return (payload as ApiSuccessResponse<T>).data;
}
