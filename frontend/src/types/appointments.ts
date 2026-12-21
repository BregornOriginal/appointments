export interface CreateAppointmentRequest {
  clinic_id: string;
  professional_id: string;
  service_id: string;
  starts_at: string;
}
export interface PublicClinicSummary {
  id: string;
  slug: string;
  name: string;
  timezone: string;
  province: string | null;
  locality: string | null;
  short_description: string | null;
}
export type ClinicSummary = PublicClinicSummary;
export interface PublicClinicProfile {
  province: string | null;
  locality: string | null;
  address_line: string | null;
  postal_code: string | null;
  website_url: string | null;
  short_description: string | null;
}
export interface ServiceItem {
  id: string;
  name: string;
  duration_minutes: number;
  price_cents: number;
}
export interface ProfessionalItem {
  id: string;
  display_name: string;
  service_ids: string[];
}
export interface PublicClinicDetail {
  summary: PublicClinicSummary;
  profile: PublicClinicProfile | null;
  professionals: ProfessionalItem[];
  services: ServiceItem[];
}
export type ClinicDetail = PublicClinicDetail;
export interface PublicClinicQuery {
  name?: string;
  province?: string;
  locality?: string;
  limit?: number;
  cursor?: string;
}
export interface PublicClinicPage {
  items: PublicClinicSummary[];
  next_cursor: string | null;
}
export interface Slot {
  starts_at: string;
  ends_at: string;
}
export interface Availability {
  clinic_id: string;
  timezone: string;
  professional_id: string;
  service_id: string;
  date: string;
  duration_minutes: number;
  slots: Slot[];
}
export type AppointmentStatus = "confirmed" | "completed" | "cancelled";
export interface Appointment {
  id: string;
  clinic_id: string;
  patient_id: string;
  professional_id: string;
  service_id: string;
  starts_at: string;
  ends_at: string;
  status: AppointmentStatus;
}
