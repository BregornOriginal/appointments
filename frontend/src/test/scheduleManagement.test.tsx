import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { beforeEach, describe, expect, test, vi } from "vitest";

const api = vi.hoisted(() => ({
  listProfessionals: vi.fn(),
  getProfessionalSchedule: vi.fn(),
  replaceProfessionalSchedule: vi.fn(),
}));
const context = vi.hoisted(() => ({
  selectedClinicId: "clinic-a",
  clinic: { timezone: "America/Argentina/Buenos_Aires" },
  capabilities: { readAllSchedules: true, manageSchedules: true, readOwnSchedule: false },
  professionalId: null as string | null,
  professionalError: undefined as string | undefined,
  loading: false,
  refresh: vi.fn(),
}));
vi.mock("../api/client", async () => {
  const actual = await vi.importActual<typeof import("../api/client")>("../api/client");
  return { ...actual, ...api };
});
vi.mock("../operational/OperationalClinicContext", () => ({ useOperationalClinic: () => context }));

import { ScheduleManagement } from "../operational/ScheduleManagement";

const schedule = (
  professional_id = "p1",
  intervals = [{ day_of_week: 1, start_time: "09:00:00.123456", end_time: "10:00:00.123456" }],
) => ({ clinic_id: "clinic-a", professional_id, intervals });
function mount(): { root: Root; container: HTMLDivElement } {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  act(() => root.render(<ScheduleManagement />));
  return { root, container };
}
function selectValue(element: HTMLSelectElement, value: string) {
  element.value = value;
  element.dispatchEvent(new Event("change", { bubbles: true }));
}
beforeEach(() => {
  context.selectedClinicId = "clinic-a";
  context.clinic = { timezone: "America/Argentina/Buenos_Aires" };
  context.capabilities = { readAllSchedules: true, manageSchedules: true, readOwnSchedule: false };
  context.professionalId = null;
  context.professionalError = undefined;
  context.loading = false;
  context.refresh = vi.fn();
  api.listProfessionals.mockReset().mockResolvedValue({
    items: [
      { professional_id: "p1", clinic_id: "clinic-a", name: "One", active: true },
      { professional_id: "p2", clinic_id: "clinic-a", name: "Inactive", active: false },
    ],
    next_cursor: null,
  });
  api.getProfessionalSchedule.mockReset().mockResolvedValue(schedule());
  api.replaceProfessionalSchedule
    .mockReset()
    .mockResolvedValue(
      schedule("p1", [
        { day_of_week: 1, start_time: "09:00:00.000001", end_time: "10:00:00.000001" },
      ]),
    );
  vi.spyOn(window, "confirm").mockReturnValue(true);
});

