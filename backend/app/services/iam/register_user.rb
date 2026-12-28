# frozen_string_literal: true

module Iam
  class RegisterUser
    Result = Struct.new(:status, :user, :errors, keyword_init: true)

    ALLOWED_REGISTRATION_TYPES = %w[patient clinic_staff].freeze
    REQUIRED_DOCUMENT_TYPES = %w[terms_of_service privacy_notice].freeze

    def self.call(**kwargs)
      new(**kwargs).call
    end

    def initialize(params:, request_id: nil)
      @params = params.to_h.deep_symbolize_keys
      @request_id = request_id
    end

    def call
      account_type = @params[:account_type].to_s.strip
      unless ALLOWED_REGISTRATION_TYPES.include?(account_type)
        return Result.new(status: :invalid, errors: { account_type: ['is not allowed for public registration'] })
      end

      email = @params[:email].to_s.strip.downcase
      documents, doc_errors = resolve_and_validate_legal_documents(@params[:legal_document_ids])

      user = build_user(account_type, email)
      profile = build_profile(user)
      patient_profile = account_type == 'patient' ? build_patient_profile(user) : nil

      # Validate non-uniqueness fields first so invalid inputs (e.g., underage, weak password)
      # always return explicit 422 feedback without leaking account existence.
      validation_errors = collect_pre_uniqueness_errors(user, profile, patient_profile, doc_errors)
      return Result.new(status: :invalid, errors: validation_errors) if validation_errors.any?

      # Anti-enumeration check (SEC-003): duplicate email for same account_type or
      # collision with platform_staff returns a generic accepted response.
      if email_conflict?(email, account_type)
        AuditEvent.record!(
          action: 'auth.registration',
          outcome: 'failure',
          request_id: @request_id,
          metadata: { 'account_type' => account_type, 'reason' => 'duplicate_or_reserved_email' }
        )
        return Result.new(status: :accepted_generic)
      end

      raw_token = nil
      ActiveRecord::Base.transaction do
        user.save!
        profile.user = user
        profile.save!

        if patient_profile
          patient_profile.user = user
          patient_profile.save!
        end

        now = Time.current.utc
        documents.each do |doc|
          UserLegalAcceptance.create!(user: user, legal_document: doc, accepted_at: now)
        end

        raw_token = user.issue_confirmation_token!
        AuditEvent.record!(
          actor_user: user,
          action: 'auth.registration',
          outcome: 'success',
          target: user,
          request_id: @request_id,
          metadata: { 'account_type' => account_type }
        )
      end

      AuthMailer.confirmation_instructions(user, raw_token).deliver_now
      Result.new(status: :created, user: user)
    rescue ActiveRecord::RecordNotUnique
      AuditEvent.record!(
        action: 'auth.registration',
        outcome: 'failure',
        request_id: @request_id,
        metadata: { 'account_type' => account_type, 'reason' => 'concurrent_email_conflict' }
      )
      Result.new(status: :accepted_generic)
    end

    private

    def build_user(account_type, email)
      User.new(
        account_type: account_type,
        email: email,
        password: @params[:password],
        password_confirmation: @params[:password_confirmation]
      )
    end

    def build_profile(user)
      Profile.new(
        user: user,
        first_name: @params[:first_name],
        last_name: @params[:last_name],
        phone: @params[:phone]
      )
    end

    def build_patient_profile(user)
      PatientProfile.new(
        user: user,
        birth_date: @params[:birth_date],
        document_type: @params[:document_type],
        document_number: @params[:document_number],
        document_country: @params[:document_country]
      )
    end

    def resolve_and_validate_legal_documents(raw_ids)
      ids = Array(raw_ids).map(&:to_i).uniq.select(&:positive?)
      now = Time.current.utc
      docs = LegalDocument.where(id: ids).where.not(published_at: nil).where('effective_at <= ?', now).to_a

      errors = {}
      if docs.size != ids.size || ids.empty?
        errors[:legal_document_ids] = ['must reference published and effective legal documents']
      else
        present_types = docs.map(&:document_type)
        missing = REQUIRED_DOCUMENT_TYPES - present_types
        if missing.any?
          errors[:legal_document_ids] = ["missing required legal document types: #{missing.join(', ')}"]
        end
      end

      [docs, errors]
    end

    def collect_pre_uniqueness_errors(user, profile, patient_profile, doc_errors)
      errors = doc_errors.dup

      user.valid?
      user.errors.each do |err|
        next if err.attribute == :email && email_uniqueness_error?(err)

        (errors[err.attribute] ||= []) << err.message
      end

      profile.valid?
      profile.errors.each do |err|
        next if err.attribute == :user || err.attribute == :user_id

        (errors[err.attribute] ||= []) << err.message
      end

      if patient_profile
        patient_profile.valid?
        patient_profile.errors.each do |err|
          next if err.attribute == :user || err.attribute == :user_id

          (errors[err.attribute] ||= []) << err.message
        end
      end

      errors
    end

    def email_uniqueness_error?(err)
      err.type == :taken ||
        err.message.include?('platform_staff') ||
        err.message.include?('already been taken')
    end

    def email_conflict?(email, account_type)
      return false if email.blank?

      User.where('lower(email) = ?', email)
          .where(account_type: [account_type, 'platform_staff'])
          .exists?
    end
  end
end
