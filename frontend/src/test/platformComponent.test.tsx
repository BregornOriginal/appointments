import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, expect, test, vi } from "vitest";

const api = vi.hoisted(() => ({
  getPlatformAuthority: vi.fn(),
  listAdminClinics: vi.fn(),
  listAdminClinicOwners: vi.fn(),
  listEligibleOwners: vi.fn(),
  assignClinicOwner: vi.fn(),
  revokeClinicOwner: vi.fn(),
  getAdminClinic: vi.fn(),
  createAdminClinic: vi.fn(),
  publishAdminClinic: vi.fn(),
  unpublishAdminClinic: vi.fn(),
}));
const auth = vi.hoisted(() => ({ status: "authenticated", userId: "admin-1" }));
vi.mock("../api/platformAdministration", () => api);
vi.mock("../auth/AuthProvider", () => ({ useAuth: () => ({ ...auth }) }));

import { PlatformAdministration } from "../platform/PlatformAdministration";
import { ApiError } from "../api/client";
import type {
  AdminClinic,
  ClinicOwnerMembership,
  EligibleOwner,
} from "../api/platformAdministration";

function mount(onPublicationChanged?: (clinic: AdminClinic) => Promise<void> | void) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  act(() =>
    root.render(createElement(PlatformAdministration, { ready: true, onPublicationChanged })),
  );
  return { root, container };
}
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}
function rerender(root: ReturnType<typeof createRoot>) {
  act(() => root.render(createElement(PlatformAdministration, { ready: true })));
}
function clinicCreationForm(container: ParentNode) {
  return container.querySelector("form.clinic-form") as HTMLFormElement;
}
function fillForm(container: HTMLElement) {
  const values = ["Old clinic", "old-clinic", "UTC"];
  clinicCreationForm(container)
    .querySelectorAll("input")
    .forEach((input, index) => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(
        input,
        values[index],
      );
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
    });
}
const clinic = {
  clinic_id: "clinic-1",
  name: "Central",
  slug: "central",
  timezone: "UTC",
  publication_status: "draft" as const,
  created_at: "2026-01-01T00:00:00Z",
};

beforeEach(() => {
  auth.status = "authenticated";
  auth.userId = "admin-1";
  for (const mock of Object.values(api)) mock.mockReset();
  api.getPlatformAuthority.mockResolvedValue({ user_id: "admin-1", status: "active" });
  api.listAdminClinics.mockResolvedValue({ items: [clinic], next_cursor: null });
  api.listAdminClinicOwners.mockResolvedValue({ items: [], next_cursor: null });
  api.listEligibleOwners.mockResolvedValue({ items: [], next_cursor: null });
  api.assignClinicOwner.mockResolvedValue({
    clinic_id: clinic.clinic_id,
    user_id: "owner-1",
    status: "active",
    roles: ["owner"],
  });
  api.revokeClinicOwner.mockResolvedValue(undefined);
  api.getAdminClinic.mockResolvedValue(clinic);
  api.createAdminClinic.mockResolvedValue(clinic);
  api.publishAdminClinic.mockResolvedValue({ ...clinic, publication_status: "published" });
  api.unpublishAdminClinic.mockResolvedValue(clinic);
  window.confirm = vi.fn().mockReturnValue(true);
});

test("active authority exposes administration and loads clinics", async () => {
  const { root, container } = mount();
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  expect(container.textContent).toContain("Administración");
  await act(async () => (container.querySelector("button") as HTMLButtonElement).click());
  expect(api.listAdminClinics).toHaveBeenCalledWith(50, undefined);
  expect(container.textContent).toContain("Central");
  root.unmount();
  container.remove();
});

test("clinic creation submits the exact DTO and displays draft", async () => {
  const created = {
    ...clinic,
    clinic_id: "clinic-created",
    name: "Nueva",
    slug: "nueva",
    timezone: "UTC",
    publication_status: "draft" as const,
  };
  api.createAdminClinic.mockResolvedValueOnce(created);
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () =>
      (
        Array.from(administration.querySelectorAll("button")).find(
          (button) => button.textContent === "Nueva clínica",
        ) as HTMLButtonElement
      ).click(),
    );
    const inputs = clinicCreationForm(container).querySelectorAll("input");
    for (const [index, value] of ["Nueva", "nueva", "UTC"].entries()) {
      const input = inputs[index] as HTMLInputElement;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, value);
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
    }
    await act(async () =>
      clinicCreationForm(container).dispatchEvent(
        new Event("submit", { bubbles: true, cancelable: true }),
      ),
    );
    expect(api.createAdminClinic).toHaveBeenCalledWith({
      name: "Nueva",
      slug: "nueva",
      timezone: "UTC",
    });
    expect(api.createAdminClinic).toHaveBeenCalledTimes(1);
    const article = container.querySelector("article")!;
    expect(article.textContent).toContain("Nueva");
    expect(article.textContent).toContain("Borrador");
    expect(api.publishAdminClinic).not.toHaveBeenCalled();
  } finally {
    root.unmount();
    container.remove();
  }
});

