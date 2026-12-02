# frozen_string_literal: true

class CreateProfessionals < ActiveRecord::Migration[7.0]
  def change
    create_table :professionals do |t|
      t.references :clinic, null: false, foreign_key: true
      t.string :full_name, null: false
      t.string :specialty
      t.boolean :active, null: false, default: true

      t.timestamps
    end

    add_index :professionals, %i[clinic_id active]
  end
end
