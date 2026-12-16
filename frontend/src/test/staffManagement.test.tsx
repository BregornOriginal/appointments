import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { beforeEach, describe, expect, test, vi } from "vitest";

const api = vi.hoisted(() => ({
  listClinicMemberships: vi.fn(),
  saveClinicMembership: vi.fn(),
  listProfessionals: vi.fn(),
  getProfessionalAccount: vi.fn(),
  linkProfessionalAccount: vi.fn(),
  unlinkProfessionalAccount: vi.fn(),
}));
const context = vi.hoisted(() => ({
  selectedClinicId: "clinic-a",
  refresh: vi.fn(),
  capabilities: {
    listMemberships: true,
    manageMemberships: true,
    manageAccountLinkage: true,
  },
}));
vi.mock("../api/client", async () => {
  const actual = await vi.importActual<typeof import("../api/client")>("../api/client");
  return { ...actual, ...api };
});
vi.mock("../operational/OperationalClinicContext", () => ({
  useOperationalClinic: () => context,
}));
vi.mock("../auth/AuthProvider", () => ({ useAuth: () => ({ userId: "actor-user" }) }));

import { ProfessionalAccountManagement, StaffManagement } from "../operational/StaffManagement";

const owner = {
  clinic_id: "clinic-a",
  user_id: "00000000-0000-0000-0000-000000000001",
  status: "active",
  roles: ["owner"],
};
const secretary = {
  clinic_id: "clinic-a",
  user_id: "00000000-0000-0000-0000-000000000002",
  status: "active",
  roles: ["secretary", "professional"],
};
const professional = {
  professional_id: "professional-a",
  clinic_id: "clinic-a",
  name: "Dr. Álvarez",
  active: true,
};
function mount(element: React.ReactElement): { root: Root; container: HTMLDivElement } {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  act(() => root.render(element));
  return { root, container };
}
function select(container: HTMLElement, label: string, value: string) {
  const element = [...container.querySelectorAll("label")]
    .find((item) => item.textContent?.includes(label))
    ?.querySelector("select") as HTMLSelectElement;
  Object.getOwnPropertyDescriptor(Object.getPrototypeOf(element), "value")?.set?.call(
    element,
    value,
  );
  element.dispatchEvent(new Event("change", { bubbles: true }));
}

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  context.capabilities = {
    listMemberships: true,
    manageMemberships: true,
    manageAccountLinkage: true,
  };
  api.listClinicMemberships.mockResolvedValue([owner, secretary]);
  api.saveClinicMembership.mockResolvedValue({
    ...secretary,
    status: "active",
    roles: ["professional"],
  });
  api.listProfessionals.mockResolvedValue({ items: [professional], next_cursor: null });
  api.getProfessionalAccount.mockResolvedValue({
    clinic_id: "clinic-a",
    professional_id: "professional-a",
    user_id: null,
  });
  api.linkProfessionalAccount.mockResolvedValue({
    clinic_id: "clinic-a",
    professional_id: "professional-a",
    user_id: "00000000-0000-0000-0000-000000000002",
  });
  api.unlinkProfessionalAccount.mockResolvedValue(undefined);
  vi.spyOn(window, "confirm").mockReturnValue(true);
});

