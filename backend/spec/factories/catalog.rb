# frozen_string_literal: true

FactoryBot.define do
  factory :clinic do
    association :organization, :approved
    sequence(:name) { |n| "Clinica Kinesiologia #{n}" }
    sequence(:slug) { |n| "clinica-kinesiologia-#{n}" }
    description { 'Centro especializado en rehabilitacion traumatologica y deportiva.' }
    address_line { 'Av. Santa Fe 1234' }
    city { 'Ciudad Autonoma de Buenos Aires' }
    province { 'CABA' }
    postal_code { 'C1059' }
    phone { '+54 11 4555-0199' }
    timezone { 'America/Argentina/Buenos_Aires' }
    confirmation_mode { 'manual' }
    published { false }

    trait :published do
      published { true }
      published_at { Time.current.utc }
    end
  end

  factory :professional do
    association :clinic
    sequence(:first_name) { |n| "Lic. Martin #{n}" }
    last_name { 'Suarez' }
    specialty { 'Kinesiologia Traumatologica' }
    sequence(:license_number) { |n| "MN-#{10_000 + n}" }
    bio { 'Especialista en rehabilitacion postoperatoria.' }
    active { true }
  end

  factory :service do
    association :clinic
    sequence(:name) { |n| "Sesion de Kinesiologia #{n}" }
    description { 'Evaluacion y tratamiento kinesico individual.' }
    duration_minutes { 45 }
    price_cents { 1_800_000 }
    currency { 'ARS' }
    active { true }
  end
end
