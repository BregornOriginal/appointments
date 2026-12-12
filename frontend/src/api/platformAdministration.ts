import { authenticatedRequest } from "./client";

export interface PlatformAuthority {
  user_id: string;
  status: "active";
}

export interface AdminClinic {
  clinic_id: string;
  name: string;
  slug: string;
  timezone: string;
  publication_status: "draft" | "published";
  created_at: string;
}

export interface PaginatedClinicResponse {
  items: AdminClinic[];
  next_cursor: string | null;
}

export interface ClinicOwnerMembership {
  clinic_id: string;
  user_id: string;
  status: string;
  roles: string[];
}

export interface EligibleOwner {
  user_id: string;
}

export interface PaginatedClinicOwnerResponse {
  items: ClinicOwnerMembership[];
  next_cursor: string | null;
}

export interface PaginatedEligibleOwnerResponse {
  items: EligibleOwner[];
  next_cursor: string | null;
}

export function getPlatformAuthority(): Promise<PlatformAuthority> {
  return authenticatedRequest("/admin/me");
}

export function listAdminClinics(limit = 50, cursor?: string): Promise<PaginatedClinicResponse> {
  const params = new URLSearchParams({ limit: String(limit) });
  if (cursor) params.set("cursor", cursor);
  return authenticatedRequest(`/admin/clinics?${params.toString()}`);
}

export function getAdminClinic(clinicId: string): Promise<AdminClinic> {
  return authenticatedRequest(`/admin/clinics/${encodeURIComponent(clinicId)}`);
}

export function listAdminClinicOwners(
  clinicId: string,
  limit = 50,
  cursor?: string,
): Promise<PaginatedClinicOwnerResponse> {
  const params = new URLSearchParams({ limit: String(limit) });
  if (cursor) params.set("cursor", cursor);
  return authenticatedRequest(
    `/admin/clinics/${encodeURIComponent(clinicId)}/owners?${params.toString()}`,
  );
}

export function listEligibleOwners(
  limit = 50,
  cursor?: string,
  userIdPrefix?: string,
): Promise<PaginatedEligibleOwnerResponse> {
  const params = new URLSearchParams({ limit: String(limit) });
  if (cursor) params.set("cursor", cursor);
  if (userIdPrefix) params.set("user_id_prefix", userIdPrefix);
  return authenticatedRequest(`/admin/users/eligible-owners?${params.toString()}`);
}

export function assignClinicOwner(
  clinicId: string,
  userId: string,
): Promise<ClinicOwnerMembership> {
  return authenticatedRequest(
    `/admin/clinics/${encodeURIComponent(clinicId)}/owners/${encodeURIComponent(userId)}`,
    { method: "PUT", body: "{}" },
  );
}

export function revokeClinicOwner(clinicId: string, userId: string): Promise<void> {
  return authenticatedRequest(
    `/admin/clinics/${encodeURIComponent(clinicId)}/owners/${encodeURIComponent(userId)}`,
    { method: "DELETE" },
  );
}
export function createAdminClinic(input: {
  name: string;
  slug: string;
  timezone: string;
}): Promise<AdminClinic> {
  return authenticatedRequest("/admin/clinics", { method: "POST", body: JSON.stringify(input) });
}
export function publishAdminClinic(clinicId: string): Promise<AdminClinic> {
  return authenticatedRequest(`/admin/clinics/${encodeURIComponent(clinicId)}/publish`, {
    method: "POST",
    body: "{}",
  });
}
export function unpublishAdminClinic(clinicId: string): Promise<AdminClinic> {
  return authenticatedRequest(`/admin/clinics/${encodeURIComponent(clinicId)}/unpublish`, {
    method: "POST",
    body: "{}",
  });
}
