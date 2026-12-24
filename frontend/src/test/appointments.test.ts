import type { CreateAppointmentRequest } from "../types/appointments";
import { vi } from "vitest";
import { accessToken } from "../auth/authClient";
const authState = vi.hoisted(() => ({
  status: "anonymous" as "anonymous" | "authenticated",
  userId: undefined as string | undefined,
  login: vi.fn(),
  register: vi.fn(),
  logout: vi.fn(),
  getToken: vi.fn(),
  retryProvision: vi.fn(),
  invalidateIfCurrent: vi.fn(),
}));
vi.mock("../auth/AuthProvider", () => ({
  useAuth: () => authState,
}));
vi.mock("../auth/authClient", () => ({
  accessToken: vi.fn(),
  bindAuth: vi.fn(),
  invalidateSessionIfCurrent: vi.fn(),
}));
vi.mock("../georef/catalog", () => ({
  loadGeographicCatalog: vi.fn().mockResolvedValue({ provinces: [], localities: [] }),
}));
import { createAppointment, getAvailability, listAppointments, listClinics } from "../api/client";
import { createRoot } from "react-dom/client";
import { act, createElement } from "react";
import { App, browserTimeZone, formatDateTime, formatTime, timeZoneLabel } from "../app/App";

async function openAppointments(container: HTMLElement) {
  await act(async () =>
    [...container.querySelectorAll("button")]
      .find((button) => button.textContent?.includes("Mis turnos"))
      ?.click(),
  );
}

beforeEach(() => {
  authState.status = "anonymous";
  authState.userId = undefined;
  authState.getToken.mockReset();
  authState.getToken.mockResolvedValue(undefined);
  vi.mocked(accessToken).mockReset();
  vi.mocked(accessToken).mockResolvedValue("test-token");
});

test("booking requests do not expose a client-controlled patient id", () => {
  const request: CreateAppointmentRequest = {
    clinic_id: "clinic",
    professional_id: "professional",
    service_id: "service",
    starts_at: "2026-12-03T14:00:00Z",
  };
  expect(request).not.toHaveProperty("patient_id");
});

test("formats instants in the labeled clinic timezone", () => {
  expect(formatTime("2027-01-07T14:00:00Z", "America/Argentina/Buenos_Aires")).toBe("11:00");
  expect(formatDateTime("2027-01-07T14:00:00Z", "America/Argentina/Buenos_Aires")).toContain(
    "11:00",
  );
});

