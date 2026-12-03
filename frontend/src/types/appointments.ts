export interface CreateAppointmentRequest {
  clinic_id: string;
  professional_id: string;
  service_id: string;
  starts_at: string;
}
export interface ClinicSummary {
  id: string;
  slug: string;
  name: string;
  timezone: string;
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
export interface ClinicDetail {
  summary: ClinicSummary;
  professionals: ProfessionalItem[];
  services: ServiceItem[];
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
