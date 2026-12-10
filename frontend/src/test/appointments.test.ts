import type { CreateAppointmentRequest } from "../types/appointments";
import { vi } from "vitest";
import { accessToken } from "../auth/authClient";
vi.mock("../auth/AuthProvider", () => ({
  useAuth: () => ({
    status: "anonymous",
    login: vi.fn(),
    register: vi.fn(),
    logout: vi.fn(),
    getToken: vi.fn(),
    retryProvision: vi.fn(),
    invalidateIfCurrent: vi.fn(),
  }),
}));
vi.mock("../auth/authClient", () => ({
  accessToken: vi.fn(),
  bindAuth: vi.fn(),
  invalidateSessionIfCurrent: vi.fn(),
}));
import { createAppointment, getAvailability, listAppointments, listClinics } from "../api/client";
import { createRoot } from "react-dom/client";
import { act, createElement } from "react";
import { App } from "../app/App";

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
  const fetchMock = vi
    .fn()
    .mockResolvedValue({ ok: true, json: async () => ({ data: {} }) } as Response);
  globalThis.fetch = fetchMock;
  const request: CreateAppointmentRequest = {
    clinic_id: "clinic",
    professional_id: "professional",
    service_id: "service",
    starts_at: "2026-12-03T14:00:00Z",
  };

  vi.mocked(accessToken).mockResolvedValue("test-token");
  await createAppointment(request);

  expect(fetchMock).toHaveBeenCalledWith("/api/v1/appointments", {
    method: "POST",
    headers: { "content-type": "application/json", authorization: "Bearer test-token" },
    body: JSON.stringify(request),
  });
  expect(JSON.parse(fetchMock.mock.calls[0][1].body)).not.toHaveProperty("patient_id");
});

test("discards a stale clinic response after a newer selection", async () => {
  const pending: Array<{ resolve: (value: Response) => void }> = [];
  globalThis.fetch = vi.fn(
    () => new Promise<Response>((resolve) => pending.push({ resolve })),
  ) as typeof fetch;
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => {
    root.render(createElement(App));
  });
  await act(async () => {
    pending.shift()?.resolve({
      ok: true,
      json: async () => ({
        data: [
          { id: "1", slug: "old", name: "Old", timezone: "UTC" },
          { id: "2", slug: "new", name: "New", timezone: "UTC" },
        ],
      }),
    } as Response);
  });
  const select = container.querySelector("select") as HTMLSelectElement;
  await act(async () => {
    select.value = "old";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    select.value = "new";
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
  const oldRequest = pending.shift();
  const newRequest = pending.shift();
  await act(async () => {
    newRequest?.resolve({
      ok: true,
      json: async () => ({
        data: {
          summary: { id: "2", slug: "new", name: "New", timezone: "UTC" },
          professionals: [],
          services: [],
        },
      }),
    } as Response);
  });
  await act(async () => {
    oldRequest?.resolve({
      ok: true,
      json: async () => ({
        data: {
          summary: { id: "1", slug: "old", name: "Old", timezone: "UTC" },
          professionals: [],
          services: [],
        },
      }),
    } as Response);
  });
  const detailHeading = container.querySelectorAll("h2")[1]?.textContent;
  expect(detailHeading).toBe("New");
  root.unmount();
  container.remove();
});

test.each([401, 403, 500, 503])("preserves HTTP %i as an ApiError", async (status) => {
  globalThis.fetch = vi.fn().mockResolvedValue({
    ok: false,
    status,
    json: async () => ({ error: { code: `http_${status}`, message: "failure" } }),
  } as Response);
  await expect(listAppointments()).rejects.toMatchObject({ status, code: `http_${status}` });
});

test("does not fetch a private endpoint without the central token", async () => {
  vi.mocked(accessToken).mockResolvedValue(undefined);
  globalThis.fetch = vi.fn();
  await expect(listAppointments()).rejects.toMatchObject({ status: 401, code: "unauthorized" });
  expect(globalThis.fetch).not.toHaveBeenCalled();
});

test("uses the central auth client for private requests", async () => {
  vi.mocked(accessToken).mockResolvedValue("central-token");
  globalThis.fetch = vi
    .fn()
    .mockResolvedValue({ ok: true, json: async () => ({ data: [] }) } as Response);
  await listAppointments();
  expect(globalThis.fetch).toHaveBeenCalledWith("/api/v1/appointments", {
    headers: { "content-type": "application/json", authorization: "Bearer central-token" },
  });
});

test("does not retry a failed reservation automatically", async () => {
  vi.mocked(accessToken).mockResolvedValue("central-token");
  globalThis.fetch = vi.fn().mockRejectedValue(new TypeError("network"));
  await expect(
    createAppointment({
      clinic_id: "c",
      professional_id: "p",
      service_id: "s",
      starts_at: "2026-12-03T14:00:00Z",
    }),
  ).rejects.toThrow("network");
  expect(globalThis.fetch).toHaveBeenCalledTimes(1);
});

test("public catalog does not request a token", async () => {
  vi.mocked(accessToken).mockClear();
  globalThis.fetch = vi
    .fn()
    .mockResolvedValue({ ok: true, json: async () => ({ data: [] }) } as Response);
  await listClinics();
  expect(accessToken).not.toHaveBeenCalled();
});

test("availability remains public", async () => {
  vi.mocked(accessToken).mockClear();
  globalThis.fetch = vi
    .fn()
    .mockResolvedValue({ ok: true, json: async () => ({ data: { slots: [] } }) } as Response);
  await getAvailability("clinic", "professional", "service", "2026-12-03");
  expect(accessToken).not.toHaveBeenCalled();
});
