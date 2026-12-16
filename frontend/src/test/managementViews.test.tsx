import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { beforeEach, describe, expect, test, vi } from "vitest";

const api = vi.hoisted(() => ({
  listProfessionals: vi.fn(),
  getProfessional: vi.fn(),
  createProfessional: vi.fn(),
  renameProfessional: vi.fn(),
  setProfessionalActive: vi.fn(),
  listServices: vi.fn(),
  getService: vi.fn(),
  createService: vi.fn(),
  updateService: vi.fn(),
  setServiceActive: vi.fn(),
  listProfessionalServices: vi.fn(),
  listServiceProfessionals: vi.fn(),
  setProfessionalService: vi.fn(),
}));
const context = vi.hoisted(() => ({
  selectedClinicId: "clinic-a",
  capabilities: {
    readAssociations: true,
    manageAssociations: true,
    manageProfessionals: true,
    manageServices: true,
  },
}));
vi.mock("../api/client", async () => {
  const actual = await vi.importActual<typeof import("../api/client")>("../api/client");
  return { ...actual, ...api };
});
vi.mock("../operational/OperationalClinicContext", () => ({ useOperationalClinic: () => context }));

import {
  AssociationManagement,
  ProfessionalManagement,
  ServiceManagement,
} from "../operational/ManagementViews";

const professional = (id: string, name = `Professional ${id}`, active = true) => ({
  professional_id: id,
  clinic_id: "clinic-a",
  name,
  active,
});
const service = (id: string, name = `Service ${id}`, active = true) => ({
  service_id: id,
  clinic_id: "clinic-a",
  name,
  duration_minutes: 30,
  price_cents: 0,
  active,
});
function page<T>(items: T[], next_cursor: string | null = null) {
  return { items, next_cursor };
}
function mount(element: React.ReactElement): { root: Root; container: HTMLDivElement } {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  act(() => root.render(element));
  return { root, container };
}
function button(container: HTMLElement, text: string): HTMLButtonElement {
  return [...container.querySelectorAll("button")].find((item) =>
    item.textContent?.includes(text),
  ) as HTMLButtonElement;
}
function input(container: HTMLElement, label: string): HTMLInputElement {
  return [...container.querySelectorAll("label")]
    .find((item) => item.textContent?.includes(label))
    ?.querySelector("input") as HTMLInputElement;
}
function change(element: HTMLInputElement | HTMLSelectElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(element), "value")?.set;
  setter?.call(element, value);
  element.dispatchEvent(new Event("input", { bubbles: true }));
  element.dispatchEvent(new Event("change", { bubbles: true }));
}
beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  api.listProfessionals.mockResolvedValue(
    page([professional("p1"), professional("p2", "Inactive", false)]),
  );
  api.listServices.mockResolvedValue(
    page([service("s1"), service("s2", "Inactive service", false)]),
  );
  api.getProfessional.mockImplementation((_, id) => Promise.resolve(professional(id)));
  api.getService.mockImplementation((_, id) => Promise.resolve(service(id)));
  api.createProfessional.mockResolvedValue(professional("p3", "New professional"));
  api.renameProfessional.mockResolvedValue(professional("p1", "Renamed"));
  api.setProfessionalActive.mockResolvedValue(professional("p2", "Inactive", true));
  api.createService.mockResolvedValue(service("s3", "New service"));
  api.updateService.mockResolvedValue(service("s1", "Updated service"));
  api.setServiceActive.mockResolvedValue(service("s2", "Inactive service", true));
  api.listProfessionalServices.mockResolvedValue(page(["s1"]));
  api.listServiceProfessionals.mockResolvedValue(page(["p1"]));
  api.setProfessionalService.mockResolvedValue(undefined);
  vi.spyOn(window, "confirm").mockReturnValue(true);
});

