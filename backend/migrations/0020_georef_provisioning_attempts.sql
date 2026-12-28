-- Local academic provisioning only. No admission or geographic data is written here.
CREATE TABLE georef_provisioning_attempts (
  attempt_id UUID PRIMARY KEY,
  capability_id UUID NOT NULL UNIQUE,
  actor_user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
  external_issuer TEXT NOT NULL CHECK (length(btrim(external_issuer)) > 0),
  external_subject TEXT NOT NULL CHECK (length(btrim(external_subject)) > 0),
  operation TEXT NOT NULL CHECK (operation = 'local_academic_provision'),
  environment TEXT NOT NULL CHECK (environment = 'bookflow-demo'),
  target_descriptor JSONB NOT NULL CHECK (jsonb_typeof(target_descriptor) = 'object'),
  evidence_class TEXT NOT NULL CHECK (evidence_class = 'approved_academic_baseline'),
  approval_reference TEXT NOT NULL CHECK (approval_reference = 'M7-R-D04'),
  snapshot_id TEXT NOT NULL CHECK (snapshot_id = 'georef-v2.0-2026-12-16'),
  schema_version INTEGER NOT NULL CHECK (schema_version = 1),
  manifest_sha256 CHAR(64) NOT NULL CHECK (manifest_sha256 = 'fd32bf1cb377447e66992934b1c2deae1e965c83ff5ac4095183e63b8d51e581'),
  provinces_sha256 CHAR(64) NOT NULL CHECK (provinces_sha256 = 'c774bbad458f88bd6c6ae363f19252f63f101605f6c218488d8cea30f94fb199'),
  localities_sha256 CHAR(64) NOT NULL CHECK (localities_sha256 = 'c0b40ab493b4220fc450038a3f108e706a1fda3b71fcc16b6919ab8608994242'),
  province_count INTEGER NOT NULL CHECK (province_count = 24),
  locality_count INTEGER NOT NULL CHECK (locality_count = 4028),
  expected_active_snapshot_id TEXT,
  expected_max_sequence BIGINT,
  witness_version INTEGER NOT NULL CHECK (witness_version = 1),
  pre_state JSONB NOT NULL CHECK (jsonb_typeof(pre_state) = 'object'),
  expected_post_state JSONB NOT NULL CHECK (jsonb_typeof(expected_post_state) = 'object'),
  exact_active_noop BOOLEAN NOT NULL,
  issued_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  expires_at TIMESTAMPTZ NOT NULL,
  consumed_at TIMESTAMPTZ,
  state TEXT NOT NULL DEFAULT 'issued' CHECK (state IN (
    'issued', 'revoked', 'expired', 'consumed', 'confirmed_committed',
    'confirmed_noop', 'confirmed_not_committed', 'reconciliation_required',
    'reconciled_committed', 'reconciled_not_committed', 'inconclusive'
  )),
  terminal_at TIMESTAMPTZ,
  correlation_id UUID NOT NULL UNIQUE,
  CONSTRAINT georef_attempt_lifetime CHECK (expires_at = issued_at + INTERVAL '5 minutes'),
  CONSTRAINT georef_attempt_time_order CHECK (
    (consumed_at IS NULL OR (consumed_at >= issued_at AND consumed_at < expires_at))
    AND (terminal_at IS NULL OR terminal_at >= issued_at)
    AND (terminal_at IS NULL OR consumed_at IS NULL OR terminal_at >= consumed_at)
  ),
  CONSTRAINT georef_attempt_state_time CHECK (
    (state = 'issued' AND consumed_at IS NULL AND terminal_at IS NULL)
    OR (state IN ('revoked', 'expired') AND consumed_at IS NULL AND terminal_at IS NOT NULL)
    OR (state IN ('consumed', 'reconciliation_required', 'inconclusive') AND consumed_at IS NOT NULL AND terminal_at IS NULL)
    OR (state IN ('confirmed_committed', 'confirmed_noop', 'confirmed_not_committed', 'reconciled_committed', 'reconciled_not_committed') AND consumed_at IS NOT NULL AND terminal_at IS NOT NULL)
  )
);

CREATE TABLE georef_provisioning_audit (
  event_id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  attempt_id UUID NOT NULL REFERENCES georef_provisioning_attempts(attempt_id) ON DELETE RESTRICT,
  event_type TEXT NOT NULL CHECK (event_type IN (
    'issued', 'consumed', 'revoked', 'expired', 'dispatch_result',
    'commit_confirmed', 'noop_confirmed', 'reconciliation_observed', 'reconciliation_failed'
  )),
  occurred_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
  actor_user_id UUID REFERENCES users(id) ON DELETE RESTRICT,
  correlation_id UUID NOT NULL,
  evidence_class TEXT NOT NULL CHECK (evidence_class = 'approved_academic_baseline'),
  event_data JSONB NOT NULL CHECK (jsonb_typeof(event_data) = 'object')
);

