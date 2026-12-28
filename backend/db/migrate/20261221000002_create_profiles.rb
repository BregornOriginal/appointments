# frozen_string_literal: true

class CreateProfiles < ActiveRecord::Migration[8.1]
  def change
    create_table :profiles, id: :bigint do |t|
      t.references :user, null: false, foreign_key: { on_delete: :restrict }, index: { unique: true }
      t.string :first_name, limit: 100, null: false
      t.string :last_name, limit: 100, null: false
      t.string :phone, limit: 30

      t.timestamps
    end

    add_check_constraint :profiles, 'length(btrim(first_name)) > 0', name: 'profiles_first_name_not_blank'
    add_check_constraint :profiles, 'length(btrim(last_name)) > 0', name: 'profiles_last_name_not_blank'
    add_check_constraint :profiles, 'phone IS NULL OR length(btrim(phone)) > 0', name: 'profiles_phone_not_blank'
  end
end
