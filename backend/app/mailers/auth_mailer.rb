# frozen_string_literal: true

class AuthMailer < ApplicationMailer
  def confirmation_instructions(user, raw_token)
    @user = user
    @raw_token = raw_token
    @verification_url = "#{frontend_origin}/verificar-email?token=#{CGI.escape(raw_token)}"

    mail(
      to: user.email,
      subject: 'Verificá tu correo electrónico — Plataforma de Turnos'
    )
  end

  def reset_password_instructions(user, raw_token)
    @user = user
    @raw_token = raw_token
    @reset_url = "#{frontend_origin}/restablecer-contrasena?token=#{CGI.escape(raw_token)}"

    mail(
      to: user.email,
      subject: 'Restablecé tu contraseña — Plataforma de Turnos'
    )
  end

  private

  def frontend_origin
    ENV.fetch('FRONTEND_ORIGIN', 'http://localhost:5173').chomp('/')
  end
end