CREATE UNIQUE INDEX georef_one_success_marker ON georef_provisioning_audit(attempt_id)
  WHERE event_type IN ('commit_confirmed', 'noop_confirmed');
CREATE INDEX georef_attempts_recovery ON georef_provisioning_attempts(state, consumed_at);
CREATE INDEX georef_attempts_actor ON georef_provisioning_attempts(actor_user_id, issued_at DESC);
CREATE INDEX georef_attempts_snapshot ON georef_provisioning_attempts(snapshot_id, issued_at DESC);
CREATE INDEX georef_audit_attempt_order ON georef_provisioning_audit(attempt_id, occurred_at, event_id);

CREATE FUNCTION georef_attempt_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'DELETE' THEN
    RAISE EXCEPTION 'provisioning attempts are retained' USING ERRCODE = '55006';
  END IF;
  IF (to_jsonb(NEW) - 'state' - 'consumed_at' - 'terminal_at')
     IS DISTINCT FROM (to_jsonb(OLD) - 'state' - 'consumed_at' - 'terminal_at') THEN
    RAISE EXCEPTION 'provisioning attempt binding is immutable' USING ERRCODE = '55006';
  END IF;
  IF OLD.consumed_at IS NOT NULL AND NEW.consumed_at IS DISTINCT FROM OLD.consumed_at THEN
    RAISE EXCEPTION 'consumption timestamp is immutable' USING ERRCODE = '55006';
  END IF;
  IF NOT (
    (OLD.state = 'issued' AND NEW.state IN ('consumed', 'revoked', 'expired'))
    OR (OLD.state = 'consumed' AND NEW.state IN ('confirmed_committed', 'confirmed_noop', 'confirmed_not_committed', 'reconciliation_required', 'reconciled_committed', 'reconciled_not_committed', 'inconclusive'))
    OR (OLD.state IN ('reconciliation_required', 'inconclusive') AND NEW.state IN ('reconciled_committed', 'reconciled_not_committed', 'inconclusive'))
  ) THEN
    RAISE EXCEPTION 'invalid provisioning attempt transition' USING ERRCODE = '55006';
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER georef_attempt_update_guard BEFORE UPDATE OR DELETE ON georef_provisioning_attempts
  FOR EACH ROW EXECUTE FUNCTION georef_attempt_guard();

CREATE FUNCTION georef_reject_provisioning_truncate() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'provisioning history is retained' USING ERRCODE = '55006';
END $$;
CREATE TRIGGER georef_attempt_truncate_guard BEFORE TRUNCATE ON georef_provisioning_attempts
  FOR EACH STATEMENT EXECUTE FUNCTION georef_reject_provisioning_truncate();

CREATE FUNCTION georef_audit_binding_guard() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE recorded georef_provisioning_attempts%ROWTYPE;
BEGIN
  SELECT * INTO recorded FROM georef_provisioning_attempts WHERE attempt_id = NEW.attempt_id;
  IF NOT FOUND OR NEW.correlation_id IS DISTINCT FROM recorded.correlation_id
     OR NEW.evidence_class IS DISTINCT FROM recorded.evidence_class
     OR NEW.actor_user_id IS DISTINCT FROM recorded.actor_user_id THEN
    RAISE EXCEPTION 'provisioning audit binding mismatch' USING ERRCODE = '23514';
  END IF;
  IF NEW.event_type = 'commit_confirmed' AND recorded.state <> 'confirmed_committed' THEN
    RAISE EXCEPTION 'commit marker requires confirmed_committed attempt state' USING ERRCODE = '23514';
  END IF;
  IF NEW.event_type = 'noop_confirmed' AND recorded.state <> 'confirmed_noop' THEN
    RAISE EXCEPTION 'no-op marker requires confirmed_noop attempt state' USING ERRCODE = '23514';
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER georef_audit_binding BEFORE INSERT ON georef_provisioning_audit
  FOR EACH ROW EXECUTE FUNCTION georef_audit_binding_guard();

CREATE FUNCTION georef_audit_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'provisioning audit is append only' USING ERRCODE = '55006';
END $$;
CREATE TRIGGER georef_audit_immutable BEFORE UPDATE OR DELETE ON georef_provisioning_audit
  FOR EACH ROW EXECUTE FUNCTION georef_audit_guard();
CREATE TRIGGER georef_audit_truncate_guard BEFORE TRUNCATE ON georef_provisioning_audit
  FOR EACH STATEMENT EXECUTE FUNCTION georef_reject_provisioning_truncate();
