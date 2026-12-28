import { apiRequest, setCsrfToken } from "./apiClient";
import type {
  AccountType,
  AdminUserItem,
  AuditEventItem,
  AuthUser,
  ClinicCalendarResponse,
  ConfirmationMode,
  DocumentType,
  InstitutionalClinic,
  InstitutionalProfessional,
  InstitutionalService,
  InvitationPreview,
  LegalAcceptanceItem,
  LegalDocument,
  OrganizationInvitationItem,
  OrganizationItem,
  OrganizationMembershipItem,
  ProfessionalScheduleItem,
  ProfessionalTimeOffItem,
  PublicAvailabilityResponse,
  PublicClinicDetail,
  PublicClinicSummary,
  SessionItem
} from "../types/api";

// Auth & Session
export async function getCurrentLegalDocuments(locale = "es-AR"): Promise<LegalDocument[]> {
  return apiRequest<LegalDocument[]>(`/legal_documents/current?locale=${encodeURIComponent(locale)}`);
}

export interface RegisterPayload {
  account_type: "patient" | "clinic_staff";
  email: string;
  password: string;
  password_confirmation: string;
  first_name: string;
  last_name: string;
  phone?: string;
  birth_date?: string;
  document_type?: DocumentType;
  document_number?: string;
  document_country?: string;
  legal_document_ids: number[];
}

export function registerAccount(payload: RegisterPayload): Promise<{ status: string; message: string }> {
  return apiRequest("/auth/registrations", {
    method: "POST",
    body: { registration: payload }
  });
}

export function confirmEmail(token: string): Promise<{ verified: boolean; account_type: AccountType; message: string }> {
  return apiRequest("/auth/confirmations", {
    method: "POST",
    body: { token }
  });
}

export function resendConfirmation(email: string, accountType: "patient" | "clinic_staff"): Promise<{ message: string }> {
  return apiRequest("/auth/confirmations/resend", {
    method: "POST",
    body: { email, account_type: accountType }
  });
}

export async function login(payload: {
  email: string;
  password: string;
  account_type: AccountType;
}): Promise<AuthUser> {
  const data = await apiRequest<{ user: AuthUser; csrf_token: string }>("/auth/sessions", {
    method: "POST",
    body: { session: payload }
  });
  setCsrfToken(data.csrf_token);
  return data.user;
}

export async function fetchCurrentSession(): Promise<AuthUser | null> {
  try {
    const data = await apiRequest<{ user: AuthUser; csrf_token: string }>("/auth/session");
    setCsrfToken(data.csrf_token);
    return data.user;
  } catch {
    return null;
  }
}

export async function logout(): Promise<void> {
  await apiRequest<void>("/auth/session", { method: "DELETE" });
  setCsrfToken(null);
}

export function listActiveSessions(): Promise<SessionItem[]> {
  return apiRequest<SessionItem[]>("/auth/sessions");
}

export function revokeSession(publicId: string): Promise<void> {
  return apiRequest<void>(`/auth/sessions/${encodeURIComponent(publicId)}`, { method: "DELETE" });
}

export function revokeOtherSessions(includeCurrent = false): Promise<void> {
  return apiRequest<void>(`/auth/sessions?include_current=${includeCurrent ? "true" : "false"}`, {
    method: "DELETE"
  });
}

export function requestPasswordReset(email: string, accountType: AccountType): Promise<{ message: string }> {
  return apiRequest("/auth/password_resets", {
    method: "POST",
    body: { password_reset: { email, account_type: accountType } }
  });
}

export function completePasswordReset(payload: {
  token: string;
  password: string;
  password_confirmation: string;
}): Promise<{ message: string }> {
  return apiRequest("/auth/password_resets", {
    method: "PUT",
    body: { password_reset: payload }
  });
}

// Self-service Me
export function updateMyProfile(payload: {
  profile?: { first_name?: string; last_name?: string; phone?: string | null };
  patient_profile?: {
    document_type?: DocumentType | null;
    document_number?: string | null;
    document_country?: string | null;
  };
}): Promise<AuthUser> {
  return apiRequest<AuthUser>("/me/profile", {
    method: "PATCH",
    body: payload
  });
}

export async function changeMyPassword(payload: {
  current_password: string;
  password: string;
  password_confirmation: string;
}): Promise<{ message: string }> {
  const data = await apiRequest<{ message: string; csrf_token: string }>("/me/password", {
    method: "PUT",
    body: { password_change: payload }
  });
  setCsrfToken(data.csrf_token);
  return { message: data.message };
}

export function listMyLegalAcceptances(): Promise<LegalAcceptanceItem[]> {
  return apiRequest<LegalAcceptanceItem[]>("/me/legal_acceptances");
}

