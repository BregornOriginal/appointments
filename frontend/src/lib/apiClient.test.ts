import { ApiClientError } from "./apiClient";
import { createAppointment } from "../features/appointments/api";

describe("createAppointment & ApiClientError", () => {
  it("sends booking payload without patient_id and attaches Bearer token", async () => {
    const mockFetch = jest.fn().mockResolvedValue({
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

    const [, init] = (mockFetch as jest.Mock).mock.calls[0];
    expect(init.headers.Authorization).toBe("Bearer secret-token");
    const parsedBody = JSON.parse(init.body as string);
    expect(parsedBody.appointment).not.toHaveProperty("patient_id");
  });

  it("maps HTTP 409 slot_unavailable into a typed ApiClientError", async () => {
    const mockFetch = jest.fn().mockResolvedValue({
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
      fail("Expected ApiClientError to be thrown");
    } catch (error) {
      expect(error).toBeInstanceOf(ApiClientError);
      const apiError = error as ApiClientError;
      expect(apiError.status).toBe(409);
      expect(apiError.code).toBe("slot_unavailable");
      expect(apiError.isSlotUnavailable).toBe(true);
    }
  });
});
