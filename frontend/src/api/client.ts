import type {
  Appointment,
  Availability,
  ClinicDetail,
  ClinicSummary,
  CreateAppointmentRequest,
  PublicClinicPage,
  PublicClinicQuery,
} from "../types/appointments";
import { accessToken, invalidateSessionIfCurrent } from "../auth/authClient";
import type { PatientProfile, PatientProfileInput } from "../types/profile";

export class ApiError extends Error {
  constructor(
    public status: number,
    public code: string,
    message: string,
  ) {
    super(message);
  }
}
export type ClinicRole = "owner" | "secretary" | "professional";
export interface ClinicMembership {
  clinic_id: string;
  user_id: string;
  status: "active" | "inactive";
  roles: string[];
}
export interface CreatedAccount {
  user_id: string;
  subject: string;
  account_type: "clinic-owner" | "professional" | "secretary";
  clinic_id: string | null;
}
export function createAccount(input: {
  username: string;
  email: string;
  first_name: string;
  last_name: string;
  temporary_password: string;
  account_type: CreatedAccount["account_type"];
  clinic_id?: string;
}): Promise<CreatedAccount> {
  return authenticatedRequest("/management/accounts", {
    method: "POST",
    body: JSON.stringify(input),
  });
}
export interface ProfessionalAccountLinkage {
  clinic_id: string;
  professional_id: string;
  user_id: string | null;
}
export interface ManagementClinic {
  id: string;
  name: string;
  slug: string;
  timezone: string;
  publication_status: "draft" | "published";
}
export interface OwnProfessional {
  clinic_id: string;
  professional_id: string | null;
  professional_name?: string | null;
}
export interface Page<T> {
  items: T[];
  next_cursor: string | null;
}
export interface Professional {
  professional_id: string;
  clinic_id: string;
  name: string;
  active: boolean;
}
export interface Service {
  service_id: string;
  clinic_id: string;
  name: string;
  duration_minutes: number;
  price_cents: number;
  active: boolean;
}
export interface ScheduleInterval {
  day_of_week: number;
  start_time: string;
  end_time: string;
}
export interface WeeklySchedule {
  clinic_id: string;
  professional_id: string;
  intervals: ScheduleInterval[];
}
export async function authenticatedRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const authenticated = await auth();
  return api(
    path,
    { ...init, headers: { ...authenticated.headers, ...init?.headers } },
    authenticated.token,
  );
}
async function api<T>(path: string, init?: RequestInit, requestToken?: string): Promise<T> {
  const response = await fetch(`/api/v1${path}`, init);
  const payload = response.status === 204 ? undefined : await response.json().catch(() => ({}));
  if (response.status === 401 && requestToken) invalidateSessionIfCurrent(requestToken);
  if (!response.ok)
    throw new ApiError(
      response.status,
      payload?.error?.code ?? "unknown_error",
      payload?.error?.message ?? "Request failed",
    );
  return (payload?.data ?? payload) as T;
}
export function listClinics(): Promise<ClinicSummary[]> {
  return listAllPublicClinics();
}

export function listClinicsPage(query: PublicClinicQuery = {}): Promise<PublicClinicPage> {
  const params = new URLSearchParams();
  if (query.name) params.set("name", query.name);
  if (query.province) params.set("province", query.province);
  if (query.locality) params.set("locality", query.locality);
  if (query.limit !== undefined) params.set("limit", String(query.limit));
  if (query.cursor) params.set("cursor", query.cursor);
  const suffix = params.toString();
  return api<PublicClinicPage>(suffix ? `/clinics?${suffix}` : "/clinics");
}

