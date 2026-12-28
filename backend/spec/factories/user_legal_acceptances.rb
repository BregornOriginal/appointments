# frozen_string_literal: true

FactoryBot.define do
  factory :user_legal_acceptance do
    association :user
    association :legal_document
    accepted_at { Time.current.utc }
  end
end
