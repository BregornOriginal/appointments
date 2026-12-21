import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { beforeEach, describe, expect, it, vi } from "vitest";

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

vi.mock("../auth/AuthProvider", () => ({ useAuth: () => authState }));
vi.mock("../auth/authClient", () => ({
  accessToken: vi.fn(),
  bindAuth: vi.fn(),
  invalidateSessionIfCurrent: vi.fn(),
}));

import { App } from "../app/App";

const province = { id: "06", name: "Buenos Aires" };
const locality = {
  id: "06049050",
  province_id: "06",
  name: "16 de Julio",
  department_id: "06049",
  department_name: "Azul",
  category: "Localidad simple",
};

function page(
  items: Array<{ id: string; slug: string; name: string }>,
  next_cursor: string | null,
) {
  return { items: items.map((item) => ({ ...item, timezone: "UTC" })), next_cursor };
}

function installFetch(
  pages: Array<ReturnType<typeof page> | { status: number }>,
  geographic = true,
  detail: Record<string, unknown> = {
    profile: null,
    professionals: [],
    services: [],
  },
) {
  const calls: string[] = [];
  globalThis.fetch = vi.fn(async (input) => {
    const url = String(input);
    calls.push(url);
    if (url.includes("/generated/georef/provinces.json"))
      return new Response(JSON.stringify(geographic ? [province] : []), {
        status: geographic ? 200 : 503,
      });
    if (url.includes("/generated/georef/localities.json"))
      return new Response(JSON.stringify(geographic ? [locality] : []), {
        status: geographic ? 200 : 503,
      });
    if (url.includes("/api/v1/clinics/") && !url.includes("?"))
      return new Response(
        JSON.stringify({
          data: {
            summary: { id: "clinic", slug: "demo", name: "Demo", timezone: "UTC" },
            ...detail,
          },
        }),
      );
    const next = pages.shift() ?? page([], null);
    if ("status" in next)
      return new Response(JSON.stringify({ error: { message: "page failed" } }), {
        status: next.status,
      });
    return new Response(JSON.stringify({ data: next }), { status: 200 });
  }) as typeof fetch;
  return calls;
}

async function renderApp() {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  await act(async () => root.render(createElement(App)));
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
  return { container, root };
}

function click(container: HTMLElement, text: string) {
  const button = [...container.querySelectorAll("button")].find(
    (item) => item.textContent === text,
  );
  expect(button).toBeDefined();
  button?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
}

beforeEach(() => {
  authState.status = "anonymous";
  authState.userId = undefined;
  vi.restoreAllMocks();
});

