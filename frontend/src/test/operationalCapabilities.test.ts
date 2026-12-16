import { describe, expect, test } from "vitest";
import { deriveCapabilities, effectiveRoles } from "../operational/capabilities";

const membership = (roles: string[], status: "active" | "inactive" = "active") => ({
  clinic_id: "clinic",
  user_id: "user",
  status,
  roles,
});

describe("operational capability model", () => {
  test("owner receives management capabilities", () => {
    const capabilities = deriveCapabilities(membership(["owner"]));
    expect(capabilities.manageProfessionals).toBe(true);
    expect(capabilities.manageSchedules).toBe(true);
    expect(capabilities.manageAccountLinkage).toBe(true);
  });

  test("secretary is read-only and can list staff", () => {
    const capabilities = deriveCapabilities(membership(["secretary"]));
    expect(capabilities.readSchedules).toBe(true);
    expect(capabilities.listMemberships).toBe(true);
    expect(capabilities.manageServices).toBe(false);
    expect(capabilities.manageMemberships).toBe(false);
  });

  test("professional is limited to read and does not gain linkage management", () => {
    const capabilities = deriveCapabilities(membership(["professional"]));
    expect(capabilities.readSchedules).toBe(true);
    expect(capabilities.manageSchedules).toBe(false);
    expect(capabilities.readAccountLinkage).toBe(false);
    expect(capabilities.listMemberships).toBe(false);
  });

  test("multiple roles form a union and unknown roles remain conservative", () => {
    const union = deriveCapabilities(membership(["secretary", "professional"]));
    expect(union.readSchedules).toBe(true);
    expect(union.listMemberships).toBe(true);
    expect(union.manageSchedules).toBe(false);
    expect(deriveCapabilities(membership(["global-admin"])).readClinic).toBe(false);
    expect(effectiveRoles(membership(["owner", "unknown"]))).toEqual(["owner"]);
  });

  test("inactive memberships grant no operational capability", () => {
    expect(deriveCapabilities(membership(["owner"], "inactive")).readClinic).toBe(false);
    expect(effectiveRoles(membership(["owner"], "inactive"))).toEqual([]);
  });
});