export function acceptLegalDocument(legalDocumentId: number): Promise<LegalAcceptanceItem> {
  return apiRequest<LegalAcceptanceItem>("/me/legal_acceptances", {
    method: "POST",
    body: { legal_document_id: legalDocumentId }
  });
}

export async function deactivateMyAccount(): Promise<{ status: string; message: string }> {
  const res = await apiRequest<{ status: string; message: string }>("/me/deactivate", {
    method: "POST"
  });
  setCsrfToken(null);
  return res;
}

// Organizations, Memberships & Invitations
export function listMyOrganizations(): Promise<OrganizationItem[]> {
  return apiRequest<OrganizationItem[]>("/organizations");
}

export function createOrganization(payload: {
  legal_name: string;
  display_name: string;
  tax_id?: string;
  contact_email?: string;
  contact_phone?: string;
}): Promise<OrganizationItem> {
  return apiRequest<OrganizationItem>("/organizations", {
    method: "POST",
    body: { organization: payload }
  });
}

export function updateOrganization(
  publicId: string,
  payload: {
    legal_name?: string;
    display_name?: string;
    tax_id?: string;
    contact_email?: string;
    contact_phone?: string;
  }
): Promise<OrganizationItem> {
  return apiRequest<OrganizationItem>(`/organizations/${encodeURIComponent(publicId)}`, {
    method: "PATCH",
    body: { organization: payload }
  });
}

export function submitOrganizationForReview(publicId: string): Promise<OrganizationItem> {
  return apiRequest<OrganizationItem>(`/organizations/${encodeURIComponent(publicId)}/submit_review`, {
    method: "POST"
  });
}

export function listOrganizationMemberships(orgPublicId: string): Promise<OrganizationMembershipItem[]> {
  return apiRequest<OrganizationMembershipItem[]>(
    `/organizations/${encodeURIComponent(orgPublicId)}/memberships`
  );
}

export function revokeOrganizationMembership(
  orgPublicId: string,
  membershipPublicId: string
): Promise<OrganizationMembershipItem> {
  return apiRequest<OrganizationMembershipItem>(
    `/organizations/${encodeURIComponent(orgPublicId)}/memberships/${encodeURIComponent(membershipPublicId)}/revoke`,
    { method: "POST" }
  );
}

export function listOrganizationInvitations(orgPublicId: string): Promise<OrganizationInvitationItem[]> {
  return apiRequest<OrganizationInvitationItem[]>(
    `/organizations/${encodeURIComponent(orgPublicId)}/invitations`
  );
}

export function createOrganizationInvitation(
  orgPublicId: string,
  email: string
): Promise<OrganizationInvitationItem> {
  return apiRequest<OrganizationInvitationItem>(
    `/organizations/${encodeURIComponent(orgPublicId)}/invitations`,
    { method: "POST", body: { invitation: { email } } }
  );
}

export function revokeOrganizationInvitation(
  orgPublicId: string,
  invitationPublicId: string
): Promise<OrganizationInvitationItem> {
  return apiRequest<OrganizationInvitationItem>(
    `/organizations/${encodeURIComponent(orgPublicId)}/invitations/${encodeURIComponent(invitationPublicId)}/revoke`,
    { method: "POST" }
  );
}

export function previewInvitation(token: string): Promise<InvitationPreview> {
  return apiRequest<InvitationPreview>(`/invitations/${encodeURIComponent(token)}`);
}

export function acceptInvitation(token: string): Promise<{
  membership: OrganizationMembershipItem;
  organization: OrganizationItem;
}> {
  return apiRequest("/invitations/accept", {
    method: "POST",
    body: { token }
  });
}

// Phase 2 — Clinics & Public Discovery
export function getInstitutionalClinic(orgPublicId: string): Promise<InstitutionalClinic | null> {
  return apiRequest<InstitutionalClinic | null>(`/organizations/${encodeURIComponent(orgPublicId)}/clinic`);
}

export interface ClinicMutationPayload {
  name: string;
  slug: string;
  description?: string;
  address_line?: string;
  city?: string;
  province?: string;
  postal_code?: string;
  phone?: string;
  timezone?: string;
  confirmation_mode?: ConfirmationMode;
  slot_interval_minutes?: number;
  availability_horizon_days?: number;
}

export function createInstitutionalClinic(
  orgPublicId: string,
  payload: ClinicMutationPayload
): Promise<InstitutionalClinic> {
  return apiRequest<InstitutionalClinic>(`/organizations/${encodeURIComponent(orgPublicId)}/clinic`, {
    method: "POST",
    body: { clinic: payload }
  });
}

export function updateInstitutionalClinic(
  orgPublicId: string,
  payload: Partial<ClinicMutationPayload>
): Promise<InstitutionalClinic> {
  return apiRequest<InstitutionalClinic>(`/organizations/${encodeURIComponent(orgPublicId)}/clinic`, {
    method: "PATCH",
    body: { clinic: payload }
  });
}

