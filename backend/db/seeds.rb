# frozen_string_literal: true

# Safe, idempotent synthetic development seeds (ADR-0010, ADR-0011).
# Never execute in production and never include real personal or clinical data.
abort('Refusing to run development seeds in production!') if Rails.env.production?

now = Time.current.utc

puts 'Seeding synthetic legal documents (es-AR)...'
legal_specs = [
  {
    document_type: 'terms_of_service',
    version: '1.0.0',
    locale: 'es-AR',
    title: 'Términos y Condiciones de Uso (Demo)',
    content: 'Documento sintético de Términos y Condiciones v1.0.0 para pruebas locales en desarrollo.'
  },
  {
    document_type: 'privacy_notice',
    version: '1.0.0',
    locale: 'es-AR',
    title: 'Aviso de Privacidad y Protección de Datos (Demo)',
    content: 'Documento sintético de Aviso de Privacidad v1.0.0 para pruebas locales en desarrollo.'
  },
  {
    document_type: 'data_consent',
    version: '1.0.0',
    locale: 'es-AR',
    title: 'Consentimiento de Tratamiento de Datos de Contacto (Demo)',
    content: 'Documento sintético de Consentimiento v1.0.0 para pruebas locales en desarrollo.'
  }
]

legal_docs = legal_specs.map do |spec|
  LegalDocument.find_by(document_type: spec[:document_type], version: spec[:version], locale: spec[:locale]) ||
    LegalDocument.create!(
      **spec,
      published_at: now - 2.days,
      effective_at: now - 1.day
    )
end

def ensure_user(email:, account_type:, password:, first_name:, last_name:, phone: nil, legal_docs: [])
  user = User.find_by(email: email, account_type: account_type)
  unless user
    user = User.create!(
      email: email,
      account_type: account_type,
      status: 'active',
      password: password,
      password_confirmation: password,
      confirmed_at: Time.current.utc
    )
  end

  Profile.find_or_create_by!(user: user) do |p|
    p.first_name = first_name
    p.last_name = last_name
    p.phone = phone
  end

  legal_docs.each do |doc|
    next if UserLegalAcceptance.exists?(user: user, legal_document: doc)

    UserLegalAcceptance.create!(user: user, legal_document: doc, accepted_at: Time.current.utc)
  end

  user
end

puts 'Seeding synthetic users per role...'
admin = ensure_user(
  email: 'admin@appointments.test',
  account_type: 'platform_staff',
  password: 'AdminPass!2026',
  first_name: 'Valeria',
  last_name: 'Admin'
)
PlatformMembership.find_or_create_by!(user: admin) do |pm|
  pm.role = 'super_admin'
  pm.status = 'active'
end

support_admin = ensure_user(
  email: 'soporte@appointments.test',
  account_type: 'platform_staff',
  password: 'SupportPass!2026',
  first_name: 'Diego',
  last_name: 'Soporte'
)
PlatformMembership.find_or_create_by!(user: support_admin) do |pm|
  pm.role = 'support_admin'
  pm.status = 'active'
  pm.granted_by_user = admin
end

patient = ensure_user(
  email: 'paciente@appointments.test',
  account_type: 'patient',
  password: 'PatientPass!2026',
  first_name: 'Camila',
  last_name: 'Fernández',
  phone: '+54 9 11 5555-0101',
  legal_docs: legal_docs
)
PatientProfile.find_or_create_by!(user: patient) do |pp|
  pp.birth_date = Date.new(1992, 5, 15)
  pp.document_type = 'dni'
  pp.document_number = '36123456'
  pp.document_country = 'AR'
end

owner = ensure_user(
  email: 'titular@appointments.test',
  account_type: 'clinic_staff',
  password: 'StaffPass!2026',
  first_name: 'Sofía',
  last_name: 'Méndez',
  phone: '+54 9 11 5555-0202',
  legal_docs: legal_docs.first(2)
)

secretary = ensure_user(
  email: 'secretaria@appointments.test',
  account_type: 'clinic_staff',
  password: 'StaffPass!2026',
  first_name: 'Pedro',
  last_name: 'Álvarez',
  phone: '+54 9 11 5555-0203',
  legal_docs: legal_docs.first(2)
)

# Dual account demo (BR-002): same email as patient AND clinic_staff
dual_patient = ensure_user(
  email: 'doble@appointments.test',
  account_type: 'patient',
  password: 'DualPass!2026',
  first_name: 'Lucía',
  last_name: 'Doble',
  legal_docs: legal_docs.first(2)
)
PatientProfile.find_or_create_by!(user: dual_patient) do |pp|
  pp.birth_date = Date.new(1988, 9, 20)
end

ensure_user(
  email: 'doble@appointments.test',
  account_type: 'clinic_staff',
  password: 'DualPass!2026',
  first_name: 'Lucía',
  last_name: 'Doble (Institucional)',
  legal_docs: legal_docs.first(2)
)

puts 'Seeding organizations, memberships, clinic, professionals, and services...'
approved_org = Organization.find_or_create_by!(legal_name: 'Centro Kinesiológico Palermo S.R.L.') do |org|
  org.display_name = 'Kineo Palermo'
  org.tax_id = '30-71234567-8'
  org.contact_email = 'contacto@kineopalermo.test'
  org.contact_phone = '+54 11 4555-0190'
  org.status = 'approved'
  org.submitted_at = now - 3.days
  org.approved_at = now - 2.days
end

