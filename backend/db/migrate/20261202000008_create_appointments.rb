# frozen_string_literal: true

class CreateAppointments < ActiveRecord::Migration[7.0]
  def up
    create_table :appointments do |t|
      t.references :clinic, null: false, foreign_key: true
      t.references :patient, null: false, foreign_key: { to_table: :users }
      t.references :professional, null: false, foreign_key: true
      t.references :service, null: false, foreign_key: true
      t.timestamptz :starts_at, null: false
      t.timestamptz :ends_at, null: false
      t.string :status, null: false, default: "confirmed"
      t.integer :duration_minutes_snapshot, null: false
      t.integer :price_cents_snapshot, null: false

      t.timestamps
    end

    add_index :appointments, %i[patient_id starts_at]
    add_index :appointments, %i[clinic_id starts_at]
    add_index :appointments, %i[professional_id starts_at]

    add_check_constraint :appointments, "ends_at > starts_at",
                         name: "appointments_ends_after_starts"
    add_check_constraint :appointments, "status IN ('confirmed', 'completed', 'cancelled')",
                         name: "appointments_status_check"
    add_check_constraint :appointments, "duration_minutes_snapshot > 0",
                         name: "appointments_duration_snapshot_positive"
    add_check_constraint :appointments, "price_cents_snapshot >= 0",
                         name: "appointments_price_snapshot_non_negative"

    # Enforce half-open [starts_at, ends_at) non-overlapping slots per professional
    # for statuses that occupy availability (confirmed and completed).
    execute <<~SQL
      ALTER TABLE appointments
      ADD CONSTRAINT appointments_no_overlapping_active_slots
      EXCLUDE USING gist (
        professional_id WITH =,
        tstzrange(starts_at, ends_at, '[)') WITH &&
      )
      WHERE (status IN ('confirmed', 'completed'));
    SQL
  end

  def down
    drop_table :appointments
  end
end
