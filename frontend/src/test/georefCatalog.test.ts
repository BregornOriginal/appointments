import { describe, expect, it, vi } from "vitest";
import { loadGeographicCatalog } from "../georef/catalog";

describe("same-origin geographic catalog loader", () => {
  it("loads typed province and locality assets without changing identifiers", async () => {
    const fetchMock = vi.fn<typeof fetch>((input) => {
      const path = String(input);
      const body = path.endsWith("provinces.json")
        ? [{ id: "06", name: "Buenos Aires" }]
        : [
            {
              id: "06049050",
              province_id: "06",
              name: "16 de Julio",
              department_id: "06049",
              department_name: "Azul",
              category: "Localidad simple",
            },
          ];
      return Promise.resolve(new Response(JSON.stringify(body), { status: 200 }));
    });

    const catalog = await loadGeographicCatalog(fetchMock);

    expect(fetchMock).toHaveBeenCalledWith("/generated/georef/provinces.json");
    expect(fetchMock).toHaveBeenCalledWith("/generated/georef/localities.json");
    expect(catalog.provinces[0].id).toBe("06");
    expect(catalog.localities[0].id).toBe("06049050");
    expect(catalog.localities[0].province_id).toBe(catalog.provinces[0].id);
  });

  it("propagates HTTP failures", async () => {
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(new Response("unavailable", { status: 503, statusText: "Unavailable" })),
    );

    await expect(loadGeographicCatalog(fetchMock)).rejects.toThrow(
      "geographic catalog request failed: 503 Unavailable",
    );
  });

  it("propagates JSON parsing failures", async () => {
    const fetchMock = vi.fn<typeof fetch>(() =>
      Promise.resolve(new Response("not-json", { status: 200 })),
    );

    await expect(loadGeographicCatalog(fetchMock)).rejects.toThrow();
  });
});