describe("directory search, geography, and pagination", () => {
  it("renders public summary metadata and selected-card state", async () => {
    installFetch([
      page(
        [
          {
            id: "1",
            slug: "one",
            name: "One",
            province: "Buenos Aires",
            locality: "16 de Julio",
            short_description: "Atención general",
          } as never,
        ],
        null,
      ),
    ]);
    const { container, root } = await renderApp();
    expect(container.textContent).toContain("1 clínica cargada");
    expect(container.textContent).toContain("Buenos Aires");
    expect(container.textContent).toContain("16 de Julio");
    expect(container.textContent).toContain("Atención general");
    const button = container.querySelector(".clinic-card button") as HTMLButtonElement;
    expect(button.getAttribute("aria-pressed")).toBe("false");
    expect(button.getAttribute("aria-label")).toBe("Seleccionar clínica: One");
    await act(async () => button.click());
    expect(button.getAttribute("aria-pressed")).toBe("true");
    expect(button.textContent).toContain("seleccionada");
    root.unmount();
    container.remove();
  });

  it("renders the public profile and preserves professional and service projections", async () => {
    installFetch([page([{ id: "1", slug: "one", name: "One" }], null)], true, {
      profile: {
        province: "Buenos Aires",
        locality: "16 de Julio",
        address_line: "Calle 1 123",
        postal_code: "7300",
        website_url: "https://example.test/clinic",
        short_description: "Perfil público",
      },
      professionals: [
        { id: "professional", display_name: "Dra. Pública", service_ids: ["service"] },
      ],
      services: [{ id: "service", name: "Consulta", duration_minutes: 30, price_cents: 100 }],
    });
    const { container, root } = await renderApp();
    await act(async () =>
      (container.querySelector(".clinic-card button") as HTMLButtonElement).click(),
    );
    expect(container.textContent).toContain("Perfil público");
    expect(container.textContent).toContain("Calle 1 123");
    expect(container.textContent).toContain("Dra. Pública");
    expect(container.textContent).toContain("Consulta");
    expect(container.textContent).not.toContain("public_phone");
    expect(container.textContent).not.toContain("public_email");
    root.unmount();
    container.remove();
  });

  it("handles a JSON-null public profile without placeholders", async () => {
    installFetch([page([{ id: "1", slug: "one", name: "One" }], null)]);
    const { container, root } = await renderApp();
    await act(async () =>
      (container.querySelector(".clinic-card button") as HTMLButtonElement).click(),
    );
    expect(container.querySelector(".clinic-public-profile")).toBeNull();
    expect(container.textContent).not.toContain("undefined");
    expect(container.textContent).not.toContain("null");
    root.unmount();
    container.remove();
  });

  it("keeps a standalone postal code visible and names each clinic selection button", async () => {
    installFetch(
      [
        page(
          [
            { id: "1", slug: "one", name: "One" },
            { id: "2", slug: "two", name: "Two" },
          ],
          null,
        ),
      ],
      true,
      {
        profile: {
          province: null,
          locality: null,
          address_line: null,
          postal_code: "7300",
          website_url: null,
          short_description: null,
        },
        professionals: [],
        services: [],
      },
    );
    const { container, root } = await renderApp();
    const buttons = [...container.querySelectorAll(".clinic-card button")] as HTMLButtonElement[];
    expect(buttons.map((button) => button.getAttribute("aria-label"))).toEqual([
      "Seleccionar clínica: One",
      "Seleccionar clínica: Two",
    ]);
    await act(async () => buttons[0].click());
    expect(container.textContent).toContain("Código postal: 7300");
    root.unmount();
    container.remove();
  });

  it("loads an unfiltered page of 20, keeps draft edits local, applies trimmed filters, and clears", async () => {
    const calls = installFetch([
      page([{ id: "1", slug: "one", name: "One" }], null),
      page([{ id: "2", slug: "two", name: "Two" }], null),
      page([], null),
    ]);
    const { container, root } = await renderApp();
    expect(calls.some((url) => url === "/api/v1/clinics?limit=20")).toBe(true);
    const name = container.querySelector("#directory-name") as HTMLInputElement;
    await act(async () => {
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
      setter?.call(name, "  one  ");
      name.dispatchEvent(new Event("input", { bubbles: true }));
    });
    expect(calls.filter((url) => url.includes("/api/v1/clinics")).length).toBe(1);
    const form = container.querySelector(".directory-filters-section form") as HTMLFormElement;
    await act(async () =>
      form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })),
    );
    expect(calls.some((url) => url.includes("name=one") && url.includes("limit=20"))).toBe(true);
    await act(async () => click(container, "Limpiar"));
    expect(calls.filter((url) => url === "/api/v1/clinics?limit=20").length).toBe(2);
    root.unmount();
    container.remove();
  });

  it("preserves string geography IDs and clears locality when province changes", async () => {
    installFetch([page([], null)]);
    const { container, root } = await renderApp();
    const provinceSelect = container.querySelector("#directory-province") as HTMLSelectElement;
    const localitySelect = container.querySelector("#directory-locality") as HTMLSelectElement;
    await act(async () => {
      provinceSelect.value = "06";
      provinceSelect.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await act(async () => {
      localitySelect.value = "06049050";
      localitySelect.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(localitySelect.value).toBe("06049050");
    await act(async () => {
      provinceSelect.value = "";
      provinceSelect.dispatchEvent(new Event("change", { bubbles: true }));
    });
    expect(localitySelect.value).toBe("");
    expect(localitySelect.disabled).toBe(true);
    root.unmount();
    container.remove();
  });

  it("keeps name-only search available when geographic loading fails", async () => {
    const calls = installFetch([page([], null)], false);
    const { container, root } = await renderApp();
    expect(container.textContent).toContain("No se pudieron cargar las ubicaciones");
    expect(calls.some((url) => url === "/api/v1/clinics?limit=20")).toBe(true);
    root.unmount();
    container.remove();
  });

  it("appends pages in server order and marks null cursors exhausted", async () => {
    const calls = installFetch([
      page(
        [
          { id: "1", slug: "one", name: "One" },
          { id: "2", slug: "two", name: "Two" },
        ],
        "opaque-A",
      ),
      page([{ id: "3", slug: "three", name: "Three" }], null),
    ]);
    const { container, root } = await renderApp();
    await act(async () => click(container, "Cargar más"));
    expect(calls).toContain("/api/v1/clinics?limit=20&cursor=opaque-A");
    expect(container.querySelector("#directory-name")).toBeTruthy();
    expect(container.textContent).toContain("Three");
    expect(container.textContent).toContain("No hay más clínicas para cargar.");
    root.unmount();
    container.remove();
  });

  it("prevents concurrent Load More requests and retries a recoverable page with the same cursor", async () => {
    let resolvePage!: (response: Response) => void;
    const calls: string[] = [];
    globalThis.fetch = vi.fn((input) => {
      const url = String(input);
      calls.push(url);
      if (url.includes("/generated/georef/"))
        return Promise.resolve(
          new Response(JSON.stringify(url.includes("provinces") ? [province] : [locality])),
        );
      if (url === "/api/v1/clinics?limit=20")
        return Promise.resolve(
          new Response(
            JSON.stringify({ data: page([{ id: "1", slug: "one", name: "One" }], "A") }),
          ),
        );
      return new Promise<Response>((resolve) => {
        resolvePage = resolve;
      });
    }) as typeof fetch;
    const { container, root } = await renderApp();
    await act(async () => click(container, "Cargar más"));
    const paginationButton = [...container.querySelectorAll(".catalog-section button")].find(
      (button) => button.textContent?.includes("Cargando más"),
    ) as HTMLButtonElement | undefined;
    expect(paginationButton?.disabled).toBe(true);
    expect(calls.filter((url) => url.includes("cursor=A"))).toHaveLength(1);
    resolvePage(new Response(JSON.stringify({ error: { message: "temporary" } }), { status: 503 }));
    await act(async () => undefined);
    expect(container.textContent).toContain("unknown_error");
    await act(async () => click(container, "Reintentar carga"));
    resolvePage(
      new Response(JSON.stringify({ data: page([{ id: "2", slug: "two", name: "Two" }], null) })),
    );
    await act(async () => undefined);
    expect(container.textContent).toContain("Two");
    root.unmount();
    container.remove();
  });

  it("resets pagination loading for a new search while obsolete pagination settles", async () => {
    let resolveOldPage!: (response: Response) => void;
    const calls: string[] = [];
    globalThis.fetch = vi.fn((input) => {
      const url = String(input);
      calls.push(url);
      if (url.includes("/generated/georef/"))
        return Promise.resolve(
          new Response(JSON.stringify(url.includes("provinces") ? [province] : [locality])),
        );
      if (url === "/api/v1/clinics?limit=20")
        return Promise.resolve(
          new Response(
            JSON.stringify({ data: page([{ id: "1", slug: "one", name: "One" }], "A") }),
          ),
        );
      if (url.includes("cursor=A"))
        return new Promise<Response>((resolve) => {
          resolveOldPage = resolve;
        });
      if (url.includes("name=new"))
        return Promise.resolve(
          new Response(
            JSON.stringify({ data: page([{ id: "2", slug: "new", name: "New" }], "B") }),
          ),
        );
      return Promise.resolve(new Response(JSON.stringify({ data: page([], null) })));
    }) as typeof fetch;
    const { container, root } = await renderApp();
    await act(async () => click(container, "Cargar más"));
    const name = container.querySelector("#directory-name") as HTMLInputElement;
    await act(async () => {
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
      setter?.call(name, "new");
      name.dispatchEvent(new Event("input", { bubbles: true }));
    });
    const form = container.querySelector(".directory-filters-section form") as HTMLFormElement;
    await act(async () =>
      form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })),
    );
    const loadMore = container.querySelector(".catalog-section button") as HTMLButtonElement;
    expect(loadMore?.disabled).toBe(false);
    expect(calls.some((url) => url.includes("name=new") && url.includes("limit=20"))).toBe(true);
    resolveOldPage(
      new Response(
        JSON.stringify({ data: page([{ id: "stale", slug: "stale", name: "Stale" }], null) }),
      ),
    );
    await act(async () => undefined);
    expect(container.textContent).not.toContain("Stale");
    root.unmount();
    container.remove();
  });

  it.each(["immediate repeated cursor", "multi-cursor cycle"])(
    "rejects %s before appending invalid pages",
    async (scenario) => {
      const pages =
        scenario === "immediate repeated cursor"
          ? [
              page([{ id: "1", slug: "one", name: "One" }], "A"),
              page([{ id: "bad", slug: "bad", name: "Bad" }], "A"),
            ]
          : [
              page([{ id: "1", slug: "one", name: "One" }], "A"),
              page([{ id: "2", slug: "two", name: "Two" }], "B"),
              page([{ id: "bad", slug: "bad", name: "Bad" }], "A"),
            ];
      installFetch(pages);
      const { container, root } = await renderApp();
      await act(async () => click(container, "Cargar más"));
      if (scenario === "multi-cursor cycle") await act(async () => click(container, "Cargar más"));
      expect(container.textContent).toContain("integridad del cursor");
      expect(container.textContent).not.toContain("Bad");
      root.unmount();
      container.remove();
    },
  );

  it("resets cursor history on a new search and ignores stale search responses", async () => {
    const pending: Array<(response: Response) => void> = [];
    const calls: string[] = [];
    globalThis.fetch = vi.fn((input) => {
      const url = String(input);
      calls.push(url);
      if (url.includes("/generated/georef/"))
        return Promise.resolve(
          new Response(JSON.stringify(url.includes("provinces") ? [province] : [locality])),
        );
      return new Promise<Response>((resolve) => pending.push(resolve));
    }) as typeof fetch;
    const { container, root } = await renderApp();
    pending.shift()?.(
      new Response(JSON.stringify({ data: page([{ id: "old", slug: "old", name: "Old" }], "A") })),
    );
    await act(async () => undefined);
    const form = container.querySelector(".directory-filters-section form") as HTMLFormElement;
    await act(async () =>
      form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })),
    );
    await act(async () =>
      form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })),
    );
    pending.pop()?.(
      new Response(JSON.stringify({ data: page([{ id: "new", slug: "new", name: "New" }], null) })),
    );
    await act(async () => undefined);
    pending.shift()?.(
      new Response(
        JSON.stringify({ data: page([{ id: "stale", slug: "stale", name: "Stale" }], null) }),
      ),
    );
    await act(async () => undefined);
    expect(container.textContent).toContain("New");
    expect(container.textContent).not.toContain("Stale");
    expect(calls.filter((url) => url.includes("/api/v1/clinics?limit=20")).length).toBeGreaterThan(
      1,
    );
    root.unmount();
    container.remove();
  });
});
