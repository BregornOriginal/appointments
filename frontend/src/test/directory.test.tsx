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
import { accessToken } from "../auth/authClient";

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

it("renders only the simplified landing page while anonymous", async () => {
  const calls = installFetch([]);
  const { container, root } = await renderApp();
  expect(container.querySelector("h1")?.textContent).toBe("BookFlow");
  expect([...container.querySelectorAll("button")].map((button) => button.textContent)).toEqual([
    "Ingresar",
    "Registrar paciente",
  ]);
  expect(calls).toEqual([]);
  root.unmount();
  container.remove();
});

it("keeps login and registration callbacks on the simplified landing page", async () => {
  const { container, root } = await renderApp();
  await act(async () => (container.querySelectorAll("button")[0] as HTMLButtonElement).click());
  await act(async () => (container.querySelectorAll("button")[1] as HTMLButtonElement).click());
  expect(authState.login).toHaveBeenCalledTimes(1);
  expect(authState.register).toHaveBeenCalledTimes(1);
  root.unmount();
  container.remove();
});

it("initializes the directory after authentication without remounting", async () => {
  const calls = installFetch([page([], null)]);
  const { container, root } = await renderApp();
  expect(calls).toEqual([]);
  authState.status = "authenticated";
  authState.userId = "patient-1";
  await act(async () => root.render(createElement(App)));
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
  expect(calls).toContain("/api/v1/clinics?limit=20");
  expect(calls).toContain("/generated/georef/provinces.json");
  expect(calls).toContain("/generated/georef/localities.json");
  root.unmount();
  container.remove();
});

it("clears the session directory and reinitializes after logout and reauthentication", async () => {
  const calls = installFetch([page([], null), page([], null)]);
  authState.status = "authenticated";
  authState.userId = "patient-1";
  const { container, root } = await renderApp();
  const firstCount = calls.filter((url) => url.includes("/api/v1/clinics?")).length;
  authState.status = "anonymous";
  authState.userId = undefined;
  await act(async () => root.render(createElement(App)));
  expect(container.textContent).toBe("BookFlowIngresarRegistrar paciente");
  authState.status = "authenticated";
  authState.userId = "patient-2";
  await act(async () => root.render(createElement(App)));
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
  expect(calls.filter((url) => url.includes("/api/v1/clinics?")).length).toBeGreaterThan(
    firstCount,
  );
  root.unmount();
  container.remove();
});

it("ignores obsolete directory and geographic callbacks across an identity switch", async () => {
  const pending: Array<{ url: string; resolve: (response: Response) => void }> = [];
  globalThis.fetch = vi.fn((input) => {
    const url = String(input);
    return new Promise<Response>((resolve) => pending.push({ url, resolve }));
  }) as typeof fetch;
  authState.status = "authenticated";
  authState.userId = "patient-1";
  const { container, root } = await renderApp();
  const firstSessionRequests = pending.length;
  authState.userId = "patient-2";
  await act(async () => root.render(createElement(App)));
  authState.status = "anonymous";
  await act(async () => root.render(createElement(App)));
  for (const request of pending.splice(0)) {
    request.resolve(new Response(JSON.stringify({ data: { items: [], next_cursor: null } })));
  }
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
  expect(container.textContent).toBe("BookFlowIngresarRegistrar paciente");
  expect(pending.length).toBe(0);
  expect(firstSessionRequests).toBeGreaterThan(0);
  root.unmount();
  container.remove();
});

