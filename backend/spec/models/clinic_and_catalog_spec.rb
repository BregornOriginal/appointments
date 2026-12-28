# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'Phase 2 & 3 Clinics, Professionals & Services DB Constraints', type: :model do
  describe 'Clinic invariants (BR-010, BR-013, ADR-0006, ADR-0007)' do
    it 'enforces at most one clinic per organization in MVP' do
      org = create(:organization, :approved)
      create(:clinic, organization: org)

      second = build(:clinic, organization: org)
      expect(second).not_to be_valid
      expect { second.save(validate: false) }.to raise_error(ActiveRecord::RecordNotUnique)
    end

    it 'blocks publishing a clinic when organization is not approved or address is missing (model & DB trigger)' do
      draft_org = create(:organization, status: 'draft')
      clinic = create(:clinic, organization: draft_org, published: false)

      clinic.published = true
      expect(clinic).not_to be_valid
      expect do
        clinic.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /clinic can only be published when its organization is approved/)

      approved_org = create(:organization, :approved)
      incomplete_clinic = create(:clinic, organization: approved_org, address_line: nil, published: false)
      incomplete_clinic.published = true
      expect(incomplete_clinic).not_to be_valid
      expect do
        incomplete_clinic.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /clinic requires address_line, city, and province/)
    end

    it 'hides published clinic from publicly_visible scope immediately if organization is suspended' do
      org = create(:organization, :approved)
      clinic = create(:clinic, :published, organization: org)

      expect(Clinic.publicly_visible).to include(clinic)
      org.suspend!
      expect(Clinic.publicly_visible).not_to include(clinic)
    end

    it 'validates IANA timezone identifiers' do
      expect(build(:clinic, timezone: 'America/Argentina/Buenos_Aires')).to be_valid
      expect(build(:clinic, timezone: 'Invalid/Timezone')).not_to be_valid
    end
  end

  describe 'ProfessionalService same-clinic invariant' do
    it 'prevents associating a professional with a service from another clinic at model and DB trigger levels' do
      clinic1 = create(:clinic)
      clinic2 = create(:clinic)
      prof = create(:professional, clinic: clinic1)
      foreign_service = create(:service, clinic: clinic2)

      join = ProfessionalService.new(professional: prof, service: foreign_service)
      expect(join).not_to be_valid
      expect do
        join.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /professional and service must belong to the same clinic/)
    end
  end
end