test("successful_publication_refreshes_public_catalog", async () => {
  const published = { ...clinic, publication_status: "published" as const };
  const refresh = vi.fn().mockResolvedValue(undefined);
  api.publishAdminClinic.mockResolvedValueOnce(published);
  const { root, container } = mount(refresh);
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    await act(async () =>
      (container.querySelector("article button:last-child") as HTMLButtonElement).click(),
    );
    expect(refresh).toHaveBeenCalledWith(published);
    expect(container.querySelector("article")?.textContent).toContain("Publicada");
  } finally {
    root.unmount();
    container.remove();
  }
});

test("successful_unpublication_removes_clinic_from_public_catalog", async () => {
  const published = { ...clinic, publication_status: "published" as const };
  const draft = { ...clinic, publication_status: "draft" as const };
  const refresh = vi.fn().mockResolvedValue(undefined);
  api.listAdminClinics.mockResolvedValueOnce({ items: [published], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(published);
  api.unpublishAdminClinic.mockResolvedValueOnce(draft);
  const { root, container } = mount(refresh);
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    await act(async () =>
      (container.querySelector("article button:last-child") as HTMLButtonElement).click(),
    );
    expect(refresh).toHaveBeenCalledWith(draft);
    expect(container.querySelector("article")?.textContent).toContain("Borrador");
  } finally {
    root.unmount();
    container.remove();
  }
});

test("rejected_clinic_creation_displays_validation_feedback_and_preserves_fields", async () => {
  api.createAdminClinic.mockRejectedValueOnce(new ApiError(400, "invalid_request", "invalid"));
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () =>
      (
        Array.from(administration.querySelectorAll("button")).find(
          (button) => button.textContent === "Nueva clínica",
        ) as HTMLButtonElement
      ).click(),
    );
    const values = ["Clínica inválida", "clinica-invalida", "Not/A-Timezone"];
    clinicCreationForm(administration)
      .querySelectorAll("input")
      .forEach((input, index) => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(
          input,
          values[index],
        );
        input.dispatchEvent(new Event("input", { bubbles: true }));
        input.dispatchEvent(new Event("change", { bubbles: true }));
      });
    await act(async () =>
      clinicCreationForm(administration).dispatchEvent(
        new Event("submit", { bubbles: true, cancelable: true }),
      ),
    );
    expect(container.querySelector('[role="alert"]')?.textContent).toContain("zona horaria IANA");
    expect(
      Array.from(clinicCreationForm(administration).querySelectorAll("input")).map(
        (input) => input.value,
      ),
    ).toEqual(values);
  } finally {
    root.unmount();
    container.remove();
  }
});

test("forbidden authority does not expose administration", async () => {
  api.getPlatformAuthority.mockRejectedValueOnce({ status: 403 });
  const { root, container } = mount();
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 20));
  });
  expect(container.textContent).not.toContain("Administración");
  root.unmount();
  container.remove();
});

test("stale_publication_response_cannot_modify_new_session", async () => {
  const publication = deferred<AdminClinic>();
  api.publishAdminClinic.mockReturnValueOnce(publication.promise);
  const { root, container } = mount();
  await act(async () => undefined);
  await act(async () => (container.querySelector("button") as HTMLButtonElement).click());
  await act(async () => (container.querySelector("li button") as HTMLButtonElement).click());
  await act(async () => undefined);
  await act(async () =>
    (container.querySelector("article button:last-child") as HTMLButtonElement).click(),
  );
  expect(api.publishAdminClinic).toHaveBeenCalledWith("clinic-1");
  auth.userId = "admin-2";
  api.getPlatformAuthority.mockResolvedValueOnce({ user_id: "admin-2", status: "active" });
  api.listAdminClinics.mockResolvedValueOnce({
    items: [{ ...clinic, clinic_id: "clinic-2", name: "North" }],
    next_cursor: null,
  });
  rerender(root);
  await act(async () => undefined);
  publication.resolve({ ...clinic, publication_status: "published" });
  await act(async () => undefined);
  expect(container.textContent).not.toContain("Central");
  expect(container.textContent).toContain("Administración");
  root.unmount();
  container.remove();
});