describe("directory search, geography, and pagination", () => {
  beforeEach(() => {
    authState.status = "authenticated";
    authState.userId = "patient-1";
  });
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
    const searchSection = container.querySelector(".directory-filters-section");
    const catalogSection = container.querySelector(".catalog-section");
    expect(searchSection).toBeTruthy();
    expect(catalogSection).toBeTruthy();
    expect(
      searchSection!.compareDocumentPosition(catalogSection!) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(container.textContent).toContain("1 clínica mostrada");
    expect(container.textContent).toContain("Buenos Aires");
    expect(container.textContent).toContain("16 de Julio");
    expect(container.textContent).toContain("Atención general");
    const button = container.querySelector(".clinic-card button") as HTMLButtonElement;
    expect(button.getAttribute("aria-pressed")).toBe("false");
    expect(button.getAttribute("aria-label")).toBe("Ver disponibilidad: One");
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
    expect(container.querySelector(".clinic-card-location")).toBeNull();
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
      "Ver disponibilidad: One",
      "Ver disponibilidad: Two",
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
    expect(
      [...container.querySelectorAll(".clinic-card h3")].map((node) => node.textContent),
    ).toEqual(["One", "Two"]);
    await act(async () => click(container, "Cargar más clínicas"));
    expect(calls).toContain("/api/v1/clinics?limit=20&cursor=opaque-A");
    expect(container.querySelector("#directory-name")).toBeTruthy();
    expect(container.textContent).toContain("Three");
    expect(container.textContent).toContain("3 clínicas mostradas");
    expect(
      [...container.querySelectorAll(".clinic-card h3")].map((node) => node.textContent),
    ).toEqual(["One", "Two", "Three"]);
    expect(container.textContent).toContain("No hay más clínicas para cargar.");
    root.unmount();
    container.remove();
  });

  it("distinguishes initial failure from exhaustion and retries with applied filters", async () => {
    const calls: string[] = [];
    let resolveInitial!: (response: Response) => void;
    let filteredAttempts = 0;
    globalThis.fetch = vi.fn((input) => {
      const url = String(input);
      calls.push(url);
      if (url === "/api/v1/clinics?limit=20")
        return new Promise<Response>((resolve) => {
          resolveInitial = resolve;
        });
      if (url === "/generated/georef/provinces.json")
        return Promise.resolve(new Response(JSON.stringify([province])));
      if (url === "/generated/georef/localities.json")
        return Promise.resolve(new Response(JSON.stringify([locality])));
      if (url === "/api/v1/clinics?name=Applied&province=06&locality=06049050&limit=20") {
        filteredAttempts += 1;
        return Promise.resolve(
          filteredAttempts === 1
            ? new Response(
                JSON.stringify({ error: { code: "service_unavailable", message: "retry" } }),
                { status: 503 },
              )
            : new Response(
                JSON.stringify({ data: page([{ id: "1", slug: "one", name: "One" }], null) }),
              ),
        );
      }
      throw new Error(`Unexpected endpoint: ${url}`);
    }) as typeof fetch;
    const { container, root } = await renderApp();
    expect(container.textContent).toContain("Cargando clínicas…");
    await act(async () => resolveInitial(new Response(JSON.stringify({ data: page([], null) }))));
    expect(container.textContent).toContain("No hay clínicas disponibles.");
    const setValue = async (selector: string, value: string) => {
      await act(async () => {
        const element = container.querySelector(selector) as HTMLInputElement | HTMLSelectElement;
        const setter = Object.getOwnPropertyDescriptor(element.constructor.prototype, "value")?.set;
        setter?.call(element, value);
        element.dispatchEvent(
          new Event(element instanceof HTMLInputElement ? "input" : "change", { bubbles: true }),
        );
      });
    };
    await setValue("#directory-name", "Applied");
    await setValue("#directory-province", "06");
    await setValue("#directory-locality", "06049050");
    await act(async () =>
      (container.querySelector(".directory-filters-section form") as HTMLFormElement).dispatchEvent(
        new Event("submit", { bubbles: true, cancelable: true }),
      ),
    );
    expect(container.textContent).toContain("No se pudieron cargar las clínicas");
    expect(container.textContent).not.toContain("No hay más clínicas para cargar.");
    await setValue("#directory-name", "draft-only");
    const retry = [...container.querySelectorAll("button")].find(
      (button) => button.textContent === "Reintentar búsqueda",
    ) as HTMLButtonElement;
    const beforeRetry = calls.length;
    await act(async () => retry.click());
    expect(calls).toHaveLength(beforeRetry + 1);
    expect(calls.at(-1)).toBe(
      "/api/v1/clinics?name=Applied&province=06&locality=06049050&limit=20",
    );
    expect(calls).not.toContain("/api/v1/clinics?name=draft-only&limit=20");
    expect((container.querySelector("#directory-name") as HTMLInputElement).value).toBe(
      "draft-only",
    );
    expect(container.textContent).toContain("One");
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
    await act(async () => click(container, "Cargar más clínicas"));
    const paginationButton = [...container.querySelectorAll(".catalog-section button")].find(
      (button) => button.textContent?.includes("Cargando más"),
    ) as HTMLButtonElement | undefined;
    expect(paginationButton?.disabled).toBe(true);
    expect(calls.filter((url) => url.includes("cursor=A"))).toHaveLength(1);
    resolvePage(new Response(JSON.stringify({ error: { message: "temporary" } }), { status: 503 }));
    await act(async () => undefined);
    expect(container.textContent).toContain("unknown_error");
    expect(
      [...container.querySelectorAll(".clinic-card h3")].map((node) => node.textContent),
    ).toEqual(["One"]);
    expect(calls.filter((url) => url === "/api/v1/clinics?limit=20&cursor=A")).toHaveLength(1);
    await act(async () => click(container, "Reintentar carga"));
    expect(calls.filter((url) => url === "/api/v1/clinics?limit=20&cursor=A")).toHaveLength(2);
    resolvePage(
      new Response(JSON.stringify({ data: page([{ id: "2", slug: "two", name: "Two" }], null) })),
    );
    await act(async () => undefined);
    expect(container.textContent).toContain("Two");
    expect(
      [...container.querySelectorAll(".clinic-card h3")].map((node) => node.textContent),
    ).toEqual(["One", "Two"]);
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
    await act(async () => click(container, "Cargar más clínicas"));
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
      await act(async () => click(container, "Cargar más clínicas"));
      if (scenario === "multi-cursor cycle")
        await act(async () => click(container, "Cargar más clínicas"));
      expect(container.textContent).toContain("integridad del cursor");
      expect(container.textContent).not.toContain("Bad");
      expect(
        [...container.querySelectorAll(".catalog-section button")].some((button) =>
          ["Cargar más clínicas", "Reintentar carga"].includes(button.textContent ?? ""),
        ),
      ).toBe(false);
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

  it("preserves directory and booking state across patient navigation and profile interaction", async () => {
    authState.getToken.mockResolvedValue("ready-token");
    vi.mocked(accessToken).mockResolvedValue("ready-token");
    const calls: string[] = [];
    globalThis.fetch = vi.fn(async (input) => {
      const url = String(input);
      calls.push(url);
      if (url.includes("/generated/georef/provinces.json"))
        return new Response(JSON.stringify([province]));
      if (url.includes("/generated/georef/localities.json"))
        return new Response(JSON.stringify([locality]));
      if (url === "/api/v1/me/profile")
        return new Response(
          JSON.stringify({
            data: {
              user_id: "patient-1",
              first_name: "Ada",
              last_name: "Lovelace",
              document_type: null,
              document_number: null,
              birth_date: null,
              contact_email: null,
              phone: null,
              province: null,
              city: null,
            },
          }),
        );
      if (url === "/api/v1/appointments" || url === "/api/v1/me/memberships")
        return new Response(JSON.stringify({ data: [] }));
      if (url === "/api/v1/admin/me")
        return new Response(
          JSON.stringify({ error: { code: "forbidden", message: "Forbidden" } }),
          { status: 403 },
        );
      if (url.includes("/availability?"))
        return new Response(
          JSON.stringify({
            data: {
              duration_minutes: 30,
              slots: [{ starts_at: "2030-01-02T12:00:00Z", ends_at: "2030-01-02T12:30:00Z" }],
            },
          }),
        );
      if (url.includes("/api/v1/clinics/one"))
        return new Response(
          JSON.stringify({
            data: {
              summary: { id: "1", slug: "one", name: "Applied", timezone: "UTC" },
              profile: null,
              professionals: [{ id: "pro", display_name: "Dr. Pro", service_ids: ["svc"] }],
              services: [{ id: "svc", name: "Consulta", duration_minutes: 30, price_cents: 100 }],
            },
          }),
        );
      if (url === "/api/v1/clinics?limit=20")
        return new Response(
          JSON.stringify({ data: page([{ id: "1", slug: "one", name: "Initial" }], "initial") }),
        );
      if (url === "/api/v1/clinics?name=Applied&province=06&locality=06049050&limit=20")
        return new Response(
          JSON.stringify({
            data: page([{ id: "1", slug: "one", name: "Applied" }], "opaque-next"),
          }),
        );
      if (
        url ===
        "/api/v1/clinics?name=Applied&province=06&locality=06049050&limit=20&cursor=opaque-next"
      )
        return new Response(
          JSON.stringify({ data: page([{ id: "2", slug: "two", name: "Appended" }], null) }),
        );
      throw new Error(`Unexpected endpoint: ${url}`);
    }) as typeof fetch;
    authState.status = "authenticated";
    authState.userId = "patient-1";
    const { container, root } = await renderApp();
    expect(calls).toContain("/api/v1/me/profile");
    const name = container.querySelector("#directory-name") as HTMLInputElement;
    const provinceSelect = container.querySelector("#directory-province") as HTMLSelectElement;
    const localitySelect = container.querySelector("#directory-locality") as HTMLSelectElement;
    const setValue = (element: HTMLInputElement | HTMLSelectElement, value: string) => {
      const setter = Object.getOwnPropertyDescriptor(element.constructor.prototype, "value")?.set;
      setter?.call(element, value);
      element.dispatchEvent(
        new Event(element instanceof HTMLInputElement ? "input" : "change", { bubbles: true }),
      );
    };
    await act(async () => setValue(name, "Applied"));
    await act(async () => setValue(provinceSelect, "06"));
    await act(async () => setValue(localitySelect, "06049050"));
    await act(async () => {
      const form = container.querySelector(".directory-filters-section form") as HTMLFormElement;
      form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(calls).toContain("/api/v1/clinics?name=Applied&province=06&locality=06049050&limit=20");
    await act(async () => setValue(name, "Draft"));
    await act(async () =>
      (container.querySelector(".clinic-card button") as HTMLButtonElement).click(),
    );
    const selects = [
      ...container.querySelectorAll(".clinic-section select"),
    ] as HTMLSelectElement[];
    await act(async () => setValue(selects[0], "pro"));
    await act(async () => setValue(selects[1], "svc"));
    const date = container.querySelector(".clinic-section input[type='date']") as HTMLInputElement;
    await act(async () => setValue(date, "2030-01-02"));
    await act(async () => click(container, "Consultar disponibilidad"));
    await act(async () => undefined);
    expect(calls).toContain(
      "/api/v1/clinics/one/availability?professional_id=pro&service_id=svc&date=2030-01-02",
    );
    const assertBooking = (headings: string[], continuation: boolean) => {
      expect((container.querySelector("#directory-name") as HTMLInputElement).value).toBe("Draft");
      expect((container.querySelector("#directory-province") as HTMLSelectElement).value).toBe(
        "06",
      );
      expect((container.querySelector("#directory-locality") as HTMLSelectElement).value).toBe(
        "06049050",
      );
      expect(
        [...container.querySelectorAll(".clinic-card h3")].map((node) => node.textContent),
      ).toEqual(headings);
      expect(container.querySelector(".clinic-card button")?.getAttribute("aria-pressed")).toBe(
        "true",
      );
      const bookingSelects = [
        ...container.querySelectorAll(".clinic-section select"),
      ] as HTMLSelectElement[];
      expect(bookingSelects[0].value).toBe("pro");
      expect(bookingSelects[1].value).toBe("svc");
      expect(
        (container.querySelector(".clinic-section input[type='date']") as HTMLInputElement).value,
      ).toBe("2030-01-02");
      expect(
        [...container.querySelectorAll(".clinic-section button")].some((button) =>
          button.textContent?.includes("Reservar"),
        ),
      ).toBe(true);
      expect(
        [...container.querySelectorAll(".catalog-section button")].some(
          (button) => button.textContent === "Cargar más clínicas",
        ),
      ).toBe(continuation);
    };
    assertBooking(["Applied"], true);
    const beforeNavigation = calls.length;
    const press = async (selector: string, label: string) => {
      const button = [...container.querySelectorAll<HTMLButtonElement>(selector)].find((item) =>
        item.textContent?.includes(label),
      );
      expect(button).toBeDefined();
      await act(async () => button!.click());
    };
    await press(".patient-header-nav button", "Mis turnos");
    expect(calls).toHaveLength(beforeNavigation);
    expect(container.querySelector(".appointments-section")).not.toBeNull();
    expect(container.querySelector(".directory-filters-section")).toBeNull();
    expect(container.querySelector(".catalog-section")).toBeNull();
    expect(container.querySelector(".clinic-section")).toBeNull();
    await press(".patient-header-nav button", "Buscar turnos");
    expect(calls).toHaveLength(beforeNavigation);
    assertBooking(["Applied"], true);
    await press(".header-actions button", "Mi perfil");
    expect(calls).toHaveLength(beforeNavigation);
    expect(container.querySelector(".profile-form")).not.toBeNull();
    expect((container.querySelector("#profile-first_name") as HTMLInputElement).value).toBe("Ada");
    await press(".profile-form button", "Cancelar");
    expect(calls).toHaveLength(beforeNavigation);
    expect(container.querySelector(".profile-section")).toBeNull();
    assertBooking(["Applied"], true);
    expect(calls.length).toBe(beforeNavigation);
    expect((container.querySelector("#directory-name") as HTMLInputElement).value).toBe("Draft");
    expect(container.querySelector(".clinic-card h3")?.textContent).toBe("Applied");
    expect(container.querySelector(".clinic-card button")?.getAttribute("aria-pressed")).toBe(
      "true",
    );
    expect(container.textContent).toContain("Horarios");
    await act(async () => click(container, "Cargar más clínicas"));
    expect(calls).toHaveLength(beforeNavigation + 1);
    expect(calls.at(-1)).toBe(
      "/api/v1/clinics?name=Applied&province=06&locality=06049050&limit=20&cursor=opaque-next",
    );
    assertBooking(["Applied", "Appended"], false);
    authState.getToken.mockReset();
    vi.mocked(accessToken).mockReset();
    root.unmount();
    container.remove();
  });
});
