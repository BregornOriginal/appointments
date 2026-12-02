import type { ApiErrorPayload, ApiSuccessResponse } from "../types/api";

export const DEFAULT_API_BASE_URL = "http://localhost:3000/api/v1";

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