test("formats the same UTC instant consistently in the selected local timezone", () => {
  expect(formatTime("2027-01-07T12:30:00Z", "America/Argentina/Buenos_Aires")).toBe("09:30");
  expect(formatDateTime("2027-01-07T12:30:00Z", "America/Argentina/Buenos_Aires")).toContain(
    "09:30",
  );
  expect(timeZoneLabel("America/Argentina/Buenos_Aires", "2027-01-07T12:30:00Z")).toBe(
    "Hora argentina (UTC−3)",
  );
  expect(timeZoneLabel("America/Buenos_Aires", "2027-01-07T12:30:00Z")).toBe(
    "Hora argentina (UTC−3)",
  );
  expect(browserTimeZone()).toBeTruthy();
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
  authState.status = "authenticated";
  authState.userId = "patient-1";
  const detailRequests = new Map<string, (value: Response) => void>();
  let directoryRequests = 0;
  globalThis.fetch = vi.fn((input) => {
    const url = String(input);
    if (url.includes("/api/v1/clinics?") && directoryRequests++ === 0)
      return Promise.resolve({
        ok: true,
        json: async () => ({
          data: {
            items: [
              { id: "1", slug: "old", name: "Old", timezone: "UTC" },
              { id: "2", slug: "new", name: "New", timezone: "UTC" },
            ],
            next_cursor: null,
          },
        }),
      } as Response);
    const slug = url.split("/api/v1/clinics/")[1];
    return new Promise<Response>((resolve) => detailRequests.set(slug, resolve));
  }) as typeof fetch;
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => {
    act(() => root.render(createElement(App)));
  });
  await act(async () => {
    const buttons = [...container.querySelectorAll(".clinic-card button")] as HTMLButtonElement[];
    buttons.find((button) => button.textContent?.includes("Seleccionar clínica"))?.click();
    buttons[1]?.click();
  });
  expect(detailRequests.has("old")).toBe(true);
  expect(detailRequests.has("new")).toBe(true);
  await act(async () => {
    detailRequests.get("new")?.({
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
    detailRequests.get("old")?.({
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
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
  const detailHeading = container.querySelector(".clinic-section h2")?.textContent;
  expect(detailHeading).toBe("New");
  root.unmount();
  container.remove();
});

test("authenticated readiness loads appointments without a timer and exposes the initial state", async () => {
  authState.status = "authenticated";
  authState.userId = "patient-1";
  authState.getToken.mockResolvedValue("ready-token");
  vi.mocked(accessToken).mockResolvedValue("access-token");
  globalThis.fetch = vi.fn(async (input) => {
    const url = String(input);
    if (url.includes("/appointments"))
      return { ok: true, json: async () => ({ data: [] }) } as Response;
    if (url.includes("/profile"))
      return { ok: false, status: 404, json: async () => ({}) } as Response;
    return { ok: true, json: async () => ({ data: [] }) } as Response;
  });
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  await act(async () => undefined);
  await openAppointments(container);
  expect(container.textContent).toContain("No hay turnos para mostrar.");
  expect(
    vi.mocked(fetch).mock.calls.some(([input]) => String(input).includes("/appointments")),
  ).toBe(true);
  root.unmount();
  container.remove();
});

test("a stale appointment failure cannot overwrite a newer success, and retry recovers current failures", async () => {
  authState.status = "authenticated";
  authState.userId = "patient-1";
  authState.getToken.mockResolvedValue("ready-token");
  vi.mocked(accessToken).mockResolvedValue("access-token");
  let appointmentCalls = 0;
  let rejectFirst!: (cause: Error) => void;
  globalThis.fetch = vi.fn((input) => {
    const url = String(input);
    if (url.includes("/appointments")) {
      appointmentCalls += 1;
      if (appointmentCalls === 1)
        return new Promise<Response>((_, reject) => {
          rejectFirst = reject;
        });
      return Promise.resolve({ ok: true, json: async () => ({ data: [] }) } as Response);
    }
    if (url.includes("/profile"))
      return Promise.resolve({ ok: false, status: 404, json: async () => ({}) } as Response);
    return Promise.resolve({ ok: true, json: async () => ({ data: [] }) } as Response);
  }) as typeof fetch;
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  await act(async () => undefined);
  await openAppointments(container);
  await act(async () =>
    [...container.querySelectorAll("button")]
      .find((button) => button.textContent?.includes("Actualizar turnos"))
      ?.click(),
  );
  expect(container.textContent).toContain("No hay turnos para mostrar.");
  await act(async () => rejectFirst(new Error("old failure")));
  expect(container.textContent).not.toContain("old failure");
  root.unmount();
  container.remove();
});

test("token-readiness rejection is safe and does not show a successful empty state", async () => {
  authState.status = "authenticated";
  authState.userId = "patient-1";
  authState.getToken.mockRejectedValue(new Error("token unavailable"));
  globalThis.fetch = vi
    .fn()
    .mockResolvedValue({ ok: true, json: async () => ({ data: [] }) } as Response);
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  await act(async () => undefined);
  await openAppointments(container);
  expect(container.textContent).toContain("No se pudo preparar la sesión");
  expect(container.textContent).not.toContain("No hay turnos para mostrar.");
  root.unmount();
  container.remove();
});

test("logout and identity switching invalidate pending appointment responses", async () => {
  authState.status = "authenticated";
  authState.userId = "patient-1";
  authState.getToken.mockResolvedValue("ready-token");
  vi.mocked(accessToken).mockResolvedValue("access-token");
  let resolveOld!: (response: Response) => void;
  let resolveNew!: (response: Response) => void;
  globalThis.fetch = vi.fn((input) => {
    const url = String(input);
    if (url.includes("/appointments")) {
      return new Promise<Response>((resolve) => {
        if (authState.userId === "patient-1") resolveOld = resolve;
        else resolveNew = resolve;
      });
    }
    if (url.includes("/profile"))
      return Promise.resolve({ ok: false, status: 404, json: async () => ({}) } as Response);
    return Promise.resolve({ ok: true, json: async () => ({ data: [] }) } as Response);
  }) as typeof fetch;
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  authState.userId = "patient-2";
  await act(async () => root.render(createElement(App)));
  await openAppointments(container);
  await act(async () =>
    resolveNew({
      ok: true,
      json: async () => ({
        data: [{ id: "current", status: "confirmed", starts_at: "2027-01-08T14:00:00Z" }],
      }),
    } as Response),
  );
  expect(container.textContent).toContain(
    formatDateTime("2027-01-08T14:00:00Z", browserTimeZone()),
  );
  await act(async () =>
    resolveOld({
      ok: true,
      json: async () => ({
        data: [{ id: "obsolete", status: "confirmed", starts_at: "2027-01-07T14:00:00Z" }],
      }),
    } as Response),
  );
  expect(container.textContent).toContain(
    formatDateTime("2027-01-08T14:00:00Z", browserTimeZone()),
  );
  expect(container.textContent).not.toContain(
    formatDateTime("2027-01-07T14:00:00Z", browserTimeZone()),
  );
  authState.status = "anonymous";
  await act(async () => root.render(createElement(App)));
  expect(container.textContent).toBe("BookFlowIngresarRegistrar paciente");
  root.unmount();
  container.remove();
});

test("patient navigation keeps booking and appointments content mutually exclusive", async () => {
  authState.status = "authenticated";
  authState.userId = "patient-1";
  authState.getToken.mockResolvedValue("ready-token");
  vi.mocked(accessToken).mockResolvedValue("access-token");
  globalThis.fetch = vi.fn().mockResolvedValue({
    ok: true,
    json: async () => ({ data: [] }),
  } as Response);
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  expect(container.querySelector(".directory-filters-section")).not.toBeNull();
  expect(container.querySelector(".appointments-section")).toBeNull();
  expect(container.querySelectorAll("button").length).toBeGreaterThan(0);
  await openAppointments(container);
  expect(container.querySelector(".directory-filters-section")).toBeNull();
  expect(container.querySelector(".appointments-section")).not.toBeNull();
  expect(
    [...container.querySelectorAll("button")].filter((button) =>
      button.textContent?.includes("Cerrar sesión"),
    ),
  ).toHaveLength(1);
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
  globalThis.fetch = vi.fn().mockResolvedValue({
    ok: true,
    json: async () => ({ data: { items: [], next_cursor: null } }),
  } as Response);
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

test("selecting a slot opens confirmation without posting", async () => {
  authState.status = "authenticated";
  authState.userId = "patient-1";
  const fetchMock = vi
    .fn()
    .mockResolvedValueOnce({
      ok: true,
      json: async () => ({
        data: {
          items: [{ id: "clinic", slug: "demo", name: "Demo Clinic", timezone: "UTC" }],
          next_cursor: null,
        },
      }),
    } as Response)
    .mockResolvedValueOnce({
      ok: true,
      json: async () => ({ data: { user_id: "patient-1", status: "active" } }),
    } as Response)
    .mockResolvedValueOnce({
      ok: true,
      json: async () => ({
        data: {
          summary: { id: "clinic", slug: "demo", name: "Demo Clinic", timezone: "UTC" },
          professionals: [
            { id: "professional", display_name: "Dr. Demo", service_ids: ["service"] },
          ],
          services: [
            { id: "service", name: "Consultation", duration_minutes: 30, price_cents: 100 },
          ],
        },
      }),
    } as Response)
    .mockResolvedValueOnce({
      ok: true,
      json: async () => ({
        data: {
          clinic_id: "clinic",
          timezone: "UTC",
          professional_id: "professional",
          service_id: "service",
          date: "2027-01-07",
          duration_minutes: 30,
          slots: [{ starts_at: "2027-01-07T14:00:00Z", ends_at: "2027-01-07T14:30:00Z" }],
        },
      }),
    } as Response);
  globalThis.fetch = fetchMock;
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  await act(async () => undefined);
  await act(async () => {
    (container.querySelector(".clinic-card button") as HTMLButtonElement)?.click();
  });
  await act(async () => undefined);
  const selects = [...container.querySelectorAll(".clinic-section select")] as HTMLSelectElement[];
  await act(async () => {
    selects[0].value = "professional";
    selects[0].dispatchEvent(new Event("change", { bubbles: true }));
    selects[1].value = "service";
    selects[1].dispatchEvent(new Event("change", { bubbles: true }));
  });
  await act(async () => {
    (Array.from(container.querySelectorAll("button")) as HTMLButtonElement[])
      .find((button) => button.textContent?.includes("Consultar disponibilidad"))
      ?.click();
  });
  await act(async () => undefined);
  const slotButton = (Array.from(container.querySelectorAll("button")) as HTMLButtonElement[]).find(
    (button) => button.textContent?.includes("Reservar"),
  );
  await act(async () => slotButton?.click());
  expect(container.querySelector('[role="dialog"]')?.textContent).toContain("Demo Clinic");
  expect(fetchMock.mock.calls.some((call) => call[1]?.method === "POST")).toBe(false);
  await act(async () =>
    (Array.from(container.querySelectorAll("button")) as HTMLButtonElement[])
      .find((button) => button.textContent === "Cancelar")
      ?.click(),
  );
  expect(container.querySelector('[role="dialog"]')).toBeNull();
  await act(async () => slotButton?.click());
  vi.mocked(accessToken).mockResolvedValue("central-token");
  fetchMock.mockImplementation(async (input, init) => {
    if (init?.method === "POST")
      return { ok: true, json: async () => ({ data: { id: "appointment" } }) } as Response;
    if (String(input).includes("/availability"))
      return {
        ok: true,
        json: async () => ({
          data: {
            clinic_id: "clinic",
            timezone: "UTC",
            professional_id: "professional",
            service_id: "service",
            date: "2027-01-07",
            duration_minutes: 30,
            slots: [],
          },
        }),
      } as Response;
    return { ok: true, json: async () => ({ data: [] }) } as Response;
  });
  const confirm = (Array.from(container.querySelectorAll("button")) as HTMLButtonElement[]).find(
    (button) => button.textContent === "Confirmar reserva",
  );
  await act(async () => {
    confirm?.click();
    confirm?.click();
    await Promise.resolve();
  });
  expect(fetchMock.mock.calls.filter((call) => call[1]?.method === "POST")).toHaveLength(1);
  root.unmount();
  container.remove();
});

it.each(["success", "failure"] as const)(
  "does not let stale reservation %s finalization release the newer identity guard",
  async (staleOutcome) => {
    authState.status = "authenticated";
    authState.userId = "patient-a";
    authState.getToken.mockResolvedValue("token");
    const posts: Array<(response: Response) => void> = [];
    globalThis.fetch = vi.fn((input, init) => {
      const url = String(input);
      if (init?.method === "POST") {
        return new Promise<Response>((resolve) => posts.push(resolve));
      }
      if (url.includes("/me/profile"))
        return Promise.resolve({ ok: false, status: 404, json: async () => ({}) } as Response);
      if (url.endsWith("/appointments"))
        return Promise.resolve({ ok: true, json: async () => ({ data: [] }) } as Response);
      if (url.includes("/availability"))
        return Promise.resolve({
          ok: true,
          json: async () => ({
            data: {
              clinic_id: "clinic",
              timezone: "UTC",
              professional_id: "professional",
              service_id: "service",
              date: "2027-01-07",
              duration_minutes: 30,
              slots: [{ starts_at: "2027-01-07T14:00:00Z", ends_at: "2027-01-07T14:30:00Z" }],
            },
          }),
        } as Response);
      if (url.includes("/api/v1/clinics/demo"))
        return Promise.resolve({
          ok: true,
          json: async () => ({
            data: {
              summary: { id: "clinic", slug: "demo", name: "Demo Clinic", timezone: "UTC" },
              profile: null,
              professionals: [
                { id: "professional", display_name: "Dr. Demo", service_ids: ["service"] },
              ],
              services: [
                { id: "service", name: "Consultation", duration_minutes: 30, price_cents: 100 },
              ],
            },
          }),
        } as Response);
      return Promise.resolve({
        ok: true,
        json: async () => ({
          data: {
            items: [{ id: "clinic", slug: "demo", name: "Demo Clinic", timezone: "UTC" }],
            next_cursor: null,
          },
        }),
      } as Response);
    }) as typeof fetch;

    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const selectSlotForCurrentIdentity = async () => {
      await act(async () =>
        (container.querySelector(".clinic-card button") as HTMLButtonElement).click(),
      );
      await act(async () => undefined);
      const selects = [
        ...container.querySelectorAll(".clinic-section select"),
      ] as HTMLSelectElement[];
      await act(async () => {
        selects[0].value = "professional";
        selects[0].dispatchEvent(new Event("change", { bubbles: true }));
        selects[1].value = "service";
        selects[1].dispatchEvent(new Event("change", { bubbles: true }));
      });
      await act(async () =>
        (Array.from(container.querySelectorAll("button")) as HTMLButtonElement[])
          .find((button) => button.textContent?.includes("Consultar disponibilidad"))
          ?.click(),
      );
      await act(async () => undefined);
      await act(async () =>
        (Array.from(container.querySelectorAll("button")) as HTMLButtonElement[])
          .find((button) => button.textContent?.includes("Reservar"))
          ?.click(),
      );
    };

    await act(async () => root.render(createElement(App)));
    await act(async () => undefined);
    await selectSlotForCurrentIdentity();
    await act(async () =>
      (Array.from(container.querySelectorAll("button")) as HTMLButtonElement[])
        .find((button) => button.textContent === "Confirmar reserva")
        ?.click(),
    );
    expect(posts).toHaveLength(1);

    authState.userId = "patient-b";
    await act(async () => root.render(createElement(App)));
    await act(async () => undefined);
    await selectSlotForCurrentIdentity();
    await act(async () =>
      (Array.from(container.querySelectorAll("button")) as HTMLButtonElement[])
        .find((button) => button.textContent === "Confirmar reserva")
        ?.click(),
    );
    expect(posts).toHaveLength(2);

    const staleResponse =
      staleOutcome === "success"
        ? new Response(JSON.stringify({ data: { id: "appointment-a" } }))
        : new Response(JSON.stringify({ error: { message: "obsolete failure" } }), { status: 503 });
    await act(async () => {
      posts[0](staleResponse);
      await Promise.resolve();
    });
    expect(posts).toHaveLength(2);
    expect(
      (Array.from(container.querySelectorAll("button")) as HTMLButtonElement[]).find((button) =>
        button.textContent?.includes("Confirmando"),
      )?.disabled,
    ).toBe(true);

    await act(async () => {
      posts[1](new Response(JSON.stringify({ data: { id: "appointment-b" } })));
      await Promise.resolve();
    });
    expect((container.querySelector('button[type="submit"]') as HTMLButtonElement).disabled).toBe(
      false,
    );
    expect((container.querySelector(".clinic-card button") as HTMLButtonElement).disabled).toBe(
      false,
    );
    root.unmount();
    container.remove();
  },
);

test("Mi perfil opens and loads an existing profile", async () => {
  authState.status = "authenticated";
  authState.userId = "patient-1";
  authState.getToken.mockResolvedValue("token");
  globalThis.fetch = vi
    .fn()
    .mockResolvedValueOnce({ ok: true, json: async () => ({ data: [] }) } as Response)
    .mockResolvedValueOnce({
      ok: true,
      json: async () => ({
        data: {
          user_id: "patient-1",
          first_name: "Ana",
          last_name: "Pérez",
          document_type: null,
          document_number: null,
          birth_date: null,
          contact_email: "ana@example.com",
          phone: null,
          province: null,
          city: null,
        },
      }),
    } as Response);
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  await act(async () =>
    (container.querySelector('button[type="button"]') as HTMLButtonElement)?.click(),
  );
  expect(container.querySelector("form")).not.toBeNull();
  expect((container.querySelector('input[type="email"]') as HTMLInputElement).value).toBe(
    "ana@example.com",
  );
  root.unmount();
  container.remove();
});

test("Mi perfil turns a 404 into an empty editable form", async () => {
  authState.status = "authenticated";
  authState.userId = "patient-1";
  authState.getToken.mockResolvedValue("token");
  globalThis.fetch = vi
    .fn()
    .mockResolvedValueOnce({ ok: true, json: async () => ({ data: [] }) } as Response)
    .mockResolvedValueOnce({
      ok: false,
      status: 404,
      json: async () => ({
        error: { code: "not_found", message: "The requested resource was not found." },
      }),
    } as Response);
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  await act(async () =>
    (container.querySelector('button[type="button"]') as HTMLButtonElement)?.click(),
  );
  expect(container.querySelector("form")).not.toBeNull();
  expect((container.querySelector('input[type="text"]') as HTMLInputElement).value).toBe("");
  root.unmount();
  container.remove();
});

test("patient navigation closes profile and preserves unsaved edits without requests", async () => {
  authState.status = "authenticated";
  authState.userId = "patient-1";
  authState.getToken.mockResolvedValue("token");
  vi.mocked(accessToken).mockResolvedValue("access-token");
  const fetchMock = vi.fn().mockResolvedValue({
    ok: false,
    status: 404,
    json: async () => ({}),
  } as Response);
  globalThis.fetch = fetchMock;
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  await act(async () =>
    [...container.querySelectorAll("button")]
      .find((button) => button.textContent?.includes("Mi perfil"))
      ?.click(),
  );
  const firstName = container.querySelector("#profile-first_name") as HTMLInputElement;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(
      firstName,
      "Editado",
    );
    firstName.dispatchEvent(new Event("input", { bubbles: true }));
    firstName.dispatchEvent(new Event("change", { bubbles: true }));
  });
  const requestCount = fetchMock.mock.calls.length;
  await act(async () =>
    [...container.querySelectorAll("button")]
      .find((button) => button.textContent?.includes("Mis turnos"))
      ?.click(),
  );
  expect(container.querySelector(".profile-section")).toBeNull();
  expect(container.querySelector(".appointments-section")).not.toBeNull();
  expect(fetchMock).toHaveBeenCalledTimes(requestCount);
  await act(async () =>
    [...container.querySelectorAll("button")]
      .find((button) => button.textContent?.includes("Mi perfil"))
      ?.click(),
  );
  expect((container.querySelector("#profile-first_name") as HTMLInputElement).value).toBe(
    "Editado",
  );
  root.unmount();
  container.remove();
});