test("publication_completion_does_not_reopen_switched_clinic", async () => {
  const central = { ...clinic, clinic_id: "clinic-1", name: "Central" };
  const north = { ...clinic, clinic_id: "clinic-2", name: "North" };
  const publication = deferred<AdminClinic>();
  api.listAdminClinics.mockResolvedValueOnce({ items: [central, north], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(central).mockResolvedValueOnce(north);
  api.publishAdminClinic.mockReturnValueOnce(publication.promise);
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    const clinicButtons = administration.querySelectorAll("li button");
    await act(async () => (clinicButtons[0] as HTMLButtonElement).click());
    await act(async () => undefined);
    await act(async () =>
      (container.querySelector("article button:last-child") as HTMLButtonElement).click(),
    );
    await act(async () => (clinicButtons[1] as HTMLButtonElement).click());
    await act(async () => undefined);
    expect(container.querySelector("article h3")?.textContent).toBe("North");
    publication.resolve({ ...central, publication_status: "published" });
    await act(async () => undefined);
    expect(container.querySelector("article h3")?.textContent).toBe("North");
    expect(container.querySelector("article")?.textContent).toContain("Borrador");
  } finally {
    root.unmount();
    container.remove();
  }
});

test("stale_creation_failure_cannot_revoke_new_session_authority", async () => {
  for (const status of [403, 500]) {
    for (const mock of Object.values(api)) mock.mockReset();
    auth.status = "authenticated";
    auth.userId = "admin-1";
    api.getPlatformAuthority.mockResolvedValue({ user_id: "admin-1", status: "active" });
    api.listAdminClinics.mockResolvedValue({ items: [clinic], next_cursor: null });
    const creation = deferred<AdminClinic>();
    api.createAdminClinic.mockReturnValueOnce(creation.promise);

    const { root, container } = mount();
    try {
      await act(async () => undefined);
      const administrationA = container.querySelector('section[aria-label="Administración"]')!;
      await act(async () => (administrationA.querySelector("button") as HTMLButtonElement).click());
      await act(async () =>
        (
          Array.from(administrationA.querySelectorAll("button")).find(
            (button) => button.textContent === "Nueva clínica",
          ) as HTMLButtonElement
        ).click(),
      );
      fillForm(container);
      await act(async () =>
        clinicCreationForm(container).dispatchEvent(
          new Event("submit", { bubbles: true, cancelable: true }),
        ),
      );
      expect(api.createAdminClinic).toHaveBeenCalledTimes(1);

      auth.userId = "admin-2";
      api.getPlatformAuthority.mockResolvedValueOnce({ user_id: "admin-2", status: "active" });
      api.listAdminClinics.mockResolvedValueOnce({
        items: [{ ...clinic, clinic_id: "clinic-2", name: "North" }],
        next_cursor: null,
      });
      await act(async () => rerender(root));
      await act(async () => undefined);

      const administrationB = container.querySelector('section[aria-label="Administración"]')!;
      await act(async () => (administrationB.querySelector("button") as HTMLButtonElement).click());
      const listing = () =>
        container.querySelector('section[aria-label="Administración"] ul') as HTMLUListElement;
      expect(listing().textContent).toContain("North");
      expect(listing().textContent).not.toContain("Central");

      creation.reject(
        new ApiError(status, status === 403 ? "forbidden" : "internal_error", "old session"),
      );
      await act(async () => undefined);

      expect(container.querySelector('section[aria-label="Administración"] button')).not.toBeNull();
      expect(listing().textContent).toContain("North");
      expect(listing().textContent).not.toContain("Central");
      expect(container.textContent).not.toContain("No se pudo crear la clínica.");
      expect(container.querySelector("form.clinic-form")).toBeNull();
      expect(api.createAdminClinic).toHaveBeenCalledTimes(1);
    } finally {
      root.unmount();
      container.remove();
    }
  }
});

test("administrative_detail_forbidden_clears_authority_and_data", async () => {
  const pendingPage = deferred<{ items: AdminClinic[]; next_cursor: string | null }>();
  api.listAdminClinics
    .mockResolvedValueOnce({ items: [clinic], next_cursor: "pending-cursor" })
    .mockReturnValueOnce(pendingPage.promise);
  api.getAdminClinic.mockRejectedValueOnce(new ApiError(403, "forbidden", "No"));
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () =>
      (
        Array.from(administration.querySelectorAll("button")).find(
          (button) => button.textContent === "Nueva clínica",
        ) as HTMLButtonElement
      ).click(),
    );
    await act(async () =>
      (
        Array.from(administration.querySelectorAll("button")).find(
          (button) => button.textContent === "Siguiente página",
        ) as HTMLButtonElement
      ).click(),
    );
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    expect(container.querySelector('section[aria-label="Administración"]')).toBeNull();
    expect(container.textContent).not.toContain("Central");
    expect(container.querySelector("article")).toBeNull();
    expect(container.querySelector("form.clinic-form")).toBeNull();

    pendingPage.resolve({
      items: [{ ...clinic, clinic_id: "clinic-2", name: "North" }],
      next_cursor: null,
    });
    await act(async () => undefined);
    expect(container.querySelector('section[aria-label="Administración"]')).toBeNull();
    expect(container.textContent).not.toContain("North");
  } finally {
    root.unmount();
    container.remove();
  }
});

test("new_session_can_load_clinics_after_pending_previous_request", async () => {
  const central = { ...clinic, clinic_id: "clinic-1", name: "Central" };
  const north = { ...clinic, clinic_id: "clinic-2", name: "North" };
  const administratorA = deferred<{ items: AdminClinic[]; next_cursor: string | null }>();
  const administratorB = deferred<{ items: AdminClinic[]; next_cursor: string | null }>();
  api.listAdminClinics
    .mockReturnValueOnce(administratorA.promise)
    .mockReturnValueOnce(administratorB.promise);

  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administrationA = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administrationA.querySelector("button") as HTMLButtonElement).click());
    expect(api.listAdminClinics).toHaveBeenNthCalledWith(1, 50, undefined);

    auth.userId = "admin-2";
    api.getPlatformAuthority.mockResolvedValueOnce({ user_id: "admin-2", status: "active" });
    await act(async () => rerender(root));
    await act(async () => undefined);

    const administrationB = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administrationB.querySelector("button") as HTMLButtonElement).click());
    expect(api.listAdminClinics).toHaveBeenNthCalledWith(2, 50, undefined);

    administratorB.resolve({ items: [north], next_cursor: null });
    await act(async () => undefined);
    const listing = () =>
      container.querySelector('section[aria-label="Administración"] ul') as HTMLUListElement;
    expect(listing().textContent).toContain("North");
    expect(container.querySelector('[role="status"]')?.textContent ?? "").not.toContain(
      "Cargando clínicas",
    );

    administratorA.resolve({ items: [central], next_cursor: null });
    await act(async () => undefined);
    expect(listing().textContent).toContain("North");
    expect(listing().textContent).not.toContain("Central");
    expect(container.querySelector('section[aria-label="Administración"] button')).not.toBeNull();
    expect(api.listAdminClinics).toHaveBeenCalledTimes(2);
  } finally {
    root.unmount();
    container.remove();
  }
});

