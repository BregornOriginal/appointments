import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { beforeEach, describe, expect, test, vi } from "vitest";

const authState = vi.hoisted(() => ({
  status: "authenticated" as "authenticated" | "anonymous",
  userId: "user-1" as string | undefined,
  logout: vi.fn(),
  getToken: vi.fn().mockResolvedValue("token"),
}));
const api = vi.hoisted(() => ({
  listMyMemberships: vi.fn(),
  getManagementClinic: vi.fn(),
  getOwnProfessional: vi.fn(),
  listClinicMemberships: vi.fn(),
  saveClinicMembership: vi.fn(),
  listProfessionals: vi.fn(),
  getProfessionalAccount: vi.fn(),
  linkProfessionalAccount: vi.fn(),
  unlinkProfessionalAccount: vi.fn(),
}));
vi.mock("../auth/AuthProvider", () => ({ useAuth: () => authState }));
vi.mock("../api/client", async () => {
  const actual = await vi.importActual<typeof import("../api/client")>("../api/client");
  return { ...actual, ...api };
});
vi.mock("../auth/authClient", () => ({
  accessToken: vi.fn().mockResolvedValue("token"),
  invalidateSessionIfCurrent: vi.fn(),
}));

import {
  OperationalClinicProvider,
  useOperationalClinic,
} from "../operational/OperationalClinicContext";
import { OperationalWorkspace } from "../operational/OperationalWorkspace";
import { ApiError } from "../api/client";

const membership = (clinic_id: string, roles: string[], status = "active") => ({
  clinic_id,
  user_id: "user-1",
  roles,
  status,
});
const clinic = (id: string) => ({
  id,
  name: `Clinic ${id}`,
  slug: id,
  timezone: "UTC",
  publication_status: "published" as const,
});

function mount(child = <OperationalWorkspace />): { root: Root; container: HTMLDivElement } {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  act(() => root.render(createElement(OperationalClinicProvider, null, child)));
  return { root, container };
}

beforeEach(() => {
  authState.status = "authenticated";
  authState.userId = "user-1";
  authState.getToken.mockResolvedValue("token");
  api.listMyMemberships.mockReset();
  api.getManagementClinic
    .mockReset()
    .mockImplementation((id: string) => Promise.resolve(clinic(id)));
  api.getOwnProfessional.mockReset().mockResolvedValue({
    clinic_id: "clinic-a",
    professional_id: "professional-a",
  });
  api.listClinicMemberships.mockReset();
  api.saveClinicMembership.mockReset();
  api.listProfessionals.mockReset();
  api.getProfessionalAccount.mockReset();
  api.linkProfessionalAccount.mockReset();
  api.unlinkProfessionalAccount.mockReset();
});

