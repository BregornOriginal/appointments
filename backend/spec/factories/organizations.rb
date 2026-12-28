# frozen_string_literal: true

FactoryBot.define do
  factory :organization do
    sequence(:legal_name) { |n| "Centro Kinesico #{n} S.R.L." }
    sequence(:display_name) { |n| "Kinesiologia Centro #{n}" }
    tax_id { '30-71234567-8' }
    sequence(:contact_email) { |n| "contacto#{n}@clinica.test" }
    contact_phone { '+54 11 4555-0100' }
    status { 'draft' }

    trait :pending_review do
      status { 'pending_review' }
      submitted_at { Time.current.utc }
    end

    trait :approved do
      status { 'approved' }
      submitted_at { 2.days.ago.utc }
      approved_at { 1.day.ago.utc }
    end

    trait :suspended do
      status { 'suspended' }
      submitted_at { 3.days.ago.utc }
      approved_at { 2.days.ago.utc }
      suspended_at { 1.day.ago.utc }
    end
  end

  factory :organization_membership do
    association :user, :clinic_staff
    association :organization
    role { 'owner' }
    status { 'active' }

    trait :secretary do
      role { 'secretary' }
    end
  end

  factory :platform_membership do
    association :user, :platform_staff
    role { 'super_admin' }
    status { 'active' }

    trait :operations_admin do
      role { 'operations_admin' }
    end

    trait :support_admin do
      role { 'support_admin' }
    end
  end
end
