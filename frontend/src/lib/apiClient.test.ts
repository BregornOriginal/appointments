import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiClientError, apiRequest, setCsrfToken } from "./apiClient";

describe("apiRequest & CSRF handling", () => {
  afterEach(() => {
    setCsrfToken(null);
    document.cookie = "_appointments_csrf=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/";
  });

  it("uses same-origin /api/v1 by default and sends credentials: include", async () => {
    const mockFetch = vi.fn().mockResolvedValue({
      ok: true,
      status: 200,
      text: async () => JSON.stringify({ data: { status: "ok" } })
    }) as unknown as typeof fetch;

    const result = await apiRequest<{ status: string }>("/health", {
      fetchImpl: mockFetch
    });

    expect(result).toEqual({ status: "ok" });
    expect(mockFetch).toHaveBeenCalledWith(
      "/api/v1/health",
      expect.objectContaining({
        method: "GET",
        credentials: "include"
      })
    );
  });

  it("fetches CSRF token lazily and attaches X-CSRF-Token on mutating requests without localStorage", async () => {
    const mockFetch = vi
      .fn()
      .mockResolvedValueOnce({
        ok: true,
        status: 200,
        json: async () => ({ data: { csrf_token: "csrf-test-token" } })
      })
      .mockResolvedValueOnce({
        ok: true,
        status: 201,
        text: async () => JSON.stringify({ data: { ok: true } })
      }) as unknown as typeof fetch;

    const result = await apiRequest<{ ok: boolean }>("/organizations", {
      method: "POST",
      body: { organization: { display_name: "Demo" } },
      fetchImpl: mockFetch
    });

    expect(result).toEqual({ ok: true });
    expect(mockFetch).toHaveBeenCalledTimes(2);
    const [, postInit] = vi.mocked(mockFetch).mock.calls[1] as [string, RequestInit];
    expect((postInit.headers as Record<string, string>)["X-CSRF-Token"]).toBe("csrf-test-token");
    expect(postInit.credentials).toBe("include");
  });

  it("maps error payloads into typed ApiClientError", async () => {
    setCsrfToken("existing-token");
    const mockFetch = vi.fn().mockResolvedValue({
      ok: false,
      status: 422,
      text: async () =>
        JSON.stringify({
          error: {
            code: "validation_error",
            message: "Validation failed.",
            details: { birth_date: ["must belong to an adult"] }
          }
        })
    }) as unknown as typeof fetch;

    await expect(
      apiRequest("/auth/registrations", {
        method: "POST",
        body: {},
        fetchImpl: mockFetch
      })
    ).rejects.toBeInstanceOf(ApiClientError);
  });
});
