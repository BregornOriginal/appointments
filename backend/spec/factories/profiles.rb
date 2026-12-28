# frozen_string_literal: true

FactoryBot.define do
  factory :profile do
    association :user
    first_name { 'Lucia' }
    last_name { 'Gomez' }
    phone { '+54 9 11 5555-0100' }

    trait :without_phone do
      phone { nil }
    end
  end
end
