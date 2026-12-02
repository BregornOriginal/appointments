# frozen_string_literal: true

class CreateProfessionalSchedules < ActiveRecord::Migration[7.0]
  def change
    create_table :professional_schedules do |t|
      t.references :professional, null: false, foreign_key: true
      t.integer :day_of_week, null: false
      t.time :start_time, null: false
      t.time :end_time, null: false

      t.timestamps
    end

    add_index :professional_schedules, %i[professional_id day_of_week]
    add_check_constraint :professional_schedules, "day_of_week BETWEEN 0 AND 6",
                         name: "professional_schedules_day_of_week_range"
    add_check_constraint :professional_schedules, "end_time > start_time",
                         name: "professional_schedules_end_after_start"
  end
end
