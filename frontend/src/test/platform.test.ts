import { beforeEach, expect, test, vi } from "vitest";

const token = vi.hoisted(() => vi.fn());
vi.mock("../auth/authClient", () => ({ accessToken: token, invalidateSessionIfCurrent: vi.fn() }));

import {
  assignClinicOwner,
  getPlatformAuthority,
  listAdminClinics,
  revokeClinicOwner,
} from "../api/platformAdministration";

beforeEach(() => {
  token.mockResolvedValue("platform-token");
  globalThis.fetch = vi.fn().mockResolvedValue({
    ok: true,
    status: 200,
    json: async () => ({ data: { items: [], next_cursor: null } }),
  } as Response);
});

test("requests active platform authority through the authenticated client", async () => {
  await getPlatformAuthority();
  expect(fetch).toHaveBeenCalledWith("/api/v1/admin/me", {
    headers: { authorization: "Bearer platform-token", "content-type": "application/json" },
  });
});

test("encodes an opaque clinic cursor without reconstructing it", async () => {
  await listAdminClinics(2, "name|opaque cursor/1");
  expect(fetch).toHaveBeenCalledWith(
    "/api/v1/admin/clinics?limit=2&cursor=name%7Copaque+cursor%2F1",
    { headers: { authorization: "Bearer platform-token", "content-type": "application/json" } },
  );
});

test("returns typed paginated clinic data", async () => {
  vi.mocked(fetch).mockResolvedValueOnce({
    ok: true,
    status: 200,
    json: async () => ({
      items: [
        {
          clinic_id: "clinic-1",
          name: "Central",
          slug: "central",
          timezone: "UTC",
          publication_status: "draft",
          created_at: "2026-01-01T00:00:00Z",
        },
      ],
      next_cursor: "opaque",
    }),
  } as Response);
  await expect(listAdminClinics()).resolves.toMatchObject({
    next_cursor: "opaque",
    items: [{ clinic_id: "clinic-1", publication_status: "draft" }],
  });
});

test("does not infer authority when discovery returns forbidden", async () => {
  vi.mocked(fetch).mockResolvedValueOnce({
    ok: false,
    status: 403,
    json: async () => ({ error: { code: "forbidden", message: "no" } }),
  } as Response);
  await expect(getPlatformAuthority()).rejects.toMatchObject({ status: 403, code: "forbidden" });
});

test("fails closed for unavailable authority discovery", async () => {
  vi.mocked(fetch).mockResolvedValueOnce({
    ok: false,
    status: 503,
    json: async () => ({ error: { code: "unavailable", message: "later" } }),
  } as Response);
  await expect(getPlatformAuthority()).rejects.toMatchObject({ status: 503 });
});

test("assign_owner_sends_authenticated_put_with_encoded_identifiers", async () => {
  vi.mocked(fetch).mockResolvedValueOnce({
    ok: true,
    status: 200,
    json: async () => ({
      clinic_id: "clinic/id",
      user_id: "user/id",
      status: "active",
      roles: ["owner", "secretary"],
    }),
  } as Response);
  await expect(assignClinicOwner("clinic/id", "user/id")).resolves.toMatchObject({
    user_id: "user/id",
    roles: ["owner", "secretary"],
  });
  expect(fetch).toHaveBeenCalledWith("/api/v1/admin/clinics/clinic%2Fid/owners/user%2Fid", {
    method: "PUT",
    body: "{}",
    headers: { authorization: "Bearer platform-token", "content-type": "application/json" },
  });
});

test("revoke_owner_accepts_empty_http_204_response", async () => {
  vi.mocked(fetch).mockResolvedValueOnce({
    ok: true,
    status: 204,
    json: vi.fn(() => {
      throw new Error("204 responses must not be parsed");
    }),
  } as unknown as Response);
  await expect(revokeClinicOwner("clinic/id", "user/id")).resolves.toBeUndefined();
  expect(fetch).toHaveBeenCalledWith("/api/v1/admin/clinics/clinic%2Fid/owners/user%2Fid", {
    method: "DELETE",
    headers: { authorization: "Bearer platform-token", "content-type": "application/json" },
  });
});
