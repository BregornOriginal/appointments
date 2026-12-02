# frozen_string_literal: true

class CreateServices < ActiveRecord::Migration[7.0]
  def change
    create_table :services do |t|
      t.references :clinic, null: false, foreign_key: true
      t.string :name, null: false
      t.integer :duration_minutes, null: false
      t.integer :price_cents, null: false
      t.boolean :active, null: false, default: true

      t.timestamps
    end

    add_index :services, %i[clinic_id active]
    add_check_constraint :services, "duration_minutes > 0", name: "services_duration_minutes_positive"
    add_check_constraint :services, "price_cents >= 0", name: "services_price_cents_non_negative"
  end
end