export function publishClinic(orgPublicId: string): Promise<InstitutionalClinic> {
  return apiRequest<InstitutionalClinic>(`/organizations/${encodeURIComponent(orgPublicId)}/clinic/publish`, {
    method: "POST"
  });
}

export function unpublishClinic(orgPublicId: string): Promise<InstitutionalClinic> {
  return apiRequest<InstitutionalClinic>(`/organizations/${encodeURIComponent(orgPublicId)}/clinic/unpublish`, {
    method: "POST"
  });
}

export function listPublicClinics(query = ""): Promise<PublicClinicSummary[]> {
  const qs = query.trim() ? `?q=${encodeURIComponent(query.trim())}` : "";
  return apiRequest<PublicClinicSummary[]>(`/public/clinics${qs}`);
}

export function getPublicClinicDetail(slug: string): Promise<PublicClinicDetail> {
  return apiRequest<PublicClinicDetail>(`/public/clinics/${encodeURIComponent(slug)}`);
}

// Phase 4 — Scheduling, Time-Offs, Centralized Calendar & Public Availability
export function listProfessionalSchedules(
  orgPublicId: string,
  professionalPublicId: string
): Promise<ProfessionalScheduleItem[]> {
  return apiRequest<ProfessionalScheduleItem[]>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals/${encodeURIComponent(professionalPublicId)}/schedules`
  );
}

export function createProfessionalSchedule(
  orgPublicId: string,
  professionalPublicId: string,
  payload: {
    day_of_week: number;
    start_time: string;
    end_time: string;
    active?: boolean;
    split_overnight?: boolean;
  }
): Promise<ProfessionalScheduleItem[]> {
  return apiRequest<ProfessionalScheduleItem[]>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals/${encodeURIComponent(professionalPublicId)}/schedules`,
    { method: "POST", body: { schedule: payload } }
  );
}

export function updateProfessionalSchedule(
  orgPublicId: string,
  professionalPublicId: string,
  schedulePublicId: string,
  payload: Partial<{ day_of_week: number; start_time: string; end_time: string; active: boolean }>
): Promise<ProfessionalScheduleItem> {
  return apiRequest<ProfessionalScheduleItem>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals/${encodeURIComponent(professionalPublicId)}/schedules/${encodeURIComponent(schedulePublicId)}`,
    { method: "PATCH", body: { schedule: payload } }
  );
}

export function deleteProfessionalSchedule(
  orgPublicId: string,
  professionalPublicId: string,
  schedulePublicId: string
): Promise<void> {
  return apiRequest<void>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals/${encodeURIComponent(professionalPublicId)}/schedules/${encodeURIComponent(schedulePublicId)}`,
    { method: "DELETE" }
  );
}

export function listProfessionalTimeOffs(
  orgPublicId: string,
  professionalPublicId: string
): Promise<ProfessionalTimeOffItem[]> {
  return apiRequest<ProfessionalTimeOffItem[]>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals/${encodeURIComponent(professionalPublicId)}/time_offs`
  );
}

export function createProfessionalTimeOff(
  orgPublicId: string,
  professionalPublicId: string,
  payload: {
    start_date: string;
    end_date: string;
    start_time?: string;
    end_time?: string;
    all_day: boolean;
    reason?: string;
  }
): Promise<ProfessionalTimeOffItem> {
  return apiRequest<ProfessionalTimeOffItem>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals/${encodeURIComponent(professionalPublicId)}/time_offs`,
    { method: "POST", body: { time_off: payload } }
  );
}

export function deleteProfessionalTimeOff(
  orgPublicId: string,
  professionalPublicId: string,
  timeOffPublicId: string
): Promise<void> {
  return apiRequest<void>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals/${encodeURIComponent(professionalPublicId)}/time_offs/${encodeURIComponent(timeOffPublicId)}`,
    { method: "DELETE" }
  );
}

export function getClinicCalendar(
  orgPublicId: string,
  params: { start_date: string; end_date: string; professional_public_id?: string }
): Promise<ClinicCalendarResponse> {
  const qs = new URLSearchParams({
    start_date: params.start_date,
    end_date: params.end_date
  });
  if (params.professional_public_id) {
    qs.set("professional_public_id", params.professional_public_id);
  }
  return apiRequest<ClinicCalendarResponse>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/calendar?${qs.toString()}`
  );
}

export function getPublicAvailability(
  slug: string,
  params: { professional_public_id: string; service_public_id: string; date: string }
): Promise<PublicAvailabilityResponse> {
  const qs = new URLSearchParams(params);
  return apiRequest<PublicAvailabilityResponse>(
    `/public/clinics/${encodeURIComponent(slug)}/availability?${qs.toString()}`
  );
}

