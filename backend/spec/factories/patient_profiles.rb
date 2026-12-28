# frozen_string_literal: true

FactoryBot.define do
  factory :patient_profile do
    association :user, :patient
    birth_date { Date.new(1990, 5, 15) }
    document_type { nil }
    document_number { nil }
    document_country { nil }

    trait :with_dni do
      document_type { 'dni' }
      document_number { '30123456' }
      document_country { 'AR' }
    end
  end
end