describe("staff and professional account management", () => {
  test("lists exact UserIds and sends complete membership replacement payload", async () => {
    const mounted = mount(<StaffManagement />);
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("00000000-0000-0000-0000-000000000001");
    expect(mounted.container.textContent).toContain("Propietario protegido");
    await act(async () => {
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("00000000-0000-0000-0000-000000000002"))
        ?.click();
    });
    await act(async () => select(mounted.container, "Estado", "active"));
    await act(async () => {
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("Guardar membresía"))
        ?.click();
    });
    expect(api.saveClinicMembership).toHaveBeenCalledWith(
      "clinic-a",
      "00000000-0000-0000-0000-000000000002",
      {
        status: "active",
        roles: ["secretary", "professional"],
      },
    );
    await act(async () => mounted.root.unmount());
  });

  test("secretary listing is read-only and does not expose mutation controls", async () => {
    context.capabilities = {
      listMemberships: true,
      manageMemberships: false,
      manageAccountLinkage: false,
    };
    const mounted = mount(<StaffManagement />);
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("00000000-0000-0000-0000-000000000002");
    expect(mounted.container.textContent).not.toContain("Guardar membresía");
    expect(api.saveClinicMembership).not.toHaveBeenCalled();
    await act(async () => mounted.root.unmount());
  });

  test("inactive membership submits an explicit empty role replacement", async () => {
    const mounted = mount(<StaffManagement />);
    await act(async () => undefined);
    await act(async () => {
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("00000000-0000-0000-0000-000000000002"))
        ?.click();
    });
    await act(async () => select(mounted.container, "Estado", "inactive"));
    await act(async () => {
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("Guardar membresía"))
        ?.click();
    });
    expect(api.saveClinicMembership).toHaveBeenCalledWith(
      "clinic-a",
      "00000000-0000-0000-0000-000000000002",
      { status: "inactive", roles: [] },
    );
    await act(async () => mounted.root.unmount());
  });

  test("active membership without roles is rejected before the API request", async () => {
    const mounted = mount(<StaffManagement />);
    await act(async () => undefined);
    await act(async () => {
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("00000000-0000-0000-0000-000000000002"))
        ?.click();
    });
    const roleCheckboxes = [...mounted.container.querySelectorAll('input[type="checkbox"]')];
    await act(async () =>
      roleCheckboxes.forEach((checkbox) => (checkbox as HTMLInputElement).click()),
    );
    await act(async () => {
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("Guardar membresía"))
        ?.click();
    });
    expect(api.saveClinicMembership).not.toHaveBeenCalled();
    expect(mounted.container.textContent).toContain("Seleccioná al menos un rol");
    await act(async () => mounted.root.unmount());
  });

  test("loads eligible memberships and links an unlinked professional", async () => {
    const mounted = mount(<ProfessionalAccountManagement />);
    await act(async () => undefined);
    await act(async () => select(mounted.container, "Professional", "professional-a"));
    await act(async () => undefined);
    await act(async () => undefined);
    expect(api.getProfessionalAccount).toHaveBeenCalledWith("clinic-a", "professional-a");
    await act(async () =>
      select(
        mounted.container,
        "Membresía profesional activa",
        "00000000-0000-0000-0000-000000000002",
      ),
    );
    await act(async () => undefined);
    await act(async () => {
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("Vincular cuenta"))
        ?.click();
    });
    expect(api.linkProfessionalAccount).toHaveBeenCalledWith(
      "clinic-a",
      "professional-a",
      "00000000-0000-0000-0000-000000000002",
    );
    await act(async () => mounted.root.unmount());
  });

  test("unauthorized users issue no administrative linkage request", async () => {
    context.capabilities = {
      listMemberships: false,
      manageMemberships: false,
      manageAccountLinkage: false,
    };
    const mounted = mount(<ProfessionalAccountManagement />);
    await act(async () => undefined);
    expect(api.listProfessionals).not.toHaveBeenCalled();
    expect(api.getProfessionalAccount).not.toHaveBeenCalled();
    await act(async () => mounted.root.unmount());
  });

  test("staff and linkage views share the verified clinic integration boundary", async () => {
    const mounted = mount(
      <>
        <StaffManagement />
        <ProfessionalAccountManagement />
      </>,
    );
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("Personal");
    expect(mounted.container.textContent).toContain("Vinculación de cuenta profesional");
    expect(api.listClinicMemberships).toHaveBeenCalledWith("clinic-a");
    expect(api.listProfessionals).toHaveBeenCalledWith("clinic-a", undefined);
    await act(async () => mounted.root.unmount());
  });
});
