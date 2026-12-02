export type ClinicStatus = "draft" | "published";
export type AppointmentStatus = "confirmed" | "completed" | "cancelled";
export type UserRole = "patient" | "clinic_admin";

export interface ClinicSummary {
  id: number;
  slug: string;
  name: string;
  description: string | null;
  timezone: string;
  status: ClinicStatus;
}

export interface ServiceItem {
  id: number;
  name: string;
  duration_minutes: number;
  price_cents: number;
  active: boolean;
}

export interface ProfessionalItem {
  id: number;
  full_name: string;
  specialty: string | null;
  active: boolean;
  service_ids: number[];
}

export interface ClinicDetail extends ClinicSummary {
  services: ServiceItem[];
  professionals: ProfessionalItem[];
}

export interface TimeSlot {
  starts_at: string;
  ends_at: string;
}

export interface AvailabilityResponse {
  clinic_id: number;
  timezone: string;
  professional_id: number;
  service_id: number;
  duration_minutes: number;
  date: string;
  slots: TimeSlot[];
}

/**
 * Patient booking payload.
 * patient_id is intentionally omitted because the server derives it from the authenticated session.
 */
export interface CreateAppointmentInput {
  clinic_id: number;
  professional_id: number;
  service_id: number;
  starts_at: string;
}

export interface AppointmentItem {
  id: number;
  clinic_id: number;
  clinic_timezone: string;
  patient_id: number;
  professional_id: number;
  service_id: number;
  starts_at: string;
  ends_at: string;
  status: AppointmentStatus;
  duration_minutes_snapshot: number;
  price_cents_snapshot: number;
}

export interface ApiSuccessResponse<T> {
  data: T;
}

export interface SlotUnavailableDetails {
  professional_id: number;
  starts_at: string | null;
  ends_at: string | null;
}

export interface ApiErrorPayload {
  error: {
    code:
      | "slot_unavailable"
      | "validation_error"
      | "unauthorized"
      | "forbidden"
      | "not_found"
      | "bad_request"
      | string;
    message: string;
    details?: SlotUnavailableDetails | Record<string, string[]>;
  };
}
