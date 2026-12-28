# frozen_string_literal: true

FactoryBot.define do
  factory :user do
    sequence(:email) { |n| "user#{n}@example.test" }
    account_type { 'patient' }
    status { 'active' }
    password { 'SyntheticPass!1234' }
    confirmed_at { Time.current }

    trait :patient do
      account_type { 'patient' }
    end

    trait :clinic_staff do
      account_type { 'clinic_staff' }
    end

    trait :platform_staff do
      account_type { 'platform_staff' }
    end

    trait :unconfirmed do
      confirmed_at { nil }
    end

    trait :suspended do
      status { 'suspended' }
      suspended_at { Time.current }
    end

    trait :deactivated do
      status { 'deactivated' }
      deactivated_at { Time.current }
    end
  end
end
