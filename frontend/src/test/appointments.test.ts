import type { CreateAppointmentRequest } from "../types/appointments";
import { createAppointment } from "../api/client";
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
  const fetchMock = jest
    .fn()
    .mockResolvedValue({ ok: true, json: async () => ({ data: {} }) } as Response);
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

test("discards a stale clinic response after a newer selection", async () => {
  const pending: Array<{ resolve: (value: Response) => void }> = [];
  global.fetch = jest.fn(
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
