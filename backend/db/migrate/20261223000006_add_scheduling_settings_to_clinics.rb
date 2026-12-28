# frozen_string_literal: true

class AddSchedulingSettingsToClinics < ActiveRecord::Migration[8.1]
  def change
    add_column :clinics, :slot_interval_minutes, :integer, null: false, default: 15
    add_column :clinics, :availability_horizon_days, :integer, null: false, default: 30

    add_check_constraint :clinics,
                         'slot_interval_minutes >= 5 AND slot_interval_minutes <= 120 AND slot_interval_minutes % 5 = 0',
                         name: 'clinics_slot_interval_minutes_check'
    add_check_constraint :clinics,
                         'availability_horizon_days >= 1 AND availability_horizon_days <= 365',
                         name: 'clinics_availability_horizon_days_check'
  end
end
