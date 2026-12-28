export type AccountType = "patient" | "clinic_staff" | "platform_staff";
export type UserStatus = "active" | "suspended" | "deactivated";
export type OrganizationStatus =
  | "draft"
  | "pending_review"
  | "approved"
  | "rejected"
  | "suspended"
  | "closed";
export type InstitutionalRole = "owner" | "secretary";
export type MembershipStatus = "active" | "suspended" | "revoked";
export type ConfirmationMode = "automatic" | "manual";
export type LegalDocumentType = "terms_of_service" | "privacy_notice" | "data_consent";
export type DocumentType = "dni" | "passport" | "other";

export interface UserProfile {
  first_name: string;
  last_name: string;
  phone: string | null;
}

export interface PatientProfile {
  birth_date: string;
  document_type: DocumentType | null;
  document_number: string | null;
  document_country: string | null;
}

export interface UserMembershipSummary {
  public_id: string;
  role: InstitutionalRole;
  status: MembershipStatus;
  organization: {
    public_id: string;
    display_name: string;
    legal_name: string;
    status: OrganizationStatus;
  };
}

export interface PlatformMembershipSummary {
  role: "super_admin" | "operations_admin" | "support_admin";
  status: MembershipStatus;
}

export interface AuthUser {
  public_id: string;
  account_type: AccountType;
  email: string;
  status: UserStatus;
  confirmed_at: string | null;
  pending_verification: boolean;
  created_at: string;
  profile?: UserProfile;
  patient_profile?: PatientProfile;
  memberships?: UserMembershipSummary[];
  platform_membership?: PlatformMembershipSummary;
  current_session_public_id?: string;
}

export interface SessionItem {
  public_id: string;
  user_agent: string | null;
  ip_address: string | null;
  last_seen_at: string;
  expires_at: string;
  created_at: string;
  current: boolean;
}

export interface LegalDocument {
  id: number;
  document_type: LegalDocumentType;
  version: string;
  locale: string;
  title: string;
  content: string;
  content_digest: string;
  published_at: string | null;
  effective_at: string;
}

export interface LegalAcceptanceItem {
  legal_document_id: number;
  document_type: LegalDocumentType;
  version: string;
  locale: string;
  title: string;
  accepted_at: string;
}

export interface OrganizationItem {
  public_id: string;
  legal_name: string;
  display_name: string;
  tax_id: string | null;
  contact_email: string | null;
  contact_phone: string | null;
  status: OrganizationStatus;
  submitted_at: string | null;
  approved_at: string | null;
  rejected_at: string | null;
  suspended_at: string | null;
  closed_at: string | null;
  rejection_reason: string | null;
  created_at: string;
  my_role?: InstitutionalRole;
  clinic?: {
    public_id: string;
    name: string;
    slug: string;
    published: boolean;
  };
}

export interface OrganizationMembershipItem {
  public_id: string;
  role: InstitutionalRole;
  status: MembershipStatus;
  revoked_at: string | null;
  created_at: string;
  user: {
    public_id: string;
    email: string;
    status: UserStatus;
    first_name: string | null;
    last_name: string | null;
  };
}

export interface OrganizationInvitationItem {
  public_id: string;
  email: string;
  role: "secretary";
  status: "pending" | "accepted" | "revoked" | "expired";
  expires_at: string;
  accepted_at: string | null;
  revoked_at: string | null;
  created_at: string;
}

export interface InvitationPreview {
  organization_display_name: string;
  role: "secretary";
  status: string;
  usable: boolean;
  expires_at: string;
}