describe("operational clinic context", () => {
  test("automatically selects one active clinic and renders owner navigation", async () => {
    api.listMyMemberships.mockResolvedValue([membership("clinic-a", ["owner"])]);
    const mounted = mount();
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("Clinic clinic-a");
    expect(mounted.container.textContent).toContain("Profesionales");
    expect(mounted.container.textContent).toContain("Servicios");
    expect(mounted.container.textContent).toContain("Horarios");
    expect(mounted.container.textContent).toContain("Personal");
    expect(api.getOwnProfessional).not.toHaveBeenCalled();
    mounted.root.unmount();
  });

  test("secretary is read-only and professional navigation requires linkage", async () => {
    api.listMyMemberships.mockResolvedValue([membership("clinic-a", ["secretary"])]);
    const mounted = mount();
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("Personal");
    expect(mounted.container.textContent).toContain("Horarios");
    expect(mounted.container.textContent).not.toContain("Mi horario");
    mounted.root.unmount();

    api.listMyMemberships.mockResolvedValue([membership("clinic-a", ["professional"])]);
    api.getOwnProfessional.mockResolvedValue({ clinic_id: "clinic-a", professional_id: null });
    const professional = mount();
    await act(async () => undefined);
    expect(professional.container.textContent).toContain("no está vinculada");
    expect(professional.container.textContent).not.toContain("Mi horario");
    professional.root.unmount();
  });

  test("multiple roles preserve all-schedule access and own linkage", async () => {
    api.listMyMemberships.mockResolvedValue([membership("clinic-a", ["owner", "professional"])]);
    const mounted = mount();
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("Horarios");
    expect(mounted.container.textContent).not.toContain("todavía no está vinculada");
    expect(api.getOwnProfessional).toHaveBeenCalledWith("clinic-a");
    mounted.root.unmount();
  });

  test("rejects stale responses after clinic switching", async () => {
    const deferred = new Map<string, { resolve: (value: ReturnType<typeof clinic>) => void }>();
    api.listMyMemberships.mockResolvedValue([
      membership("clinic-a", ["owner"]),
      membership("clinic-b", ["owner"]),
    ]);
    api.getManagementClinic.mockImplementation(
      (id: string) => new Promise((resolve) => deferred.set(id, { resolve })),
    );
    const mounted = mount();
    await act(async () => undefined);
    const selector = mounted.container.querySelector("select") as HTMLSelectElement;
    await act(async () => {
      selector.value = "clinic-a";
      selector.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await act(async () => {
      selector.value = "clinic-b";
      selector.dispatchEvent(new Event("change", { bubbles: true }));
      deferred.get("clinic-b")?.resolve(clinic("clinic-b"));
    });
    await act(async () => deferred.get("clinic-a")?.resolve(clinic("clinic-a")));
    expect(mounted.container.textContent).toContain("Clinic clinic-b");
    expect((mounted.container.querySelector("select") as HTMLSelectElement).value).toBe("clinic-b");
    mounted.root.unmount();
  });

  test("identity change and logout clear previously visible operational data", async () => {
    let resolveNext!: (value: unknown[]) => void;
    api.listMyMemberships
      .mockResolvedValueOnce([membership("clinic-a", ["owner"])])
      .mockReturnValueOnce(
        new Promise((resolve) => {
          resolveNext = resolve;
        }),
      );
    const mounted = mount();
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("Clinic clinic-a");
    authState.userId = "user-2";
    await act(async () =>
      mounted.root.render(
        createElement(OperationalClinicProvider, {
          children: createElement(OperationalWorkspace),
        }),
      ),
    );
    expect(mounted.container.textContent).not.toContain("Clinic clinic-a");
    resolveNext([]);
    authState.status = "anonymous";
    await act(async () =>
      mounted.root.render(
        createElement(OperationalClinicProvider, {
          children: createElement(OperationalWorkspace),
        }),
      ),
    );
    expect(mounted.container.textContent).toBe("");
    mounted.root.unmount();
  });

  test("authorization failure clears the clinic and reconciles memberships", async () => {
    api.listMyMemberships
      .mockResolvedValueOnce([membership("clinic-a", ["owner"])])
      .mockResolvedValueOnce([]);
    api.getManagementClinic.mockRejectedValueOnce(new ApiError(403, "forbidden", "denied"));
    const mounted = mount();
    await act(async () => undefined);
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("Reintentar");
    expect(api.listMyMemberships).toHaveBeenCalledTimes(2);
    mounted.root.unmount();
  });

  test("provider exposes refresh for future management views", async () => {
    const probe = vi.fn();
    function Probe() {
      const context = useOperationalClinic();
      probe(context.refresh);
      return null;
    }
    api.listMyMemberships.mockResolvedValue([]);
    const mounted = mount(<Probe />);
    await act(async () => undefined);
    expect(probe).toHaveBeenCalled();
    const refresh = probe.mock.lastCall?.[0] as () => void;
    await act(async () => refresh());
    expect(api.listMyMemberships).toHaveBeenCalledTimes(2);
    mounted.root.unmount();
  });

  test("same-identity authoritative refresh preserves the selected clinic", async () => {
    api.listMyMemberships
      .mockResolvedValueOnce([membership("clinic-a", ["owner"])])
      .mockResolvedValueOnce([membership("clinic-a", ["owner"])]);
    const refresh = vi.fn();
    function Probe() {
      const context = useOperationalClinic();
      refresh.mockImplementation(context.refresh);
      return <OperationalWorkspace />;
    }
    const mounted = mount(<Probe />);
    await act(async () => undefined);
    await act(async () => refresh());
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("Clinic clinic-a");
    mounted.root.unmount();
  });

  test("provider workspace membership save refreshes identity and removes lost professional eligibility", async () => {
    const owner = membership("clinic-a", ["owner"]);
    const professional = {
      ...membership("clinic-a", ["professional"]),
      user_id: "00000000-0000-0000-0000-000000000002",
    };
    api.listMyMemberships.mockResolvedValueOnce([owner]).mockResolvedValueOnce([owner]);
    api.listClinicMemberships
      .mockResolvedValueOnce([owner, professional])
      .mockResolvedValueOnce([owner]);
    api.saveClinicMembership.mockResolvedValue({ ...professional, status: "inactive", roles: [] });
    api.listProfessionals.mockResolvedValue({
      items: [
        {
          professional_id: "professional-a",
          clinic_id: "clinic-a",
          name: "Dra. Ana",
          active: true,
        },
      ],
      next_cursor: null,
    });
    api.getProfessionalAccount.mockResolvedValue({
      clinic_id: "clinic-a",
      professional_id: "professional-a",
      user_id: "user-2",
    });
    const mounted = mount(<OperationalWorkspace />);
    await act(async () => undefined);
    const personal = [...mounted.container.querySelectorAll("button")].find((button) =>
      button.textContent?.includes("Personal"),
    );
    await act(async () => personal?.click());
    const target = [...mounted.container.querySelectorAll("button")].find((button) =>
      button.textContent?.includes("00000000-0000-0000-0000-000000000002"),
    );
    await act(async () => target?.click());
    const status = [...mounted.container.querySelectorAll("select")].find((select) =>
      [...select.options].some((option) => option.value === "inactive"),
    ) as HTMLSelectElement;
    await act(async () => {
      status.value = "inactive";
      status.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await act(async () => {
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("Guardar membresía"))
        ?.click();
    });
    expect(api.saveClinicMembership).toHaveBeenCalledWith(
      "clinic-a",
      "00000000-0000-0000-0000-000000000002",
      {
        status: "inactive",
        roles: [],
      },
    );
    expect(mounted.container.textContent).toContain("Membresía guardada.");
    await act(async () => undefined);
    expect(api.listMyMemberships).toHaveBeenCalledTimes(2);
    expect(mounted.container.textContent).toContain("Personal");
    expect(mounted.container.textContent).not.toContain(
      "00000000-0000-0000-0000-000000000002 · activo",
    );
    mounted.root.unmount();
  });

  test("persistent clinic authorization failure terminates reconciliation and exposes retry", async () => {
    api.listMyMemberships.mockImplementation(() =>
      Promise.resolve([membership("clinic-a", ["owner"])]),
    );
    api.getManagementClinic.mockRejectedValue(new ApiError(403, "forbidden", "denied"));
    const mounted = mount();
    await act(async () => undefined);
    await act(async () => undefined);
    await act(async () => undefined);
    expect(api.listMyMemberships).toHaveBeenCalledTimes(2);
    expect(api.getManagementClinic).toHaveBeenCalledTimes(2);
    expect(mounted.container.textContent).toContain("Reintentar");
    expect(mounted.container.textContent).not.toContain("Profesionales");
    mounted.root.unmount();
  });
});