OrganizationMembership.find_or_create_by!(organization: approved_org, user: owner, status: 'active') do |m|
  m.role = 'owner'
end
OrganizationMembership.find_or_create_by!(organization: approved_org, user: secretary, status: 'active') do |m|
  m.role = 'secretary'
end

pending_org = Organization.find_or_create_by!(legal_name: 'Instituto Rehab Sur S.A.') do |org|
  org.display_name = 'Rehab Sur (Pendiente)'
  org.tax_id = '30-79876543-2'
  org.contact_email = 'contacto@rehabsur.test'
  org.status = 'pending_review'
  org.submitted_at = now - 1.day
end
OrganizationMembership.find_or_create_by!(organization: pending_org, user: owner, status: 'active') do |m|
  m.role = 'owner'
end

clinic = Clinic.find_or_create_by!(organization: approved_org) do |c|
  c.name = 'Kineo Palermo'
  c.slug = 'kineo-palermo'
  c.description = 'Centro integral de kinesiología traumatológica, deportiva y rehabilitación funcional.'
  c.address_line = 'Av. Coronel Díaz 1800'
  c.city = 'Buenos Aires'
  c.province = 'CABA'
  c.postal_code = 'C1425'
  c.phone = '+54 11 4555-0199'
  c.timezone = 'America/Argentina/Buenos_Aires'
  c.confirmation_mode = 'manual'
  c.published = true
  c.published_at = now - 1.day
end

svc_eval = Service.find_or_create_by!(clinic: clinic, name: 'Evaluación Kinésica Inicial') do |s|
  s.description = 'Evaluación biomecánica completa y plan de rehabilitación personalizado.'
  s.duration_minutes = 45
  s.price_cents = 2_200_000
  s.currency = 'ARS'
  s.active = true
end

svc_trauma = Service.find_or_create_by!(clinic: clinic, name: 'Kinesiología Traumatológica') do |s|
  s.description = 'Sesión individual de rehabilitación postoperatoria y lesiones musculoesqueléticas.'
  s.duration_minutes = 45
  s.price_cents = 2_500_000
  s.currency = 'ARS'
  s.active = true
end

svc_sport = Service.find_or_create_by!(clinic: clinic, name: 'Rehabilitación Deportiva') do |s|
  s.description = 'Readaptación funcional orientada al retorno deportivo seguro.'
  s.duration_minutes = 60
  s.price_cents = 3_000_000
  s.currency = 'ARS'
  s.active = true
end

prof_julieta = Professional.find_or_create_by!(clinic: clinic, first_name: 'Julieta', last_name: 'Ramos') do |p|
  p.specialty = 'Kinesiología Deportiva'
  p.license_number = 'MN-44210'
  p.bio = 'Licenciada en Kinesiología y Fisiatría (UBA). Especialista en lesiones deportivas.'
  p.active = true
end
prof_julieta.services = [svc_eval, svc_trauma, svc_sport]

prof_martin = Professional.find_or_create_by!(clinic: clinic, first_name: 'Martín', last_name: 'Suárez') do |p|
  p.specialty = 'Kinesiología Traumatológica'
  p.license_number = 'MN-38120'
  p.bio = 'Especialista en rehabilitación de columna y recuperación postquirúrgica.'
  p.active = true
end
prof_martin.services = [svc_eval, svc_trauma]

puts 'Seeding Phase 4 recurring schedules and demo time-off...'
# Julieta Ramos: Mon-Fri 09:00-13:00 & 14:00-18:00, Sat 09:00-12:00
(1..5).each do |wday|
  ProfessionalSchedule.find_or_create_by!(professional: prof_julieta, day_of_week: wday, start_time: '09:00:00') do |s|
    s.end_time = '13:00:00'
    s.active = true
  end
  ProfessionalSchedule.find_or_create_by!(professional: prof_julieta, day_of_week: wday, start_time: '14:00:00') do |s|
    s.end_time = '18:00:00'
    s.active = true
  end
end
ProfessionalSchedule.find_or_create_by!(professional: prof_julieta, day_of_week: 6, start_time: '09:00:00') do |s|
  s.end_time = '12:00:00'
  s.active = true
end

# Martín Suárez: Mon, Wed, Fri 10:00-16:00 & Tue, Thu 08:30-13:30
[1, 3, 5].each do |wday|
  ProfessionalSchedule.find_or_create_by!(professional: prof_martin, day_of_week: wday, start_time: '10:00:00') do |s|
    s.end_time = '16:00:00'
    s.active = true
  end
end
[2, 4].each do |wday|
  ProfessionalSchedule.find_or_create_by!(professional: prof_martin, day_of_week: wday, start_time: '08:30:00') do |s|
    s.end_time = '13:30:00'
    s.active = true
  end
end

# Demo partial-day internal time-off on next Wednesday for Martín Suárez
tz_ar = Availability::TimezoneWindow.tzinfo_for(clinic.timezone)
next_wednesday = tz_ar.utc_to_local(now).to_date.next_occurring(:wednesday)
to_start = Availability::TimezoneWindow.local_seconds_to_utc(tz_ar, next_wednesday, 11 * 3600)
to_end = Availability::TimezoneWindow.local_seconds_to_utc(tz_ar, next_wednesday, 13 * 3600)
ProfessionalTimeOff.find_or_create_by!(professional: prof_martin, starts_at: to_start, ends_at: to_end) do |to|
  to.reason = 'Ateneo clínico interno'
end

puts 'Development seeds completed successfully!'