export interface InstitutionalClinic {
  public_id: string;
  organization_public_id: string;
  organization_status: OrganizationStatus;
  name: string;
  slug: string;
  description: string | null;
  address_line: string | null;
  city: string | null;
  province: string | null;
  postal_code: string | null;
  phone: string | null;
  timezone: string;
  confirmation_mode: ConfirmationMode;
  slot_interval_minutes: number;
  availability_horizon_days: number;
  published: boolean;
  publicly_visible: boolean;
  published_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface PublicClinicSummary {
  public_id: string;
  name: string;
  slug: string;
  description: string | null;
  address_line: string | null;
  city: string | null;
  province: string | null;
  phone: string | null;
  timezone: string;
  confirmation_mode: ConfirmationMode;
  slot_interval_minutes: number;
  availability_horizon_days: number;
}

export interface ProfessionalScheduleItem {
  public_id: string;
  day_of_week: number;
  start_time: string;
  end_time: string;
  active: boolean;
  created_at: string;
  updated_at: string;
}

export interface ProfessionalTimeOffItem {
  public_id: string;
  starts_at: string;
  ends_at: string;
  reason: string | null;
  created_at: string;
}

export interface CalendarWorkingBlock {
  schedule_public_id: string;
  professional_public_id: string;
  professional_name: string;
  specialty: string;
  day_of_week: number;
  start_time: string;
  end_time: string;
  starts_at: string;
  ends_at: string;
}

export interface CalendarTimeOffBlock {
  public_id: string;
  professional_public_id: string;
  professional_name: string;
  starts_at: string;
  ends_at: string;
  reason: string | null;
}

export interface ClinicCalendarDay {
  date: string;
  day_of_week: number;
  working_blocks: CalendarWorkingBlock[];
  time_offs: CalendarTimeOffBlock[];
}

export interface ClinicCalendarResponse {
  clinic_public_id: string;
  clinic_name: string;
  timezone: string;
  slot_interval_minutes: number;
  availability_horizon_days: number;
  start_date: string;
  end_date: string;
  days: ClinicCalendarDay[];
}

export interface PublicAvailabilityResponse {
  clinic_public_id: string;
  clinic_slug: string;
  timezone: string;
  professional_public_id: string;
  service_public_id: string;
  date: string;
  slot_interval_minutes: number;
  duration_minutes: number;
  availability_horizon_days: number;
  max_available_date: string;
  within_horizon: boolean;
  slots: TimeSlot[];
}

export interface PublicProfessionalItem {
  public_id: string;
  full_name: string;
  specialty: string;
  license_number: string | null;
  bio: string | null;
  service_public_ids: string[];
}

export interface PublicServiceItem {
  public_id: string;
  name: string;
  description: string | null;
  duration_minutes: number;
  price_cents: number;
  currency: string;
}

export interface PublicClinicDetail extends PublicClinicSummary {
  professionals: PublicProfessionalItem[];
  services: PublicServiceItem[];
}

export interface InstitutionalProfessional {
  public_id: string;
  first_name: string;
  last_name: string;
  full_name: string;
  specialty: string;
  license_number: string | null;
  bio: string | null;
  active: boolean;
  service_public_ids: string[];
  created_at: string;
  updated_at: string;
}

export interface InstitutionalService {
  public_id: string;
  name: string;
  description: string | null;
  duration_minutes: number;
  price_cents: number;
  currency: string;
  active: boolean;
  created_at: string;
  updated_at: string;
}

export interface AdminUserItem {
  public_id: string;
  account_type: AccountType;
  email: string;
  status: UserStatus;
  confirmed_at: string | null;
  first_name: string | null;
  last_name: string | null;
  created_at: string;
}

export interface AuditEventItem {
  id: number;
  action: string;
  outcome: "success" | "failure" | "denied";
  request_id: string | null;
  target_type: string | null;
  actor_user_public_id: string | null;
  actor_email: string | null;
  organization_public_id: string | null;
  metadata: Record<string, unknown>;
  occurred_at: string;
}

export interface ApiSuccessResponse<T> {
  data: T;
}

export interface ApiErrorPayload {
  error: {
    code: string;
    message: string;
    details?: Record<string, string[]>;
  };
}

// Legacy exports kept temporarily for Phase 4-5 transition compatibility.
export type ClinicStatus = "draft" | "published";
export type AppointmentStatus = "confirmed" | "completed" | "cancelled";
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
