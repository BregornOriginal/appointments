export interface PatientProfile {
  user_id: string;
  first_name: string;
  last_name: string;
  document_type: string | null;
  document_number: string | null;
  birth_date: string | null;
  contact_email: string | null;
  phone: string | null;
  province: string | null;
  city: string | null;
}
export type PatientProfileInput = Omit<PatientProfile, "user_id">;
