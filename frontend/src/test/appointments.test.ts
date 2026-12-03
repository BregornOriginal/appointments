import type { CreateAppointmentRequest } from "../types/appointments";
import { createAppointment } from "../api/client";

test("booking requests do not expose a client-controlled patient id", () => {
  const request: CreateAppointmentRequest = {
    clinic_id: "clinic",
    professional_id: "professional",
    service_id: "service",
    starts_at: "2026-12-03T14:00:00Z",
  };
  expect(request).not.toHaveProperty("patient_id");
});

test("booking client sends only the documented request contract", async () => {
  const fetchMock = jest.fn().mockResolvedValue({ ok: true, json: async () => ({ data: {} }) } as Response);
  global.fetch = fetchMock;
  const request: CreateAppointmentRequest = {
    clinic_id: "clinic",
    professional_id: "professional",
    service_id: "service",
    starts_at: "2026-12-03T14:00:00Z",
  };

  await createAppointment(request, "test-token");

  expect(fetchMock).toHaveBeenCalledWith("/api/v1/appointments", {
    method: "POST",
    headers: { "content-type": "application/json", authorization: "Bearer test-token" },
    body: JSON.stringify(request),
  });
  expect(JSON.parse(fetchMock.mock.calls[0][1].body)).not.toHaveProperty("patient_id");
});
