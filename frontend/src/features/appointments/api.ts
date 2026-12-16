import { apiRequest, type RequestOptions } from "../../lib/apiClient";
import type {
  AppointmentItem,
  AvailabilityResponse,
  CreateAppointmentInput
} from "../../types/api";

export interface AvailabilityQuery {
  clinicSlug: string;
  professionalId: number;
  serviceId: number;
  date: string;
}

export function getClinicAvailability(
  query: AvailabilityQuery,
  options?: Pick<RequestOptions, "baseUrl" | "fetchImpl">
): Promise<AvailabilityResponse> {
  const params = new URLSearchParams({
    professional_id: String(query.professionalId),
    service_id: String(query.serviceId),
    date: query.date
  });

  return apiRequest<AvailabilityResponse>(
    `/clinics/${encodeURIComponent(query.clinicSlug)}/availability?${params.toString()}`,
    {
      method: "GET",
      ...options
    }
  );
}

export function createAppointment(
  input: CreateAppointmentInput,
  token: string,
  options?: Pick<RequestOptions, "baseUrl" | "fetchImpl">
): Promise<AppointmentItem> {
  return apiRequest<AppointmentItem>("/appointments", {
    method: "POST",
    token,
    body: { appointment: input },
    ...options
  });
}

export function listMyAppointments(
  token: string,
  options?: Pick<RequestOptions, "baseUrl" | "fetchImpl">
): Promise<AppointmentItem[]> {
  return apiRequest<AppointmentItem[]>("/appointments", {
    method: "GET",
    token,
    ...options
  });
}
