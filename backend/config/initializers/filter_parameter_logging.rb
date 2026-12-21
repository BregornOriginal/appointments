# frozen_string_literal: true

# Prevent sensitive credentials, tokens, cookies, and personal identifiers from
# being written to application logs (SEC-007).
Rails.application.config.filter_parameters += %i[
  passw
  secret
  token
  _key
  crypt
  salt
  certificate
  otp
  ssn
  dni
  document_number
  birth_date
  cookie
  authorization
]
