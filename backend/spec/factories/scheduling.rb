# frozen_string_literal: true

FactoryBot.define do
  factory :professional_schedule do
    association :professional
    day_of_week { 1 }
    start_time { '09:00' }
    end_time { '13:00' }
    active { true }
  end

  factory :professional_time_off do
    association :professional
    starts_at { 2.days.from_now.utc.change(hour: 13, min: 0, sec: 0) }
    ends_at { 2.days.from_now.utc.change(hour: 15, min: 0, sec: 0) }
    reason { 'Capacitacion interna' }
  end
end
