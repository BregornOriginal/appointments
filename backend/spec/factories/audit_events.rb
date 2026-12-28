# frozen_string_literal: true

FactoryBot.define do
  factory :audit_event do
    association :actor_user, factory: %i[user platform_staff]
    action { 'user.suspended' }
    outcome { 'success' }
    request_id { SecureRandom.uuid }
    target_type { 'User' }
    target_id { 1 }
    metadata { { 'reason_code' => 'policy_review' } }
    occurred_at { Time.current.utc }

    trait :system_event do
      actor_user { nil }
    end

    trait :without_target do
      target_type { nil }
      target_id { nil }
    end
  end
end
