import type { ApiErrorPayload, ApiSuccessResponse } from "../types/api";

// Prefer same-origin `/api/v1` (proxied by Vite in local development)
// to support HttpOnly cookie sessions and CSRF protection in Phase 1.2-1.3.
export const DEFAULT_API_BASE_URL = "/api/v1";

export class ApiClientError extends Error {
  public readonly status: number;
  public readonly code: string;
  public readonly details?: ApiErrorPayload["error"]["details"];

  constructor(
    status: number,
    code: string,
    message: string,
    details?: ApiErrorPayload["error"]["details"]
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
}

export interface RequestOptions {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  body?: unknown;
  /** @deprecated Legacy BookFlow bearer token option; to be removed in Phase 1.2-1.3 (ADR-0008). */
  token?: string;
  baseUrl?: string;
  fetchImpl?: typeof fetch;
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
    fetchImpl = fetch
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

  const response = await fetchImpl(`${baseUrl}${path}`, {
    method,
    headers,
    credentials: "include",
    body: body !== undefined ? JSON.stringify(body) : undefined
  });

  const payload = (await response.json()) as ApiSuccessResponse<T> | ApiErrorPayload;

  if (!response.ok) {
    const errorBody = (payload as ApiErrorPayload).error;
    throw new ApiClientError(
      response.status,
      errorBody?.code ?? "unknown_error",
      errorBody?.message ?? "Request failed.",
      errorBody?.details
    );
  }

  return (payload as ApiSuccessResponse<T>).data;
}