test("latest_clinic_selection_wins_when_detail_responses_arrive_out_of_order", async () => {
  const central = { ...clinic, clinic_id: "clinic-1", name: "Central" };
  const north = { ...clinic, clinic_id: "clinic-2", name: "North" };
  const centralDetail = deferred<AdminClinic>();
  const northDetail = deferred<AdminClinic>();
  const returningCentralDetail = deferred<AdminClinic>();
  api.listAdminClinics.mockResolvedValueOnce({
    items: [central, north],
    next_cursor: null,
  });
  api.getAdminClinic
    .mockReturnValueOnce(centralDetail.promise)
    .mockReturnValueOnce(northDetail.promise)
    .mockReturnValueOnce(returningCentralDetail.promise);

  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    const buttons = administration.querySelectorAll("li button");

    await act(async () => (buttons[0] as HTMLButtonElement).click());
    expect(api.getAdminClinic).toHaveBeenNthCalledWith(1, "clinic-1");
    await act(async () => (buttons[1] as HTMLButtonElement).click());
    expect(api.getAdminClinic).toHaveBeenNthCalledWith(2, "clinic-2");

    northDetail.resolve(north);
    await act(async () => undefined);
    expect(container.querySelector("article h3")?.textContent).toBe("North");

    centralDetail.resolve(central);
    await act(async () => undefined);
    const article = container.querySelector("article")!;
    expect(article.querySelector("h3")?.textContent).toBe("North");
    expect(article.textContent).not.toContain("Central");

    await act(async () => (buttons[0] as HTMLButtonElement).click());
    expect(api.getAdminClinic).toHaveBeenNthCalledWith(3, "clinic-1");
    await act(async () => (container.querySelector("article button") as HTMLButtonElement).click());
    expect(container.querySelector("article")).toBeNull();

    returningCentralDetail.resolve(central);
    await act(async () => undefined);
    expect(container.querySelector("article")).toBeNull();
    expect(administration.querySelector("ul")).not.toBeNull();
  } finally {
    root.unmount();
    container.remove();
  }
});

test("failed_next_page_retries_the_exact_failed_cursor", async () => {
  const central = { ...clinic, clinic_id: "clinic-1", name: "Central" };
  const north = { ...clinic, clinic_id: "clinic-2", name: "North" };
  api.listAdminClinics
    .mockResolvedValueOnce({ items: [central], next_cursor: "opaque-cursor" })
    .mockRejectedValueOnce(new ApiError(500, "internal_error", "temporary failure"))
    .mockResolvedValueOnce({ items: [north], next_cursor: null });

  const { root, container } = mount();
  await act(async () => undefined);
  const administration = container.querySelector('section[aria-label="Administración"]')!;
  await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
  const listing = () => administration.querySelector("ul")!;
  expect(listing().textContent).toContain("Central");
  expect(api.listAdminClinics).toHaveBeenNthCalledWith(1, 50, undefined);

  await act(async () =>
    (
      Array.from(administration.querySelectorAll("button")).find(
        (button) => button.textContent === "Siguiente página",
      ) as HTMLButtonElement
    ).click(),
  );
  expect(api.listAdminClinics).toHaveBeenNthCalledWith(2, 50, "opaque-cursor");
  await act(async () => undefined);
  expect(listing().textContent).toContain("Central");
  expect(administration.textContent).toContain("Reintentar");

  await act(async () =>
    (
      Array.from(administration.querySelectorAll("button")).find(
        (button) => button.textContent === "Reintentar",
      ) as HTMLButtonElement
    ).click(),
  );
  expect(api.listAdminClinics).toHaveBeenNthCalledWith(3, 50, "opaque-cursor");
  await act(async () => undefined);
  const listingText = listing().textContent ?? "";
  expect(listingText).toContain("Central");
  expect(listingText).toContain("North");
  expect((listingText.match(/Central/g) ?? []).length).toBe(1);
  expect((listingText.match(/North/g) ?? []).length).toBe(1);
  expect(administration.textContent).not.toContain("Siguiente página");
  root.unmount();
  container.remove();
});