describe("management views", () => {
  test("owner creates, renames and deactivates a professional; duplicate submit is blocked", async () => {
    const mounted = mount(<ProfessionalManagement />);
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    change(input(mounted.container, "Name"), "Created");
    await act(async () => {
      button(mounted.container, "Create professional").click();
      button(mounted.container, "Create professional").click();
    });
    expect(api.createProfessional).toHaveBeenCalledTimes(1);
    await act(async () => undefined);
    await act(async () => button(mounted.container, "Professional p1").click());
    button(mounted.container, "Rename").click();
    change(input(mounted.container, "Name"), "Renamed");
    await act(async () => button(mounted.container, "Save name").click());
    expect(api.renameProfessional).toHaveBeenCalledWith("clinic-a", "p1", "Renamed");
    await act(async () => button(mounted.container, "Deactivate").click());
    expect(api.setProfessionalActive).toHaveBeenCalled();
    mounted.root.unmount();
  });

  test("professional pagination preserves the opaque cursor and inactive rows", async () => {
    api.listProfessionals.mockResolvedValueOnce(
      page([professional("p1"), professional("p2", "Inactive", false)], "opaque|cursor"),
    );
    api.listProfessionals.mockResolvedValueOnce(page([professional("p99")], null));
    const mounted = mount(<ProfessionalManagement />);
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("inactive");
    await act(async () => button(mounted.container, "Next page").click());
    expect(api.listProfessionals).toHaveBeenLastCalledWith("clinic-a", "opaque|cursor");
    mounted.root.unmount();
  });

  test("service form supports zero price, second create mode, and rejects invalid numbers", async () => {
    const mounted = mount(<ServiceManagement />);
    await act(async () => undefined);
    change(input(mounted.container, "Name"), "Zero price");
    change(input(mounted.container, "Duration"), "30");
    change(input(mounted.container, "Precio"), "0");
    await act(async () => button(mounted.container, "Guardar servicio").click());
    expect(api.createService).toHaveBeenCalledWith("clinic-a", {
      name: "Zero price",
      duration_minutes: 30,
      price_cents: 0,
    });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    await act(async () => button(mounted.container, "Nuevo / cancelar").click());
    change(input(mounted.container, "Name"), "Bad");
    change(input(mounted.container, "Duration"), "1.5");
    change(input(mounted.container, "Precio"), "-1");
    await act(async () => button(mounted.container, "Guardar servicio").click());
    expect(api.createService).toHaveBeenCalledTimes(1);
    mounted.root.unmount();
  });

  test("service update and inactive lifecycle preserve selected persisted data", async () => {
    const mounted = mount(<ServiceManagement />);
    await act(async () => undefined);
    await act(async () => button(mounted.container, "Service s1").click());
    change(input(mounted.container, "Name"), "Updated");
    await act(async () => button(mounted.container, "Guardar servicio").click());
    expect(api.updateService).toHaveBeenCalledWith("clinic-a", "s1", {
      name: "Updated",
      duration_minutes: 30,
      price_cents: 0,
    });
    await act(async () => button(mounted.container, "Reactivar").click());
    expect(api.setServiceActive).toHaveBeenCalled();
    mounted.root.unmount();
  });

  test("associations load both directions, use 204 mutations, and show assigned names", async () => {
    api.listProfessionalServices
      .mockResolvedValueOnce(page(["s1"], "assoc-cursor"))
      .mockResolvedValueOnce(page(["s2"]));
    api.listServiceProfessionals.mockResolvedValueOnce(page(["p1"]));
    const mounted = mount(<AssociationManagement />);
    await act(async () => undefined);
    await act(async () => change(mounted.container.querySelectorAll("select")[0], "p1"));
    await act(async () => change(mounted.container.querySelectorAll("select")[1], "s1"));
    expect(mounted.container.textContent).toContain("Service s1");
    await act(async () => button(mounted.container, "Remove").click());
    expect(api.setProfessionalService).toHaveBeenCalledWith("clinic-a", "p1", "s1", false);
    mounted.root.unmount();
  });

  test("inactive resources remain visible but cannot receive a new association", async () => {
    const mounted = mount(<AssociationManagement />);
    await act(async () => undefined);
    await act(async () => change(mounted.container.querySelectorAll("select")[0], "p2"));
    await act(async () => change(mounted.container.querySelectorAll("select")[1], "s2"));
    expect(button(mounted.container, "Assign").disabled).toBe(true);
    expect(mounted.container.textContent).toContain("Inactive");
    mounted.root.unmount();
  });
});
