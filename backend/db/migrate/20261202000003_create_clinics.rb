# frozen_string_literal: true

class CreateClinics < ActiveRecord::Migration[7.0]
  def change
    create_table :clinics do |t|
      t.references :admin_user, null: false, foreign_key: { to_table: :users }, index: { unique: true }
      t.string :name, null: false
      t.string :slug, null: false
      t.text :description
      t.string :timezone, null: false, default: "UTC"
      t.string :status, null: false, default: "draft"

      t.timestamps
    end

    add_index :clinics, :slug, unique: true
    add_index :clinics, :status
    add_check_constraint :clinics, "status IN ('draft', 'published')", name: "clinics_status_check"
  end
end