// Phase 3 — Professionals & Services
export function listProfessionals(orgPublicId: string): Promise<InstitutionalProfessional[]> {
  return apiRequest<InstitutionalProfessional[]>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals`
  );
}

export function createProfessional(
  orgPublicId: string,
  payload: {
    first_name: string;
    last_name: string;
    specialty: string;
    license_number?: string;
    bio?: string;
    active?: boolean;
  }
): Promise<InstitutionalProfessional> {
  return apiRequest<InstitutionalProfessional>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals`,
    { method: "POST", body: { professional: payload } }
  );
}

export function updateProfessional(
  orgPublicId: string,
  publicId: string,
  payload: Partial<{
    first_name: string;
    last_name: string;
    specialty: string;
    license_number: string;
    bio: string;
    active: boolean;
  }>
): Promise<InstitutionalProfessional> {
  return apiRequest<InstitutionalProfessional>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals/${encodeURIComponent(publicId)}`,
    { method: "PATCH", body: { professional: payload } }
  );
}

export function updateProfessionalServices(
  orgPublicId: string,
  professionalPublicId: string,
  servicePublicIds: string[]
): Promise<InstitutionalProfessional> {
  return apiRequest<InstitutionalProfessional>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/professionals/${encodeURIComponent(professionalPublicId)}/services`,
    { method: "PUT", body: { service_public_ids: servicePublicIds } }
  );
}

export function listServices(orgPublicId: string): Promise<InstitutionalService[]> {
  return apiRequest<InstitutionalService[]>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/services`
  );
}

export function createService(
  orgPublicId: string,
  payload: {
    name: string;
    description?: string;
    duration_minutes: number;
    price_cents: number;
    currency?: string;
    active?: boolean;
  }
): Promise<InstitutionalService> {
  return apiRequest<InstitutionalService>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/services`,
    { method: "POST", body: { service: payload } }
  );
}

export function updateService(
  orgPublicId: string,
  publicId: string,
  payload: Partial<{
    name: string;
    description: string;
    duration_minutes: number;
    price_cents: number;
    currency: string;
    active: boolean;
  }>
): Promise<InstitutionalService> {
  return apiRequest<InstitutionalService>(
    `/organizations/${encodeURIComponent(orgPublicId)}/clinic/services/${encodeURIComponent(publicId)}`,
    { method: "PATCH", body: { service: payload } }
  );
}

// Admin Portal
export function listAdminOrganizations(status = ""): Promise<OrganizationItem[]> {
  const qs = status ? `?status=${encodeURIComponent(status)}` : "";
  return apiRequest<OrganizationItem[]>(`/admin/organizations${qs}`);
}

export function approveAdminOrganization(publicId: string): Promise<OrganizationItem> {
  return apiRequest<OrganizationItem>(`/admin/organizations/${encodeURIComponent(publicId)}/approve`, {
    method: "POST"
  });
}

export function rejectAdminOrganization(publicId: string, reason: string): Promise<OrganizationItem> {
  return apiRequest<OrganizationItem>(`/admin/organizations/${encodeURIComponent(publicId)}/reject`, {
    method: "POST",
    body: { rejection_reason: reason }
  });
}

export function suspendAdminOrganization(publicId: string): Promise<OrganizationItem> {
  return apiRequest<OrganizationItem>(`/admin/organizations/${encodeURIComponent(publicId)}/suspend`, {
    method: "POST"
  });
}

export function reinstateAdminOrganization(publicId: string): Promise<OrganizationItem> {
  return apiRequest<OrganizationItem>(`/admin/organizations/${encodeURIComponent(publicId)}/reinstate`, {
    method: "POST"
  });
}

export function closeAdminOrganization(publicId: string): Promise<OrganizationItem> {
  return apiRequest<OrganizationItem>(`/admin/organizations/${encodeURIComponent(publicId)}/close`, {
    method: "POST"
  });
}

export function listAdminUsers(filters?: { account_type?: string; status?: string }): Promise<AdminUserItem[]> {
  const params = new URLSearchParams();
  if (filters?.account_type) params.set("account_type", filters.account_type);
  if (filters?.status) params.set("status", filters.status);
  const qs = params.toString() ? `?${params.toString()}` : "";
  return apiRequest<AdminUserItem[]>(`/admin/users${qs}`);
}

export function suspendAdminUser(publicId: string): Promise<{ public_id: string; status: string }> {
  return apiRequest(`/admin/users/${encodeURIComponent(publicId)}/suspend`, { method: "POST" });
}

export function reactivateAdminUser(publicId: string): Promise<{ public_id: string; status: string }> {
  return apiRequest(`/admin/users/${encodeURIComponent(publicId)}/reactivate`, { method: "POST" });
}

export function listAdminAuditEvents(): Promise<AuditEventItem[]> {
  return apiRequest<AuditEventItem[]>("/admin/audit_events");
}
