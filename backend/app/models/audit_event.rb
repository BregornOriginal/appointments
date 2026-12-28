# frozen_string_literal: true

class AuditEvent < ApplicationRecord
  OUTCOMES = %w[success failure denied].freeze
  FORBIDDEN_METADATA_KEY_PATTERN = /(passw|secret|token|_key|crypt|salt|certificate|otp|ssn|dni|document_number|birth_date|cookie|authorization)/i

  belongs_to :actor_user, class_name: 'User', optional: true, inverse_of: :audit_events
  belongs_to :actor_session, class_name: 'UserSession', optional: true
  belongs_to :organization, optional: true, inverse_of: :audit_events

  normalizes :action, :outcome, with: ->(value) { value.to_s.strip }
  normalizes :request_id, :target_type, with: ->(value) { value.to_s.strip.presence }

  before_validation :assign_default_occurred_at, on: :create

  validates :action, presence: true, length: { maximum: 100 }
  validates :outcome, presence: true, inclusion: { in: OUTCOMES }
  validates :request_id, length: { maximum: 128 }, allow_nil: true
  validates :occurred_at, presence: true

  validate :target_fields_parity
  validate :metadata_must_be_sanitized_object

  def self.record!(action:, outcome:, actor_user: nil, actor_session: nil, organization: nil, target: nil,
                   target_type: nil, target_id: nil, request_id: nil, metadata: {})
    resolved_type = target ? target.class.name : target_type
    resolved_id = target ? target.id : target_id

    create!(
      actor_user: actor_user,
      actor_session: actor_session,
      organization: organization,
      action: action,
      outcome: outcome,
      target_type: resolved_type,
      target_id: resolved_id,
      request_id: request_id,
      metadata: metadata || {},
      occurred_at: Time.current.utc
    )
  end

  def readonly?
    persisted?
  end

  private

  def assign_default_occurred_at
    self.occurred_at ||= Time.current.utc
  end

  def target_fields_parity
    return if target_type.nil? && target_id.nil?
    return if target_type.present? && target_id.present?

    errors.add(:base, 'target_type and target_id must both be present or both be nil')
  end

  def metadata_must_be_sanitized_object
    unless metadata.is_a?(Hash)
      errors.add(:metadata, 'must be a JSON object')
      return
    end

    forbidden_keys = collect_forbidden_keys(metadata)
    return if forbidden_keys.empty?

    errors.add(:metadata, "contains prohibited sensitive keys: #{forbidden_keys.join(', ')}")
  end

  def collect_forbidden_keys(value, found = [])
    case value
    when Hash
      value.each do |key, nested|
        key_str = key.to_s
        found << key_str if key_str.match?(FORBIDDEN_METADATA_KEY_PATTERN)
        collect_forbidden_keys(nested, found)
      end
    when Array
      value.each { |item| collect_forbidden_keys(item, found) }
    end
    found
  end
end
