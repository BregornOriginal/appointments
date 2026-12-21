# frozen_string_literal: true

class ApplicationMailer < ActionMailer::Base
  default from: -> { ENV.fetch('MAILER_FROM_ADDRESS', 'no-reply@appointments.local') }
  layout false
end