describe("schedule management", () => {
  test("owner loads, edits and saves the complete normalized schedule", async () => {
    const mounted = mount();
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    selectValue(mounted.container.querySelector("select")!, "p1");
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(mounted.container.textContent).toContain("09:00");
    const add = [...mounted.container.querySelectorAll("button")].find((item) =>
      item.textContent?.includes("Agregar intervalo"),
    );
    await act(async () => add?.click());
    await act(async () => undefined);
    const save = [...mounted.container.querySelectorAll("button")].find((item) =>
      item.textContent?.includes("Guardar horario"),
    );
    await act(async () => save?.click());
    expect(api.replaceProfessionalSchedule).toHaveBeenCalledWith("clinic-a", "p1", [
      { day_of_week: 1, start_time: "09:00:00.123456", end_time: "10:00:00.123456" },
      { day_of_week: 1, start_time: "10:01:00", end_time: "11:01:00" },
    ]);
    await act(async () => mounted.root.unmount());
  });
  test("empty replacement requires confirmation before PUT", async () => {
    const mounted = mount();
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    selectValue(mounted.container.querySelector("select")!, "p1");
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    const remove = [...mounted.container.querySelectorAll("button")].find((item) =>
      item.textContent?.includes("Quitar"),
    );
    await act(async () => remove?.click());
    vi.mocked(window.confirm).mockReturnValue(false);
    const save = [...mounted.container.querySelectorAll("button")].find((item) =>
      item.textContent?.includes("Guardar horario"),
    );
    await act(async () => save?.click());
    expect(api.replaceProfessionalSchedule).not.toHaveBeenCalled();
    expect(vi.mocked(window.confirm)).toHaveBeenCalled();
    await act(async () => mounted.root.unmount());
  });
  test("professional-only access uses trusted linkage and is read-only", async () => {
    context.capabilities = {
      readAllSchedules: false,
      manageSchedules: false,
      readOwnSchedule: true,
    };
    context.professionalId = "p1";
    const mounted = mount();
    await act(async () => undefined);
    await act(async () => undefined);
    expect(api.getProfessionalSchedule).toHaveBeenCalledWith("clinic-a", "p1");
    expect(mounted.container.querySelector("select")).toBeNull();
    expect(mounted.container.textContent).not.toContain("Guardar horario");
    await act(async () => mounted.root.unmount());
  });
  test("unlinked professional performs no schedule request", async () => {
    context.capabilities = {
      readAllSchedules: false,
      manageSchedules: false,
      readOwnSchedule: true,
    };
    context.professionalId = null;
    const mounted = mount();
    await act(async () => undefined);
    expect(api.getProfessionalSchedule).not.toHaveBeenCalled();
    expect(mounted.container.textContent).toContain("no está vinculada");
    await act(async () => mounted.root.unmount());
  });
  test("failed authoritative GET exposes retry and cannot issue PUT", async () => {
    api.getProfessionalSchedule.mockRejectedValueOnce(new Error("read failed"));
    const mounted = mount();
    await act(async () => undefined);
    selectValue(mounted.container.querySelector("select")!, "p1");
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("Retry schedule load");
    expect(mounted.container.textContent).not.toContain("Guardar horario");
    expect(api.replaceProfessionalSchedule).not.toHaveBeenCalled();
    await act(async () => mounted.root.unmount());
  });
  test("confirmed empty authoritative GET remains editable", async () => {
    api.getProfessionalSchedule.mockResolvedValueOnce(schedule("p1", []));
    const mounted = mount();
    await act(async () => undefined);
    selectValue(mounted.container.querySelector("select")!, "p1");
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("No weekly coverage");
    expect(mounted.container.textContent).toContain("Agregar intervalo");
    await act(async () => mounted.root.unmount());
  });
  test("mismatched GET identifiers do not enable editing", async () => {
    api.getProfessionalSchedule.mockResolvedValueOnce(schedule("p2"));
    const mounted = mount();
    await act(async () => undefined);
    selectValue(mounted.container.querySelector("select")!, "p1");
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("Retry schedule load");
    expect(api.replaceProfessionalSchedule).not.toHaveBeenCalled();
    await act(async () => mounted.root.unmount());
  });
  test("late schedule GET cannot replace the selected professional", async () => {
    let resolveFirst!: (value: ReturnType<typeof schedule>) => void;
    let resolveSecond!: (value: ReturnType<typeof schedule>) => void;
    api.getProfessionalSchedule
      .mockReturnValueOnce(new Promise((resolve) => (resolveFirst = resolve)))
      .mockReturnValueOnce(new Promise((resolve) => (resolveSecond = resolve)));
    const mounted = mount();
    await act(async () => undefined);
    selectValue(mounted.container.querySelector("select")!, "p1");
    selectValue(mounted.container.querySelector("select")!, "p2");
    await act(async () => resolveFirst(schedule("p1")));
    expect(mounted.container.textContent).not.toContain("09:00");
    await act(async () =>
      resolveSecond(
        schedule("p2", [
          { day_of_week: 2, start_time: "12:00:00.000000", end_time: "13:00:00.000000" },
        ]),
      ),
    );
    expect(mounted.container.textContent).toContain("12:00");
    await act(async () => mounted.root.unmount());
  });
  test("targeted retry recovers a failed GET and enables editing", async () => {
    api.getProfessionalSchedule
      .mockRejectedValueOnce(new Error("temporary read failure"))
      .mockResolvedValueOnce(schedule("p1", []));
    const mounted = mount();
    await act(async () => undefined);
    selectValue(mounted.container.querySelector("select")!, "p1");
    await act(async () => undefined);
    await act(async () =>
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("Retry schedule load"))
        ?.click(),
    );
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("No weekly coverage");
    expect(mounted.container.textContent).toContain("Agregar intervalo");
    await act(async () => mounted.root.unmount());
  });
  test("PUT failure preserves the originating draft", async () => {
    api.replaceProfessionalSchedule.mockRejectedValueOnce(new Error("write failed"));
    const mounted = mount();
    await act(async () => undefined);
    selectValue(mounted.container.querySelector("select")!, "p1");
    await act(async () => undefined);
    await act(async () =>
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("Agregar intervalo"))
        ?.click(),
    );
    await act(async () =>
      [...mounted.container.querySelectorAll("button")]
        .find((button) => button.textContent?.includes("Guardar horario"))
        ?.click(),
    );
    expect(mounted.container.textContent).toContain("write failed");
    expect(
      [...mounted.container.querySelectorAll("input")].some(
        (input) => (input as HTMLInputElement).value === "10:01",
      ),
    ).toBe(true);
    await act(async () => mounted.root.unmount());
  });
  test("Secretary can read schedules but cannot mutate them", async () => {
    context.capabilities = {
      readAllSchedules: true,
      manageSchedules: false,
      readOwnSchedule: false,
    };
    const mounted = mount();
    await act(async () => undefined);
    selectValue(mounted.container.querySelector("select")!, "p1");
    await act(async () => undefined);
    expect(mounted.container.textContent).toContain("09:00");
    expect(mounted.container.textContent).not.toContain("Guardar horario");
    await act(async () => mounted.root.unmount());
  });
});
