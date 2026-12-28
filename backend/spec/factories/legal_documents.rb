# frozen_string_literal: true

FactoryBot.define do
  factory :legal_document do
    document_type { 'terms_of_service' }
    sequence(:version) { |n| "1.0.#{n}" }
    locale { 'es-AR' }
    title { 'Synthetic Terms of Service' }
    content { 'Synthetic legal document placeholder content for automated tests.' }
    effective_at { 1.day.ago.utc }
    published_at { 2.days.ago.utc }

    trait :draft do
      published_at { nil }
      effective_at { 1.day.from_now.utc }
    end

    trait :published_future_effective do
      published_at { Time.current.utc }
      effective_at { 7.days.from_now.utc }
    end

    trait :privacy_notice do
      document_type { 'privacy_notice' }
      title { 'Synthetic Privacy Notice' }
    end

    trait :data_consent do
      document_type { 'data_consent' }
      title { 'Synthetic Data Consent' }
    end
  end
end
