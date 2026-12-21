import { vi } from "vitest";

vi.mock("../auth/authClient", () => ({
  accessToken: vi.fn(),
  invalidateSessionIfCurrent: vi.fn(),
}));

import { ApiError, getClinic, listClinics, listClinicsPage } from "../api/client";

const clinic = (slug: string) => ({
  id: slug,
  slug,
  name: slug,
  timezone: "UTC",
  province: null,
  locality: null,
  short_description: null,
});

function response(body: unknown, init: Partial<Response> = {}): Response {
  return {
    ok: true,
    status: 200,
    json: async () => body,
    ...init,
  } as Response;
}

test("returns an empty directory page", async () => {
  globalThis.fetch = vi.fn().mockResolvedValue(response({ items: [], next_cursor: null }));

  await expect(listClinics()).resolves.toEqual([]);
  expect(fetch).toHaveBeenCalledWith("/api/v1/clinics?limit=100", undefined);
});

test("requests a page of twenty and omits empty filters", async () => {
  const item = clinic("page");
  globalThis.fetch = vi.fn().mockResolvedValue(response({ items: [item], next_cursor: null }));

  await expect(
    listClinicsPage({ name: "", province: "", locality: "", limit: 20, cursor: "" }),
  ).resolves.toEqual({ items: [item], next_cursor: null });
  expect(fetch).toHaveBeenCalledWith("/api/v1/clinics?limit=20", undefined);
});

test("serializes combined filters and preserves opaque leading-zero IDs", async () => {
  const item = clinic("filtered");
  globalThis.fetch = vi
    .fn()
    .mockResolvedValue(response({ items: [item], next_cursor: "opaque/next" }));

  await expect(
    listClinicsPage({
      name: "Córdoba",
      province: "02",
      locality: "0205601003",
      limit: 20,
      cursor: "opaque/current",
    }),
  ).resolves.toEqual({ items: [item], next_cursor: "opaque/next" });
  expect(fetch).toHaveBeenCalledWith(
    "/api/v1/clinics?name=C%C3%B3rdoba&province=02&locality=0205601003&limit=20&cursor=opaque%2Fcurrent",
    undefined,
  );
});

test("returns a single directory page as the existing array contract", async () => {
  const item = clinic("single");
  globalThis.fetch = vi
    .fn()
    .mockResolvedValue(response({ data: { items: [item], next_cursor: null } }));

  await expect(listClinics()).resolves.toEqual([item]);
  expect(fetch).toHaveBeenCalledTimes(1);
});

test("follows every cursor page and preserves order", async () => {
  const first = clinic("first");
  const second = clinic("second");
  globalThis.fetch = vi
    .fn()
    .mockResolvedValueOnce(response({ items: [first], next_cursor: "cursor/one" }))
    .mockResolvedValueOnce(response({ items: [second], next_cursor: null }));

  await expect(listClinics()).resolves.toEqual([first, second]);
  expect(fetch).toHaveBeenNthCalledWith(1, "/api/v1/clinics?limit=100", undefined);
  expect(fetch).toHaveBeenNthCalledWith(
    2,
    "/api/v1/clinics?limit=100&cursor=cursor%2Fone",
    undefined,
  );
});

test("rejects a cursor cycle before appending the invalid page", async () => {
  const first = clinic("first");
  const second = clinic("second");
  const third = clinic("third");
  globalThis.fetch = vi
    .fn()
    .mockResolvedValueOnce(response({ items: [first], next_cursor: "cursor/a" }))
    .mockResolvedValueOnce(response({ items: [second], next_cursor: "cursor/b" }))
    .mockResolvedValueOnce(response({ items: [third], next_cursor: "cursor/a" }));

  await expect(listClinics()).rejects.toEqual(
    new ApiError(502, "malformed_response", "The clinic directory returned a repeated cursor."),
  );
  expect(fetch).toHaveBeenCalledTimes(3);
});

test("rejects an immediate repeated cursor before appending the second page", async () => {
  globalThis.fetch = vi
    .fn()
    .mockResolvedValueOnce(response({ items: [clinic("first")], next_cursor: "cursor/a" }))
    .mockResolvedValueOnce(response({ items: [clinic("invalid")], next_cursor: "cursor/a" }));

  await expect(listClinics()).rejects.toEqual(
    new ApiError(502, "malformed_response", "The clinic directory returned a repeated cursor."),
  );
  expect(fetch).toHaveBeenCalledTimes(2);
});

test("loads a populated public clinic detail with profile, professionals, and services", async () => {
  const detail = {
    summary: {
      id: "clinic",
      slug: "public-clinic",
      name: "Public Clinic",
      timezone: "UTC",
      province: "Buenos Aires",
      locality: "La Plata",
      short_description: "Public summary",
    },
    profile: {
      province: "Buenos Aires",
      locality: "La Plata",
      address_line: "Public address",
      postal_code: "1900",
      website_url: "https://clinic.example",
      short_description: "Public summary",
    },
    professionals: [{ id: "professional", display_name: "Dr. Ada", service_ids: ["service"] }],
    services: [{ id: "service", name: "Consultation", duration_minutes: 30, price_cents: 5000 }],
  };
  globalThis.fetch = vi.fn().mockResolvedValue(response({ data: detail }));

  await expect(getClinic("public/clinic")).resolves.toEqual(detail);
  expect(fetch).toHaveBeenCalledWith("/api/v1/clinics/public%2Fclinic", undefined);
});

test("preserves a JSON-null public profile in clinic detail", async () => {
  const detail = {
    summary: {
      id: "clinic",
      slug: "no-profile",
      name: "No Profile Clinic",
      timezone: "UTC",
      province: null,
      locality: null,
      short_description: null,
    },
    profile: null,
    professionals: [],
    services: [],
  };
  globalThis.fetch = vi.fn().mockResolvedValue(response({ data: detail }));

  await expect(getClinic("no-profile")).resolves.toEqual(detail);
  expect(fetch).toHaveBeenCalledWith("/api/v1/clinics/no-profile", undefined);
});

test("propagates a failed page without silently truncating results", async () => {
  const first = clinic("first");
  globalThis.fetch = vi
    .fn()
    .mockResolvedValueOnce(response({ items: [first], next_cursor: "cursor/one" }))
    .mockResolvedValueOnce(
      response(
        { error: { code: "service_unavailable", message: "try again" } },
        { ok: false, status: 503 },
      ),
    );

  await expect(listClinics()).rejects.toEqual(
    new ApiError(503, "service_unavailable", "try again"),
  );
  expect(fetch).toHaveBeenCalledTimes(2);
});