async function listAllPublicClinics(): Promise<ClinicSummary[]> {
  const items: ClinicSummary[] = [];
  const seenCursors = new Set<string>();
  let cursor: string | undefined;

  do {
    const page = await listClinicsPage({ limit: 100, cursor });
    if (page.next_cursor && seenCursors.has(page.next_cursor)) {
      throw new ApiError(
        502,
        "malformed_response",
        "The clinic directory returned a repeated cursor.",
      );
    }
    items.push(...page.items);
    if (!page.next_cursor) return items;
    seenCursors.add(page.next_cursor);
    cursor = page.next_cursor;
  } while (cursor);

  return items;
}
export function getClinic(slug: string): Promise<ClinicDetail> {
  return api(`/clinics/${encodeURIComponent(slug)}`);
}
export function getAvailability(
  slug: string,
  professionalId: string,
  serviceId: string,
  date: string,
): Promise<Availability> {
  const params = new URLSearchParams({
    professional_id: professionalId,
    service_id: serviceId,
    date,
  });
  return api(`/clinics/${encodeURIComponent(slug)}/availability?${params}`);
}
async function auth(): Promise<{ headers: HeadersInit; token: string }> {
  const token = await accessToken();
  if (!token) throw new ApiError(401, "unauthorized", "Iniciá sesión para continuar.");
  return {
    headers: { "content-type": "application/json", authorization: `Bearer ${token}` },
    token,
  };
}
export async function listAppointments(): Promise<Appointment[]> {
  const authenticated = await auth();
  const result = await api<unknown>(
    "/appointments",
    { headers: authenticated.headers },
    authenticated.token,
  );
  if (!Array.isArray(result))
    throw new ApiError(502, "malformed_response", "La respuesta de turnos no es válida.");
  return result as Appointment[];
}

export async function createAppointment(request: CreateAppointmentRequest): Promise<Appointment> {
  const authenticated = await auth();
  return api(
    "/appointments",
    {
      method: "POST",
      headers: authenticated.headers,
      body: JSON.stringify(request),
    },
    authenticated.token,
  );
}
export async function getProfile(): Promise<PatientProfile> {
  const authenticated = await auth();
  return api("/me/profile", { headers: authenticated.headers }, authenticated.token);
}
export async function saveProfile(input: PatientProfileInput): Promise<PatientProfile> {
  const authenticated = await auth();
  return api(
    "/me/profile",
    { method: "PUT", headers: authenticated.headers, body: JSON.stringify(input) },
    authenticated.token,
  );
}

export function listMyMemberships(): Promise<ClinicMembership[]> {
  return authenticatedRequest("/me/memberships");
}

export function getManagementClinic(clinicId: string): Promise<ManagementClinic> {
  return authenticatedRequest(`/management/clinics/${encodeURIComponent(clinicId)}`);
}

