import type {
  Appointment,
  Availability,
  ClinicDetail,
  ClinicSummary,
  CreateAppointmentRequest,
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
  return api("/clinics");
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
  return api("/appointments", { headers: authenticated.headers }, authenticated.token);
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
