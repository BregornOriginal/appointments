# frozen_string_literal: true

require 'rails_helper'

RSpec.describe 'Phase 1.4 Organizations, Memberships, Invitations & PlatformMemberships', type: :model do
  describe 'OrganizationMembership database constraints' do
    it 'enforces at most one active owner per organization (BR-014)' do
      org = create(:organization, :approved)
      owner1 = create(:user, :clinic_staff)
      owner2 = create(:user, :clinic_staff)

      create(:organization_membership, organization: org, user: owner1, role: 'owner', status: 'active')

      second_owner = build(:organization_membership, organization: org, user: owner2, role: 'owner', status: 'active')
      expect { second_owner.save(validate: false) }.to raise_error(ActiveRecord::RecordNotUnique)
    end

    it 'rejects non-clinic_staff users at model and PostgreSQL trigger levels' do
      org = create(:organization)
      patient = create(:user, :patient)
      membership = build(:organization_membership, organization: org, user: patient, role: 'owner')

      expect(membership).not_to be_valid
      expect do
        membership.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /organization_memberships require clinic_staff users/)
    end

    it 'revokes secretary membership non-destructively while blocking active owner revocation' do
      org1 = create(:organization, :approved)
      org2 = create(:organization, :approved)
      owner = create(:user, :clinic_staff)
      sec = create(:user, :clinic_staff)

      owner_membership = create(:organization_membership, organization: org1, user: owner, role: 'owner')
      sec_m1 = create(:organization_membership, :secretary, organization: org1, user: sec)
      sec_m2 = create(:organization_membership, :secretary, organization: org2, user: sec)

      expect { owner_membership.revoke! }.to raise_error(ArgumentError, /Cannot revoke the active owner/)

      sec_m1.revoke!
      expect(sec_m1.reload).to be_revoked
      expect(sec.reload).to be_active
      expect(sec_m2.reload).to be_active
    end
  end

  describe 'OrganizationInvitation database preconditions (BR-023)' do
    it 'rejects invitations for unapproved organizations at model and PostgreSQL trigger levels' do
      draft_org = create(:organization, status: 'draft')
      owner = create(:user, :clinic_staff)
      create(:organization_membership, organization: draft_org, user: owner, role: 'owner')

      inv = OrganizationInvitation.new(
        organization: draft_org,
        invited_by_user: owner,
        email: 'sec@example.test',
        role: 'secretary',
        token_digest: Digest::SHA256.hexdigest('raw'),
        expires_at: 2.days.from_now.utc
      )

      expect(inv).not_to be_valid
      expect do
        inv.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /invitations can only be issued for approved organizations/)
    end
  end

  describe 'PlatformMembership database constraints' do
    it 'rejects non-platform_staff users at model and PostgreSQL trigger levels' do
      staff = create(:user, :clinic_staff)
      pm = build(:platform_membership, user: staff)

      expect(pm).not_to be_valid
      expect do
        pm.save(validate: false)
      end.to raise_error(ActiveRecord::StatementInvalid, /platform_memberships require platform_staff users/)
    end
  end
end