test("clinic_publication_requires_confirmation_and_uses_persisted_response", async () => {
  const originalConfirm = window.confirm;
  const draft = { ...clinic, publication_status: "draft" as const };
  const published = { ...draft, publication_status: "published" as const };
  api.listAdminClinics.mockResolvedValueOnce({ items: [draft], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(draft);
  api.publishAdminClinic
    .mockRejectedValueOnce(new ApiError(409, "owner_required", "Owner required"))
    .mockResolvedValueOnce(published);
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    const article = () => container.querySelector("article")!;
    expect(article().textContent).toContain("Borrador");

    window.confirm = vi.fn().mockReturnValue(false);
    await act(async () =>
      (
        Array.from(article().querySelectorAll("button")).find(
          (button) => button.textContent === "Publicar clínica",
        ) as HTMLButtonElement
      ).click(),
    );
    expect(api.publishAdminClinic).not.toHaveBeenCalled();

    (window.confirm as ReturnType<typeof vi.fn>).mockReturnValue(true);
    await act(async () =>
      (
        Array.from(article().querySelectorAll("button")).find(
          (button) => button.textContent === "Publicar clínica",
        ) as HTMLButtonElement
      ).click(),
    );
    expect(api.publishAdminClinic).toHaveBeenNthCalledWith(1, "clinic-1");
    await act(async () => undefined);
    expect(article().textContent).toContain("Borrador");
    expect(container.textContent).toContain("La clínica necesita un Owner activo para publicarse.");

    await act(async () =>
      (
        Array.from(article().querySelectorAll("button")).find(
          (button) => button.textContent === "Publicar clínica",
        ) as HTMLButtonElement
      ).click(),
    );
    expect(api.publishAdminClinic).toHaveBeenNthCalledWith(2, "clinic-1");
    await act(async () => undefined);
    expect(article().textContent).toContain("Publicada");
    expect(article().textContent).not.toContain("Borrador");
    expect(article().textContent).toContain("Despublicar clínica");
    expect(administration.querySelector("li")?.textContent).toContain("Publicada");
    expect(api.publishAdminClinic).toHaveBeenCalledTimes(2);
  } finally {
    window.confirm = originalConfirm;
    root.unmount();
    container.remove();
  }
});

test("clinic_unpublication_warns_about_existing_appointments", async () => {
  const originalConfirm = window.confirm;
  const published = { ...clinic, publication_status: "published" as const };
  const draft = { ...published, publication_status: "draft" as const };
  api.listAdminClinics.mockResolvedValueOnce({ items: [published], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(published);
  api.unpublishAdminClinic.mockResolvedValueOnce(draft);
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    const article = () => container.querySelector("article")!;
    expect(article().textContent).toContain("Publicada");

    window.confirm = vi.fn().mockReturnValue(false);
    await act(async () =>
      (
        Array.from(article().querySelectorAll("button")).find(
          (button) => button.textContent === "Despublicar clínica",
        ) as HTMLButtonElement
      ).click(),
    );
    expect(window.confirm).toHaveBeenCalledWith(
      expect.stringContaining("Los turnos existentes se conservarán."),
    );
    expect(api.unpublishAdminClinic).not.toHaveBeenCalled();

    (window.confirm as ReturnType<typeof vi.fn>).mockReturnValue(true);
    await act(async () =>
      (
        Array.from(article().querySelectorAll("button")).find(
          (button) => button.textContent === "Despublicar clínica",
        ) as HTMLButtonElement
      ).click(),
    );
    expect(api.unpublishAdminClinic).toHaveBeenCalledWith("clinic-1");
    await act(async () => undefined);
    expect(article().textContent).toContain("Borrador");
    expect(article().textContent).toContain("Publicar clínica");
    expect(article().textContent).not.toContain("Despublicar clínica");
    expect(administration.querySelector("li")?.textContent).toContain("Borrador");
    expect(api.unpublishAdminClinic).toHaveBeenCalledTimes(1);
  } finally {
    window.confirm = originalConfirm;
    root.unmount();
    container.remove();
  }
});

test("selected_clinic_loads_active_owners_with_complete_roles", async () => {
  const north = { ...clinic, clinic_id: "clinic-2", name: "North" };
  api.listAdminClinics.mockResolvedValueOnce({ items: [north], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(north);
  api.listAdminClinicOwners.mockResolvedValueOnce({
    items: [
      {
        clinic_id: "clinic-2",
        user_id: "owner-1",
        status: "active",
        roles: ["owner", "secretary", "professional"],
      },
    ],
    next_cursor: null,
  });
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    expect(api.listAdminClinicOwners).toHaveBeenCalledWith("clinic-2", 50);
    const panel = container.querySelector('section[aria-label="Propietarios activos"]')!;
    expect(panel.textContent).toContain("owner-1");
    expect(panel.textContent).toContain("Propietario");
    expect(panel.textContent).toContain("Secretaría");
    expect(panel.textContent).toContain("Profesional");
  } finally {
    root.unmount();
    container.remove();
  }
});

test("eligible_owner_discovery_filters_and_paginates", async () => {
  const eligibleA = { user_id: "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa" };
  const eligibleB = { user_id: "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb" };
  api.listAdminClinics.mockResolvedValueOnce({ items: [clinic], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(clinic);
  api.listAdminClinicOwners.mockResolvedValueOnce({ items: [], next_cursor: null });
  api.listEligibleOwners
    .mockResolvedValueOnce({ items: [eligibleA], next_cursor: "eligible-cursor" })
    .mockResolvedValueOnce({ items: [eligibleB], next_cursor: null });
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    const discovery = container.querySelector('section[aria-label="Buscar usuarios elegibles"]')!;
    const input = discovery.querySelector("input") as HTMLInputElement;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, "AaB");
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
    await act(async () =>
      (
        Array.from(discovery.querySelectorAll("button")).find(
          (button) => button.textContent === "Buscar",
        ) as HTMLButtonElement
      ).click(),
    );
    await act(async () => undefined);
    expect(api.listEligibleOwners).toHaveBeenNthCalledWith(1, 50, undefined, "aab");
    expect(discovery.textContent).toContain(eligibleA.user_id);
    await act(async () =>
      (
        Array.from(discovery.querySelectorAll("button")).find(
          (button) => button.textContent === "Siguiente página de usuarios",
        ) as HTMLButtonElement
      ).click(),
    );
    await act(async () => undefined);
    expect(api.listEligibleOwners).toHaveBeenNthCalledWith(2, 50, "eligible-cursor", "aab");
    expect(discovery.textContent).toContain(eligibleB.user_id);
    expect((discovery.textContent?.match(new RegExp(eligibleA.user_id, "g")) ?? []).length).toBe(1);
    expect((discovery.textContent?.match(new RegExp(eligibleB.user_id, "g")) ?? []).length).toBe(1);
    expect(discovery.textContent).not.toContain("Siguiente página de usuarios");
  } finally {
    root.unmount();
    container.remove();
  }
});

test("switching_clinics_ignores_stale_owner_response", async () => {
  const central = { ...clinic, clinic_id: "clinic-1", name: "Central" };
  const north = { ...clinic, clinic_id: "clinic-2", name: "North" };
  const centralOwners = deferred<{ items: ClinicOwnerMembership[]; next_cursor: string | null }>();
  const northOwners = deferred<{ items: ClinicOwnerMembership[]; next_cursor: string | null }>();
  api.listAdminClinics.mockResolvedValueOnce({ items: [central, north], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(central).mockResolvedValueOnce(north);
  api.listAdminClinicOwners
    .mockReturnValueOnce(centralOwners.promise)
    .mockReturnValueOnce(northOwners.promise);
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    const clinicButtons = administration.querySelectorAll("li button");
    await act(async () => (clinicButtons[0] as HTMLButtonElement).click());
    await act(async () => undefined);
    await act(async () => (clinicButtons[1] as HTMLButtonElement).click());
    const northOwner = {
      clinic_id: "clinic-2",
      user_id: "north-owner",
      status: "active",
      roles: ["owner"],
    };
    const centralOwner = {
      clinic_id: "clinic-1",
      user_id: "central-owner",
      status: "active",
      roles: ["owner"],
    };
    northOwners.resolve({ items: [northOwner], next_cursor: null });
    await act(async () => undefined);
    centralOwners.resolve({ items: [centralOwner], next_cursor: null });
    await act(async () => undefined);
    const panel = container.querySelector('section[aria-label="Propietarios activos"]')!;
    expect(panel.textContent).toContain("north-owner");
    expect(panel.textContent).not.toContain("central-owner");
  } finally {
    root.unmount();
    container.remove();
  }
});

test("ownership_forbidden_clears_administrative_access", async () => {
  api.listAdminClinics.mockResolvedValueOnce({ items: [clinic], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(clinic);
  api.listAdminClinicOwners.mockRejectedValueOnce(new ApiError(403, "forbidden", "No"));
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    expect(container.querySelector('section[aria-label="Administración"]')).toBeNull();
    expect(container.textContent).not.toContain("Central");
    expect(container.querySelector("article")).toBeNull();
  } finally {
    root.unmount();
    container.remove();
  }
});

test("owner_assignment_uses_selected_clinic_and_persisted_membership", async () => {
  const owner = {
    clinic_id: "clinic-1",
    user_id: "owner-1",
    status: "active",
    roles: ["owner", "secretary"],
  };
  api.listAdminClinicOwners
    .mockResolvedValueOnce({ items: [], next_cursor: null })
    .mockResolvedValueOnce({ items: [owner], next_cursor: null });
  api.listEligibleOwners.mockResolvedValueOnce({
    items: [{ user_id: "owner-1" }],
    next_cursor: null,
  });
  api.assignClinicOwner.mockResolvedValueOnce(owner);
  const originalConfirm = window.confirm;
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    const discovery = container.querySelector('section[aria-label="Buscar usuarios elegibles"]')!;
    await act(async () => (discovery.querySelector("button") as HTMLButtonElement).click());
    await act(async () => undefined);
    const assignButton = Array.from(discovery.querySelectorAll("button")).find(
      (button) => button.textContent === "Asignar propietario",
    ) as HTMLButtonElement;
    window.confirm = vi.fn().mockReturnValue(false);
    await act(async () => assignButton.click());
    expect(api.assignClinicOwner).not.toHaveBeenCalled();
    (window.confirm as ReturnType<typeof vi.fn>).mockReturnValue(true);
    await act(async () => assignButton.click());
    expect(api.assignClinicOwner).toHaveBeenCalledWith("clinic-1", "owner-1");
    await act(async () => undefined);
    const panel = container.querySelector('section[aria-label="Propietarios activos"]')!;
    expect(panel.textContent).toContain("owner-1");
    expect(panel.textContent).toContain("Secretaría");
    expect(container.textContent).toContain("Propietario asignado correctamente.");
    expect(api.assignClinicOwner).toHaveBeenCalledTimes(1);
    expect(api.publishAdminClinic).not.toHaveBeenCalled();
  } finally {
    window.confirm = originalConfirm;
    root.unmount();
    container.remove();
  }
});

test("owner_revocation_handles_last_owner_conflict_and_success", async () => {
  const first = {
    clinic_id: "clinic-1",
    user_id: "owner-1",
    status: "active",
    roles: ["owner"],
  };
  const second = { ...first, user_id: "owner-2", roles: ["owner", "professional"] };
  api.listAdminClinicOwners
    .mockResolvedValueOnce({ items: [first, second], next_cursor: null })
    .mockResolvedValueOnce({ items: [second], next_cursor: null });
  api.revokeClinicOwner
    .mockRejectedValueOnce(new ApiError(409, "last_active_owner", "conflict"))
    .mockResolvedValueOnce(undefined);
  const originalConfirm = window.confirm;
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    const panel = container.querySelector('section[aria-label="Propietarios activos"]')!;
    const revoke = () =>
      Array.from(panel.querySelectorAll("button")).find(
        (button) => button.textContent === "Revocar propietario",
      ) as HTMLButtonElement;
    window.confirm = vi.fn().mockReturnValue(true);
    await act(async () => revoke().click());
    await act(async () => undefined);
    expect(panel.textContent).toContain("owner-1");
    expect(container.textContent).toContain(
      "No se pudo revocar el propietario por un conflicto de estado.",
    );
    await act(async () => revoke().click());
    expect(api.revokeClinicOwner).toHaveBeenNthCalledWith(2, "clinic-1", "owner-1");
    await act(async () => undefined);
    expect(panel.textContent).not.toContain("owner-1");
    expect(panel.textContent).toContain("owner-2");
    expect(container.textContent).not.toContain("Despublicar clínica");
    expect(api.revokeClinicOwner).toHaveBeenCalledTimes(2);
    expect(api.unpublishAdminClinic).not.toHaveBeenCalled();
  } finally {
    window.confirm = originalConfirm;
    root.unmount();
    container.remove();
  }
});

test("stale_ownership_forbidden_cannot_revoke_new_session", async () => {
  const central = { ...clinic, clinic_id: "clinic-1", name: "Central" };
  const north = { ...clinic, clinic_id: "clinic-2", name: "North" };
  const oldOwners = deferred<{ items: ClinicOwnerMembership[]; next_cursor: string | null }>();
  api.listAdminClinics
    .mockResolvedValueOnce({ items: [central], next_cursor: null })
    .mockResolvedValueOnce({ items: [north], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(central).mockResolvedValueOnce(north);
  api.listAdminClinicOwners.mockReturnValueOnce(oldOwners.promise).mockResolvedValueOnce({
    items: [{ clinic_id: "clinic-2", user_id: "north-owner", status: "active", roles: ["owner"] }],
    next_cursor: null,
  });
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    let administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    auth.userId = "admin-2";
    api.getPlatformAuthority.mockResolvedValueOnce({ user_id: "admin-2", status: "active" });
    await act(async () => rerender(root));
    await act(async () => undefined);
    administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    oldOwners.reject(new ApiError(403, "forbidden", "old session"));
    await act(async () => undefined);
    expect(container.querySelector('section[aria-label="Administración"]')).not.toBeNull();
    expect(container.querySelector("article")?.textContent).toContain("North");
    expect(
      container.querySelector('section[aria-label="Propietarios activos"]')?.textContent,
    ).toContain("north-owner");
    expect(container.textContent).not.toContain("No se pudieron cargar los propietarios.");
  } finally {
    root.unmount();
    container.remove();
  }
});

test("pending_owner_assignment_cannot_modify_another_clinic", async () => {
  const central = { ...clinic, clinic_id: "clinic-1", name: "Central" };
  const north = { ...clinic, clinic_id: "clinic-2", name: "North" };
  const assignment = deferred<ClinicOwnerMembership>();
  api.listAdminClinics.mockResolvedValueOnce({ items: [central, north], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(central).mockResolvedValueOnce(north);
  api.listAdminClinicOwners
    .mockResolvedValueOnce({ items: [], next_cursor: null })
    .mockResolvedValueOnce({
      items: [
        { clinic_id: "clinic-2", user_id: "north-owner", status: "active", roles: ["owner"] },
      ],
      next_cursor: null,
    });
  api.listEligibleOwners.mockResolvedValueOnce({
    items: [{ user_id: "old-owner" }],
    next_cursor: null,
  });
  api.assignClinicOwner.mockReturnValueOnce(assignment.promise);
  const originalConfirm = window.confirm;
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    const clinicButtons = administration.querySelectorAll("li button");
    await act(async () => (clinicButtons[0] as HTMLButtonElement).click());
    await act(async () => undefined);
    const discovery = container.querySelector('section[aria-label="Buscar usuarios elegibles"]')!;
    await act(async () => (discovery.querySelector("button") as HTMLButtonElement).click());
    await act(async () => undefined);
    window.confirm = vi.fn().mockReturnValue(true);
    await act(async () =>
      (
        Array.from(discovery.querySelectorAll("button")).find(
          (button) => button.textContent === "Asignar propietario",
        ) as HTMLButtonElement
      ).click(),
    );
    await act(async () => (clinicButtons[1] as HTMLButtonElement).click());
    await act(async () => undefined);
    assignment.resolve({
      clinic_id: "clinic-1",
      user_id: "old-owner",
      status: "active",
      roles: ["owner"],
    });
    await act(async () => undefined);
    expect(container.querySelector("article")?.textContent).toContain("North");
    expect(
      container.querySelector('section[aria-label="Propietarios activos"]')?.textContent,
    ).toContain("north-owner");
    expect(
      container.querySelector('section[aria-label="Propietarios activos"]')?.textContent,
    ).not.toContain("old-owner");
    expect(api.listAdminClinicOwners).toHaveBeenCalledTimes(2);
  } finally {
    window.confirm = originalConfirm;
    root.unmount();
    container.remove();
  }
});

test("switching_clinics_clears_discovery_and_ignores_pending_search", async () => {
  const central = { ...clinic, clinic_id: "clinic-1", name: "Central" };
  const north = { ...clinic, clinic_id: "clinic-2", name: "North" };
  const pendingSearch = deferred<{ items: EligibleOwner[]; next_cursor: string | null }>();
  api.listAdminClinics.mockResolvedValueOnce({ items: [central, north], next_cursor: null });
  api.getAdminClinic.mockResolvedValueOnce(central).mockResolvedValueOnce(north);
  api.listAdminClinicOwners
    .mockResolvedValueOnce({ items: [], next_cursor: null })
    .mockResolvedValueOnce({
      items: [
        { clinic_id: "clinic-2", user_id: "north-owner", status: "active", roles: ["owner"] },
      ],
      next_cursor: null,
    });
  api.listEligibleOwners
    .mockResolvedValueOnce({ items: [{ user_id: "central-result" }], next_cursor: null })
    .mockReturnValueOnce(pendingSearch.promise);
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    const clinics = administration.querySelectorAll("li button");
    await act(async () => (clinics[0] as HTMLButtonElement).click());
    await act(async () => undefined);
    let discovery = container.querySelector('section[aria-label="Buscar usuarios elegibles"]')!;
    const input = discovery.querySelector("input") as HTMLInputElement;
    await act(async () => {
      input.value = "a";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
      (discovery.querySelector("button") as HTMLButtonElement).click();
    });
    await act(async () => undefined);
    expect(discovery.textContent).toContain("central-result");
    await act(async () => {
      input.value = "b";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new Event("change", { bubbles: true }));
      (discovery.querySelector("button") as HTMLButtonElement).click();
    });
    await act(async () => (clinics[1] as HTMLButtonElement).click());
    await act(async () => undefined);
    pendingSearch.resolve({ items: [{ user_id: "stale-result" }], next_cursor: null });
    await act(async () => undefined);
    discovery = container.querySelector('section[aria-label="Buscar usuarios elegibles"]')!;
    expect(discovery.textContent).not.toContain("central-result");
    expect(discovery.textContent).not.toContain("stale-result");
    expect(
      container.querySelector('section[aria-label="Propietarios activos"]')?.textContent,
    ).toContain("north-owner");
  } finally {
    root.unmount();
    container.remove();
  }
});

test("ownership_discovery_retries_exact_failed_cursor_and_prefix", async () => {
  const first = { user_id: "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa" };
  const second = { user_id: "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaab" };
  api.listAdminClinicOwners.mockResolvedValueOnce({ items: [], next_cursor: null });
  api.listEligibleOwners
    .mockResolvedValueOnce({ items: [first], next_cursor: "opaque-owner-cursor" })
    .mockRejectedValueOnce(new ApiError(500, "internal_error", "temporary"))
    .mockResolvedValueOnce({ items: [second], next_cursor: null });
  const { root, container } = mount();
  try {
    await act(async () => undefined);
    const administration = container.querySelector('section[aria-label="Administración"]')!;
    await act(async () => (administration.querySelector("button") as HTMLButtonElement).click());
    await act(async () => (administration.querySelector("li button") as HTMLButtonElement).click());
    await act(async () => undefined);
    const discovery = container.querySelector('section[aria-label="Buscar usuarios elegibles"]')!;
    const input = discovery.querySelector("input") as HTMLInputElement;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, "AAaA");
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
    await act(async () => (discovery.querySelector("button") as HTMLButtonElement).click());
    await act(async () => undefined);
    expect(api.listEligibleOwners).toHaveBeenNthCalledWith(1, 50, undefined, "aaaa");
    await act(async () =>
      (
        Array.from(discovery.querySelectorAll("button")).find(
          (button) => button.textContent === "Siguiente página de usuarios",
        ) as HTMLButtonElement
      ).click(),
    );
    await act(async () => undefined);
    expect(discovery.textContent).toContain(first.user_id);
    expect(discovery.textContent).toContain("Reintentar búsqueda");
    await act(async () =>
      (
        Array.from(discovery.querySelectorAll("button")).find(
          (button) => button.textContent === "Reintentar búsqueda",
        ) as HTMLButtonElement
      ).click(),
    );
    expect(api.listEligibleOwners).toHaveBeenNthCalledWith(3, 50, "opaque-owner-cursor", "aaaa");
    await act(async () => undefined);
    expect(discovery.textContent).toContain(first.user_id);
    expect(discovery.textContent).toContain(second.user_id);
    expect((discovery.textContent?.match(new RegExp(first.user_id, "g")) ?? []).length).toBe(1);
    expect((discovery.textContent?.match(new RegExp(second.user_id, "g")) ?? []).length).toBe(1);
    expect(discovery.textContent).not.toContain("Reintentar búsqueda");
    expect(discovery.textContent).not.toContain("Siguiente página de usuarios");
  } finally {
    root.unmount();
    container.remove();
  }
});
