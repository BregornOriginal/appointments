import type {
  Appointment,
  Availability,
  ClinicDetail,
  ClinicSummary,
  CreateAppointmentRequest,
} from "../types/appointments";

export class ApiError extends Error {
  constructor(
    public status: number,
    public code: string,
    message: string,
  ) {
    super(message);
  }
}
async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`/api/v1${path}`, init);
  const payload = await response.json().catch(() => ({}));
  if (!response.ok)
    throw new ApiError(
      response.status,
      payload.error?.code ?? "unknown_error",
      payload.error?.message ?? "Request failed",
    );
  return payload.data ?? payload;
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
function auth(token: string): HeadersInit {
  return { "content-type": "application/json", authorization: `Bearer ${token}` };
}
export function listAppointments(token: string): Promise<Appointment[]> {
  return api("/appointments", { headers: { authorization: `Bearer ${token}` } });
}

export function createAppointment(
  request: CreateAppointmentRequest,
  token: string,
): Promise<Appointment> {
  return api("/appointments", {
    method: "POST",
    headers: auth(token),
    body: JSON.stringify(request),
  });
}
