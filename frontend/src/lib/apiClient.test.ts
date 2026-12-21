import { describe, expect, it, vi } from "vitest";
import { ApiClientError, apiRequest } from "./apiClient";
import { createAppointment } from "../features/appointments/api";

describe("apiRequest & ApiClientError", () => {
  it("uses same-origin /api/v1 by default and sends credentials: include", async () => {
    const mockFetch = vi.fn().mockResolvedValue({
      ok: true,
      status: 200,
      json: async () => ({ data: { status: "ok" } })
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

  it("preserves legacy booking payload contract without patient_id", async () => {
    const mockFetch = vi.fn().mockResolvedValue({
      ok: true,
      status: 201,
      json: async () => ({
        data: {
          id: 42,
          clinic_id: 1,
          clinic_timezone: "America/Argentina/Buenos_Aires",
          patient_id: 7,
          professional_id: 5,
          service_id: 10,
          starts_at: "2026-12-10T12:00:00Z",
          ends_at: "2026-12-10T12:30:00Z",
          status: "confirmed",
          duration_minutes_snapshot: 30,
          price_cents_snapshot: 25000
        }
      })
    }) as unknown as typeof fetch;

    const result = await createAppointment(
      {
        clinic_id: 1,
        professional_id: 5,
        service_id: 10,
        starts_at: "2026-12-10T12:00:00Z"
      },
      "secret-token",
      { fetchImpl: mockFetch }
    );

    expect(result.status).toBe("confirmed");
    expect(mockFetch).toHaveBeenCalledTimes(1);

    const [, init] = vi.mocked(mockFetch).mock.calls[0] as [string, RequestInit];
    expect((init.headers as Record<string, string>).Authorization).toBe("Bearer secret-token");
    expect(init.credentials).toBe("include");
    const parsedBody = JSON.parse(init.body as string);
    expect(parsedBody.appointment).not.toHaveProperty("patient_id");
  });

  it("maps HTTP 409 slot_unavailable into a typed ApiClientError", async () => {
    const mockFetch = vi.fn().mockResolvedValue({
      ok: false,
      status: 409,
      json: async () => ({
        error: {
          code: "slot_unavailable",
          message: "The selected time slot is no longer available.",
          details: {
            professional_id: 5,
            starts_at: "2026-12-10T12:00:00Z",
            ends_at: "2026-12-10T12:30:00Z"
          }
        }
      })
    }) as unknown as typeof fetch;

    await expect(
      createAppointment(
        {
          clinic_id: 1,
          professional_id: 5,
          service_id: 10,
          starts_at: "2026-12-10T12:00:00Z"
        },
        "secret-token",
        { fetchImpl: mockFetch }
      )
    ).rejects.toMatchObject({
      name: "ApiClientError",
      status: 409,
      code: "slot_unavailable",
      isSlotUnavailable: true
    });

    try {
      await createAppointment(
        {
          clinic_id: 1,
          professional_id: 5,
          service_id: 10,
          starts_at: "2026-12-10T12:00:00Z"
        },
        "secret-token",
        { fetchImpl: mockFetch }
      );
    } catch (error) {
      expect(error).toBeInstanceOf(ApiClientError);
    }
  });
});
