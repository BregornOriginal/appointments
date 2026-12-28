# frozen_string_literal: true

class OrganizationMailer < ApplicationMailer
  def secretary_invitation(invitation, raw_token)
    @invitation = invitation
    @organization = invitation.organization
    @accept_url = "#{frontend_origin}/invitaciones/aceptar?token=#{CGI.escape(raw_token)}"

    mail(
      to: invitation.email,
      subject: "Invitación para sumarte a #{@organization.display_name}"
    )
  end

  private

  def frontend_origin
    ENV.fetch('FRONTEND_ORIGIN', 'http://localhost:5173').chomp('/')
  end
end