export function getOwnProfessional(clinicId: string): Promise<OwnProfessional> {
  return authenticatedRequest(`/me/memberships/${encodeURIComponent(clinicId)}/professional`);
}
export function listClinicMemberships(clinicId: string): Promise<ClinicMembership[]> {
  return authenticatedRequest(managementPath(clinicId, "memberships"));
}
export function saveClinicMembership(
  clinicId: string,
  userId: string,
  input: Pick<ClinicMembership, "status" | "roles">,
): Promise<ClinicMembership> {
  return authenticatedRequest(
    `${managementPath(clinicId, "memberships")}/${encodeURIComponent(userId)}`,
    { method: "PUT", body: JSON.stringify(input) },
  );
}
export function getProfessionalAccount(
  clinicId: string,
  professionalId: string,
): Promise<ProfessionalAccountLinkage> {
  return authenticatedRequest(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(professionalId)}/account`,
  );
}
export function linkProfessionalAccount(
  clinicId: string,
  professionalId: string,
  userId: string,
): Promise<ProfessionalAccountLinkage> {
  return authenticatedRequest(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(professionalId)}/account`,
    { method: "PUT", body: JSON.stringify({ user_id: userId }) },
  );
}
export function unlinkProfessionalAccount(clinicId: string, professionalId: string): Promise<void> {
  return authenticatedRequest(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(professionalId)}/account`,
    { method: "DELETE", body: "{}" },
  );
}
export function getProfessionalSchedule(
  clinicId: string,
  professionalId: string,
): Promise<WeeklySchedule> {
  return authenticatedRequest(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(professionalId)}/schedule`,
  );
}
export function replaceProfessionalSchedule(
  clinicId: string,
  professionalId: string,
  intervals: ScheduleInterval[],
): Promise<WeeklySchedule> {
  return authenticatedRequest(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(professionalId)}/schedule`,
    {
      method: "PUT",
      body: JSON.stringify({ intervals }),
    },
  );
}

function managementPath(clinicId: string, resource: string): string {
  return `/management/clinics/${encodeURIComponent(clinicId)}/${resource}`;
}
export function listProfessionals(clinicId: string, cursor?: string): Promise<Page<Professional>> {
  return listManagement<Professional>(managementPath(clinicId, "professionals"), cursor);
}
export function getProfessional(clinicId: string, id: string): Promise<Professional> {
  return authenticatedRequest(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(id)}`,
  );
}
export function createProfessional(clinicId: string, name: string): Promise<Professional> {
  return authenticatedRequest(managementPath(clinicId, "professionals"), {
    method: "POST",
    body: JSON.stringify({ name }),
  });
}
export function renameProfessional(
  clinicId: string,
  id: string,
  name: string,
): Promise<Professional> {
  return authenticatedRequest(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(id)}`,
    { method: "PATCH", body: JSON.stringify({ name }) },
  );
}
export function setProfessionalActive(
  clinicId: string,
  id: string,
  active: boolean,
): Promise<Professional> {
  return authenticatedRequest(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(id)}/${active ? "reactivate" : "deactivate"}`,
    { method: "POST", body: "{}" },
  );
}
export function listServices(clinicId: string, cursor?: string): Promise<Page<Service>> {
  return listManagement<Service>(managementPath(clinicId, "services"), cursor);
}
export function listMyProfessionalServices(
  clinicId: string,
  cursor?: string,
): Promise<Page<Service>> {
  return listManagement<Service>(
    `/me/memberships/${encodeURIComponent(clinicId)}/professional/services`,
    cursor,
  );
}
export function getService(clinicId: string, id: string): Promise<Service> {
  return authenticatedRequest(`${managementPath(clinicId, "services")}/${encodeURIComponent(id)}`);
}
export function createService(
  clinicId: string,
  input: Omit<Service, "service_id" | "clinic_id" | "active">,
): Promise<Service> {
  return authenticatedRequest(managementPath(clinicId, "services"), {
    method: "POST",
    body: JSON.stringify(input),
  });
}
export function updateService(
  clinicId: string,
  id: string,
  input: Omit<Service, "service_id" | "clinic_id" | "active">,
): Promise<Service> {
  return authenticatedRequest(`${managementPath(clinicId, "services")}/${encodeURIComponent(id)}`, {
    method: "PATCH",
    body: JSON.stringify(input),
  });
}
export function setServiceActive(clinicId: string, id: string, active: boolean): Promise<Service> {
  return authenticatedRequest(
    `${managementPath(clinicId, "services")}/${encodeURIComponent(id)}/${active ? "reactivate" : "deactivate"}`,
    { method: "POST", body: "{}" },
  );
}
export function listProfessionalServices(
  clinicId: string,
  professionalId: string,
  cursor?: string,
): Promise<Page<string>> {
  return listManagement<string>(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(professionalId)}/services`,
    cursor,
  );
}
export function listServiceProfessionals(
  clinicId: string,
  serviceId: string,
  cursor?: string,
): Promise<Page<string>> {
  return listManagement<string>(
    `${managementPath(clinicId, "services")}/${encodeURIComponent(serviceId)}/professionals`,
    cursor,
  );
}
export function setProfessionalService(
  clinicId: string,
  professionalId: string,
  serviceId: string,
  assigned: boolean,
): Promise<void> {
  return authenticatedRequest(
    `${managementPath(clinicId, "professionals")}/${encodeURIComponent(professionalId)}/services/${encodeURIComponent(serviceId)}`,
    { method: assigned ? "PUT" : "DELETE", body: "{}" },
  );
}
function listManagement<T>(path: string, cursor?: string): Promise<Page<T>> {
  const params = new URLSearchParams({ limit: "50" });
  if (cursor) params.set("cursor", cursor);
  return authenticatedRequest(`${path}?${params.toString()}`);
}
