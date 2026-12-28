use std::collections::HashSet;

use crate::georef_validation::{
    INITIAL_LOCALITIES_SHA256, INITIAL_PROVINCES_SHA256, INITIAL_SNAPSHOT_ID, ValidatedCandidate,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authorization {
    pub snapshot_id: String,
    pub schema_version: u32,
    pub provinces_sha256: String,
    pub localities_sha256: String,
    pub expected_active_snapshot_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedSnapshot {
    pub snapshot_id: String,
    pub schema_version: u32,
    pub provinces_sha256: String,
    pub localities_sha256: String,
    pub active: bool,
}

/// A validated, read-only view of the accepted catalog state.
///
/// ```compile_fail
/// use bookflow_backend::georef_admission::CatalogState;
/// let _state = CatalogState { active_snapshot_id: None, accepted: vec![], inventory: todo!() };
/// ```
///
/// ```compile_fail
/// use bookflow_backend::georef_admission::CatalogState;
/// fn mutate(state: &mut CatalogState) {
///     state.accepted.clear();
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogState {
    active_snapshot_id: Option<String>,
    accepted: Vec<AcceptedSnapshot>,
    inventory: LocalityInventory,
}

#[cfg(test)]
#[path = "georef_admission_acceptance.rs"]
mod acceptance;

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct LocalityInventory {
    pub available_by_province: std::collections::BTreeMap<String, HashSet<String>>,
    pub retired_ids: HashSet<String>,
}

impl CatalogState {
    pub fn try_new(
        active_snapshot_id: Option<String>,
        accepted: Vec<AcceptedSnapshot>,
        inventory: LocalityInventory,
    ) -> Result<Self, AdmissionRejection> {
        let mut ids = HashSet::new();
        for (province, province_ids) in &inventory.available_by_province {
            if province.trim().is_empty() {
                return Err(AdmissionRejection::InconsistentCatalogState);
            }
            for id in province_ids {
                if !ids.insert(id.clone()) {
                    return Err(AdmissionRejection::InconsistentCatalogState);
                }
            }
        }
        if ids.intersection(&inventory.retired_ids).next().is_some() {
            return Err(AdmissionRejection::InconsistentCatalogState);
        }
        if accepted.is_empty() && (!ids.is_empty() || !inventory.retired_ids.is_empty()) {
            return Err(AdmissionRejection::InconsistentCatalogState);
        }
        if accepted
            .iter()
            .map(|s| &s.snapshot_id)
            .collect::<HashSet<_>>()
            .len()
            != accepted.len()
            || accepted
                .iter()
                .map(|s| (&s.schema_version, &s.provinces_sha256, &s.localities_sha256))
                .collect::<HashSet<_>>()
                .len()
                != accepted.len()
        {
            return Err(AdmissionRejection::InconsistentCatalogState);
        }
        let active_count = accepted.iter().filter(|s| s.active).count();
        if !accepted.is_empty() && active_count != 1
            || active_count > 1
            || active_snapshot_id
                .as_ref()
                .is_some_and(|id| !accepted.iter().any(|s| s.active && &s.snapshot_id == id))
            || active_snapshot_id.is_none() && active_count > 0
        {
            return Err(AdmissionRejection::InconsistentCatalogState);
        }
        Ok(Self {
            active_snapshot_id,
            accepted,
            inventory,
        })
    }

    pub fn active_snapshot_id(&self) -> Option<&str> {
        self.active_snapshot_id.as_deref()
    }

    pub fn inventory(&self) -> &LocalityInventory {
        &self.inventory
    }

    pub fn accepted(&self) -> &[AcceptedSnapshot] {
        &self.accepted
    }

    fn available_ids(&self) -> HashSet<String> {
        self.inventory
            .available_by_province
            .values()
            .flatten()
            .cloned()
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdmissionRejection {
    #[error("candidate authorization does not match")]
    AuthorizationMismatch,
    #[error("snapshot ID conflicts with accepted identity")]
    SnapshotIdentityConflict,
    #[error("historical snapshot replay is not accepted")]
    HistoricalReplay,
    #[error("snapshot content aliases an accepted snapshot")]
    ContentAlias,
    #[error("expected active snapshot is stale")]
    StaleCas,
    #[error("initial admission must match the approved baseline")]
    InitialBaselineMismatch,
    #[error("catalog reduction exceeds the 20 percent safety threshold")]
    CompletenessReduction {
        scope: String,
        province_id: Option<String>,
        reduction_type: String,
        missing: usize,
        previous: usize,
        projected: usize,
        net_reduction: usize,
        disappearance_violation: bool,
        net_reduction_violation: bool,
    },
    #[error("catalog state is inconsistent")]
    InconsistentCatalogState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdmissionDecision {
    NoOp,
    Eligible,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CompletenessMetrics {
    scope: String,
    province_id: Option<String>,
    previous_available: usize,
    projected_available: usize,
    missing_available_identities: usize,
    net_reduction: usize,
}

fn exceeds_threshold(loss: usize, previous: usize) -> bool {
    loss > previous / 5
}

pub fn decide(
    candidate: &ValidatedCandidate,
    authorization: &Authorization,
    state: &CatalogState,
) -> Result<AdmissionDecision, AdmissionRejection> {
    let identity_matches = authorization.snapshot_id == candidate.manifest().snapshot_id
        && authorization.schema_version == candidate.manifest().schema_version
        && authorization.provinces_sha256 == candidate.manifest().normalized_sha256.provinces_json
        && authorization.localities_sha256
            == candidate.manifest().normalized_sha256.localities_json;
    if !identity_matches {
        return Err(AdmissionRejection::AuthorizationMismatch);
    }
    if let Some(existing) = state
        .accepted
        .iter()
        .find(|s| s.snapshot_id == candidate.manifest().snapshot_id)
    {
        if existing.schema_version != candidate.manifest().schema_version
            || existing.provinces_sha256 != authorization.provinces_sha256
            || existing.localities_sha256 != authorization.localities_sha256
        {
            return Err(AdmissionRejection::SnapshotIdentityConflict);
        }
    }
    if state.active_snapshot_id.as_deref() == Some(candidate.manifest().snapshot_id.as_str()) {
        return Ok(AdmissionDecision::NoOp);
    }
    if state
        .accepted
        .iter()
        .any(|s| s.snapshot_id == candidate.manifest().snapshot_id)
    {
        return Err(AdmissionRejection::HistoricalReplay);
    }
    if state.accepted.iter().any(|s| {
        s.schema_version == candidate.manifest().schema_version
            && s.provinces_sha256 == authorization.provinces_sha256
            && s.localities_sha256 == authorization.localities_sha256
    }) {
        return Err(AdmissionRejection::ContentAlias);
    }
    if authorization.expected_active_snapshot_id != state.active_snapshot_id {
        return Err(AdmissionRejection::StaleCas);
    }
    if state.accepted.is_empty()
        && (candidate.manifest().snapshot_id != INITIAL_SNAPSHOT_ID
            || candidate.manifest().normalized_sha256.provinces_json != INITIAL_PROVINCES_SHA256
            || candidate.manifest().normalized_sha256.localities_json != INITIAL_LOCALITIES_SHA256
            || candidate.provinces().len() != 24
            || candidate.localities().len() != 4028)
    {
        return Err(AdmissionRejection::InitialBaselineMismatch);
    }
    if !state.accepted.is_empty() {
        if let Some(rejection) = completeness_rejection(state, candidate) {
            return Err(rejection);
        }
    }
    Ok(AdmissionDecision::Eligible)
}

fn completeness_rejection(
    state: &CatalogState,
    candidate: &ValidatedCandidate,
) -> Option<AdmissionRejection> {
    let global = calculate_metrics(
        "global",
        None,
        &state.available_ids(),
        &state.inventory.retired_ids,
        candidate,
    );
    let global_disappearance = exceeds_threshold(
        global.missing_available_identities,
        global.previous_available,
    );
    let global_net = exceeds_threshold(global.net_reduction, global.previous_available);
    if global_disappearance || global_net {
        return Some(AdmissionRejection::CompletenessReduction {
            scope: global.scope,
            province_id: global.province_id,
            reduction_type: if global_disappearance && global_net {
                "available_identity_disappearance_and_net_reduction"
            } else if global_disappearance {
                "available_identity_disappearance"
            } else {
                "net_reduction"
            }
            .into(),
            missing: global.missing_available_identities,
            previous: global.previous_available,
            projected: global.projected_available,
            net_reduction: global.net_reduction,
            disappearance_violation: global_disappearance,
            net_reduction_violation: global_net,
        });
    }
    for (province, ids) in &state.inventory.available_by_province {
        let metrics = calculate_metrics(
            "province",
            Some(province.clone()),
            ids,
            &state.inventory.retired_ids,
            candidate,
        );
        let disappearance = exceeds_threshold(
            metrics.missing_available_identities,
            metrics.previous_available,
        );
        let net = exceeds_threshold(metrics.net_reduction, metrics.previous_available);
        if disappearance || net {
            return Some(AdmissionRejection::CompletenessReduction {
                scope: metrics.scope,
                province_id: metrics.province_id,
                reduction_type: if disappearance && net {
                    "available_identity_disappearance_and_net_reduction"
                } else if disappearance {
                    "available_identity_disappearance"
                } else {
                    "net_reduction"
                }
                .into(),
                missing: metrics.missing_available_identities,
                previous: metrics.previous_available,
                projected: metrics.projected_available,
                net_reduction: metrics.net_reduction,
                disappearance_violation: disappearance,
                net_reduction_violation: net,
            });
        }
    }
    None
}

fn calculate_metrics(
    scope: &str,
    province_id: Option<String>,
    previous: &HashSet<String>,
    retired: &HashSet<String>,
    candidate: &ValidatedCandidate,
) -> CompletenessMetrics {
    let candidate_ids: HashSet<&str> = candidate
        .localities()
        .iter()
        .filter(|l| {
            province_id
                .as_deref()
                .is_none_or(|p| l.province_id().as_str() == p)
        })
        .map(|l| l.id().as_str())
        .collect();
    let missing = previous
        .iter()
        .filter(|id| !candidate_ids.contains(id.as_str()))
        .count();
    let new = candidate_ids
        .iter()
        .filter(|id| !previous.contains(**id) && !retired.contains(**id))
        .count();
    let projected = previous.len().saturating_sub(missing).saturating_add(new);
    CompletenessMetrics {
        scope: scope.into(),
        province_id,
        previous_available: previous.len(),
        projected_available: projected,
        missing_available_identities: missing,
        net_reduction: previous.len().saturating_sub(projected),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geographic::{GeographicLocality, GeographicProvince, LocalityId, ProvinceId};
    use crate::georef_validation::{CountsDto, HashesDto, ManifestDto};

    fn candidate(id: &str, p: &str, l: &str) -> ValidatedCandidate {
        ValidatedCandidate::test_fixture(
            ManifestDto {
                snapshot_id: id.into(),
                schema_version: 1,
                retrieved_at: None,
                source: None,
                source_urls: None,
                raw_sha256: None,
                normalized_sha256: HashesDto {
                    provinces_json: p.into(),
                    localities_json: l.into(),
                },
                record_counts: CountsDto {
                    provinces: 1,
                    localities: 1,
                },
                transformation: None,
                license: None,
                attribution: None,
                modified: None,
            },
            vec![
                GeographicProvince::try_new(ProvinceId::try_new("02").unwrap(), "Córdoba").unwrap(),
            ],
            vec![
                GeographicLocality::try_new(
                    LocalityId::try_new("0001").unwrap(),
                    ProvinceId::try_new("02").unwrap(),
                    "San José",
                    None,
                    None,
                    "localidad",
                    true,
                )
                .unwrap(),
            ],
        )
    }

    fn candidate_with_ids(
        id: &str,
        ids: impl IntoIterator<Item = String>,
        province: &str,
    ) -> ValidatedCandidate {
        let localities = ids
            .into_iter()
            .map(|id| {
                let locality_province = if id.starts_with("06-") {
                    "06"
                } else if id.starts_with("14-") {
                    "14"
                } else {
                    province
                };
                GeographicLocality::try_new(
                    LocalityId::try_new(id).unwrap(),
                    ProvinceId::try_new(locality_province).unwrap(),
                    "Name",
                    None,
                    None,
                    "localidad",
                    true,
                )
                .unwrap()
            })
            .collect();
        ValidatedCandidate::test_fixture(
            ManifestDto {
                snapshot_id: id.into(),
                schema_version: 1,
                retrieved_at: None,
                source: None,
                source_urls: None,
                raw_sha256: None,
                normalized_sha256: HashesDto {
                    provinces_json: "a".repeat(64),
                    localities_json: "b".repeat(64),
                },
                record_counts: CountsDto {
                    provinces: 1,
                    localities: 1,
                },
                transformation: None,
                license: None,
                attribution: None,
                modified: None,
            },
            vec![],
            localities,
        )
    }

    fn admitted_state(inventory: LocalityInventory) -> CatalogState {
        CatalogState::try_new(
            Some("s1".into()),
            vec![AcceptedSnapshot {
                snapshot_id: "s1".into(),
                schema_version: 1,
                provinces_sha256: "c".repeat(64),
                localities_sha256: "d".repeat(64),
                active: true,
            }],
            inventory,
        )
        .unwrap()
    }

    fn auth_for(candidate: &ValidatedCandidate, expected: Option<&str>) -> Authorization {
        Authorization {
            snapshot_id: candidate.manifest().snapshot_id.clone(),
            schema_version: candidate.manifest().schema_version,
            provinces_sha256: candidate
                .manifest()
                .normalized_sha256
                .provinces_json
                .clone(),
            localities_sha256: candidate
                .manifest()
                .normalized_sha256
                .localities_json
                .clone(),
            expected_active_snapshot_id: expected.map(str::to_owned),
        }
    }

    fn state() -> CatalogState {
        CatalogState {
            active_snapshot_id: None,
            accepted: vec![],
            inventory: LocalityInventory {
                available_by_province: Default::default(),
                retired_ids: Default::default(),
            },
        }
    }

    #[test]
    fn exact_active_noop_precedes_stale_cas() {
        let c = candidate("s1", "p", "l");
        let a = Authorization {
            snapshot_id: "s1".into(),
            schema_version: 1,
            provinces_sha256: "p".into(),
            localities_sha256: "l".into(),
            expected_active_snapshot_id: Some("old".into()),
        };
        let mut s = state();
        s.active_snapshot_id = Some("s1".into());
        s.accepted.push(AcceptedSnapshot {
            snapshot_id: "s1".into(),
            schema_version: 1,
            provinces_sha256: "p".into(),
            localities_sha256: "l".into(),
            active: true,
        });
        assert_eq!(decide(&c, &a, &s), Ok(AdmissionDecision::NoOp));
    }

    #[test]
    fn aliases_and_historical_replay_precede_cas() {
        let c = candidate("s2", "p", "l");
        let a = Authorization {
            snapshot_id: "s2".into(),
            schema_version: 1,
            provinces_sha256: "p".into(),
            localities_sha256: "l".into(),
            expected_active_snapshot_id: None,
        };
        let mut s = state();
        s.active_snapshot_id = Some("s1".into());
        s.accepted.push(AcceptedSnapshot {
            snapshot_id: "s1".into(),
            schema_version: 1,
            provinces_sha256: "p".into(),
            localities_sha256: "l".into(),
            active: true,
        });
        assert_eq!(decide(&c, &a, &s), Err(AdmissionRejection::ContentAlias));
    }

    #[test]
    fn rejects_inconsistent_catalog_shapes() {
        let accepted = vec![AcceptedSnapshot {
            snapshot_id: "s1".into(),
            schema_version: 1,
            provinces_sha256: "p".into(),
            localities_sha256: "l".into(),
            active: true,
        }];
        assert!(CatalogState::try_new(None, accepted.clone(), Default::default()).is_err());
        assert!(
            CatalogState::try_new(Some("missing".into()), accepted.clone(), Default::default())
                .is_err()
        );
        let duplicate = vec![accepted[0].clone(), accepted[0].clone()];
        assert!(CatalogState::try_new(Some("s1".into()), duplicate, Default::default()).is_err());
    }

    #[test]
    fn reports_structured_provincial_completeness_counts() {
        let c = candidate("s2", "p2", "l2");
        let a = Authorization {
            snapshot_id: "s2".into(),
            schema_version: 1,
            provinces_sha256: "p2".into(),
            localities_sha256: "l2".into(),
            expected_active_snapshot_id: Some("s1".into()),
        };
        let accepted = vec![AcceptedSnapshot {
            snapshot_id: "s1".into(),
            schema_version: 1,
            provinces_sha256: "p1".into(),
            localities_sha256: "l1".into(),
            active: true,
        }];
        let mut ids = HashSet::new();
        for n in 0..6 {
            ids.insert(format!("{n:04}"));
        }
        let mut by_province = std::collections::HashMap::new();
        by_province.insert("02".into(), ids);
        let s = CatalogState::try_new(
            Some("s1".into()),
            accepted,
            LocalityInventory {
                available_by_province: by_province.into_iter().collect(),
                retired_ids: Default::default(),
            },
        )
        .unwrap();
        match decide(&c, &a, &s) {
            Err(AdmissionRejection::CompletenessReduction {
                scope,
                missing,
                previous,
                ..
            }) => {
                assert_eq!(scope, "global");
                assert_eq!((missing, previous), (5, 6));
            }
            other => panic!("unexpected decision: {other:?}"),
        }
    }

    #[test]
    fn red_nonempty_history_requires_an_active_snapshot() {
        let accepted = vec![AcceptedSnapshot {
            snapshot_id: "s1".into(),
            schema_version: 1,
            provinces_sha256: "p".into(),
            localities_sha256: "l".into(),
            active: false,
        }];
        assert!(CatalogState::try_new(None, accepted, Default::default()).is_err());
        let retired_only = LocalityInventory {
            available_by_province: Default::default(),
            retired_ids: ["retired".into()].into_iter().collect(),
        };
        assert!(CatalogState::try_new(None, vec![], retired_only).is_err());
        let mixed = LocalityInventory {
            available_by_province: [("02".into(), ["available".into()].into_iter().collect())]
                .into_iter()
                .collect(),
            retired_ids: ["retired".into()].into_iter().collect(),
        };
        assert!(CatalogState::try_new(None, vec![], mixed).is_err());
        assert!(CatalogState::try_new(None, vec![], LocalityInventory::default()).is_ok());
    }

    #[test]
    fn red_inconsistent_history_cannot_bypass_initial_baseline() {
        let manifest = crate::georef_validation::parse_manifest(include_bytes!(
            "../data/georef/manifest.json"
        ))
        .unwrap();
        let candidate = crate::georef_validation::validate_candidate(
            manifest,
            include_bytes!("../data/georef/provinces.json"),
            include_bytes!("../data/georef/localities.json"),
        )
        .unwrap();
        let authorization = Authorization {
            snapshot_id: INITIAL_SNAPSHOT_ID.into(),
            schema_version: 1,
            provinces_sha256: INITIAL_PROVINCES_SHA256.into(),
            localities_sha256: INITIAL_LOCALITIES_SHA256.into(),
            expected_active_snapshot_id: None,
        };
        let state = CatalogState {
            active_snapshot_id: None,
            accepted: vec![AcceptedSnapshot {
                snapshot_id: "historical".into(),
                schema_version: 1,
                provinces_sha256: "old-p".into(),
                localities_sha256: "old-l".into(),
                active: false,
            }],
            inventory: LocalityInventory {
                available_by_province: Default::default(),
                retired_ids: Default::default(),
            },
        };
        let _ = (candidate, authorization);
        assert!(
            CatalogState::try_new(state.active_snapshot_id, state.accepted, state.inventory)
                .is_err()
        );
    }

    #[test]
    fn authorization_mismatches_are_independently_rejected() {
        let candidate = candidate("s1", "p", "l");
        for authorization in [
            Authorization {
                snapshot_id: "wrong".into(),
                schema_version: 1,
                provinces_sha256: "p".into(),
                localities_sha256: "l".into(),
                expected_active_snapshot_id: None,
            },
            Authorization {
                snapshot_id: "s1".into(),
                schema_version: 2,
                provinces_sha256: "p".into(),
                localities_sha256: "l".into(),
                expected_active_snapshot_id: None,
            },
            Authorization {
                snapshot_id: "s1".into(),
                schema_version: 1,
                provinces_sha256: "wrong".into(),
                localities_sha256: "l".into(),
                expected_active_snapshot_id: None,
            },
            Authorization {
                snapshot_id: "s1".into(),
                schema_version: 1,
                provinces_sha256: "p".into(),
                localities_sha256: "wrong".into(),
                expected_active_snapshot_id: None,
            },
        ] {
            assert!(matches!(
                decide(&candidate, &authorization, &state()),
                Err(AdmissionRejection::AuthorizationMismatch)
            ));
        }
    }

    #[test]
    fn active_candidate_with_wrong_authorization_is_not_a_noop() {
        let candidate = candidate("s1", "p", "l");
        let authorization = Authorization {
            snapshot_id: "wrong".into(),
            schema_version: 1,
            provinces_sha256: "p".into(),
            localities_sha256: "l".into(),
            expected_active_snapshot_id: Some("stale".into()),
        };
        let state = CatalogState {
            active_snapshot_id: Some("s1".into()),
            accepted: vec![AcceptedSnapshot {
                snapshot_id: "s1".into(),
                schema_version: 1,
                provinces_sha256: "p".into(),
                localities_sha256: "l".into(),
                active: true,
            }],
            inventory: LocalityInventory {
                available_by_province: Default::default(),
                retired_ids: Default::default(),
            },
        };
        assert!(matches!(
            decide(&candidate, &authorization, &state),
            Err(AdmissionRejection::AuthorizationMismatch)
        ));
    }

    #[test]
    fn successful_subsequent_admission_is_eligible() {
        let candidate = candidate("s2", "p2", "l2");
        let authorization = Authorization {
            snapshot_id: "s2".into(),
            schema_version: 1,
            provinces_sha256: "p2".into(),
            localities_sha256: "l2".into(),
            expected_active_snapshot_id: Some("s1".into()),
        };
        let state = CatalogState {
            active_snapshot_id: Some("s1".into()),
            accepted: vec![AcceptedSnapshot {
                snapshot_id: "s1".into(),
                schema_version: 1,
                provinces_sha256: "p1".into(),
                localities_sha256: "l1".into(),
                active: true,
            }],
            inventory: LocalityInventory {
                available_by_province: Default::default(),
                retired_ids: Default::default(),
            },
        };
        assert_eq!(
            decide(&candidate, &authorization, &state),
            Ok(AdmissionDecision::Eligible)
        );
    }

    #[test]
    fn actual_approved_baseline_is_eligible_for_initial_admission() {
        let manifest = crate::georef_validation::parse_manifest(include_bytes!(
            "../data/georef/manifest.json"
        ))
        .unwrap();
        let candidate = crate::georef_validation::validate_candidate(
            manifest,
            include_bytes!("../data/georef/provinces.json"),
            include_bytes!("../data/georef/localities.json"),
        )
        .unwrap();
        let authorization = Authorization {
            snapshot_id: INITIAL_SNAPSHOT_ID.into(),
            schema_version: 1,
            provinces_sha256: INITIAL_PROVINCES_SHA256.into(),
            localities_sha256: INITIAL_LOCALITIES_SHA256.into(),
            expected_active_snapshot_id: None,
        };
        let state = CatalogState::try_new(None, vec![], LocalityInventory::default()).unwrap();
        assert_eq!(
            decide(&candidate, &authorization, &state),
            Ok(AdmissionDecision::Eligible)
        );
    }

    #[test]
    fn exact_threshold_helper_is_overflow_safe() {
        assert!(!exceeds_threshold(0, 0));
        assert!(exceeds_threshold(1, 4));
        assert!(!exceeds_threshold(1, 5));
        assert!(exceeds_threshold(2, 5));
        assert!(!exceeds_threshold(usize::MAX / 5, usize::MAX));
        assert!(exceeds_threshold(usize::MAX / 5 + 1, usize::MAX));
        assert!(exceeds_threshold(usize::MAX, usize::MAX));
    }

    #[test]
    fn completeness_vectors_report_projection_and_reduction() {
        let previous: HashSet<String> = (0..100).map(|n| format!("{n:03}")).collect();
        for (missing, new, retired, projected, pass) in [
            (19, 0, 0, 81, true),
            (20, 0, 0, 80, true),
            (21, 0, 0, 79, false),
            (21, 21, 0, 100, false),
            (21, 0, 21, 79, false),
            (0, 0, 50, 100, true),
            (20, 10, 10, 90, true),
        ] {
            let mut candidate_ids: Vec<String> =
                (missing..100).map(|n| format!("{n:03}")).collect();
            candidate_ids.extend((100..100 + new).map(|n| format!("{n:03}")));
            candidate_ids.extend((1000..1000 + retired).map(|n| format!("{n:03}")));
            assert!(retired == 0 || candidate_ids.iter().any(|id| id == "1000"));
            let localities = candidate_ids
                .iter()
                .map(|id| {
                    GeographicLocality::try_new(
                        LocalityId::try_new(id).unwrap(),
                        ProvinceId::try_new("02").unwrap(),
                        "x",
                        None,
                        None,
                        "localidad",
                        true,
                    )
                    .unwrap()
                })
                .collect();
            let candidate = ValidatedCandidate::test_fixture(
                ManifestDto {
                    snapshot_id: "v".into(),
                    schema_version: 1,
                    retrieved_at: None,
                    source: None,
                    source_urls: None,
                    raw_sha256: None,
                    normalized_sha256: HashesDto {
                        provinces_json: "p".into(),
                        localities_json: "l".into(),
                    },
                    record_counts: CountsDto {
                        provinces: 1,
                        localities: 1,
                    },
                    transformation: None,
                    license: None,
                    attribution: None,
                    modified: None,
                },
                vec![],
                localities,
            );
            let retired_ids: HashSet<String> =
                (1000..1000 + retired).map(|n| format!("{n:03}")).collect();
            let metrics = calculate_metrics("global", None, &previous, &retired_ids, &candidate);
            assert_eq!(
                (
                    metrics.previous_available,
                    metrics.projected_available,
                    metrics.missing_available_identities,
                    metrics.net_reduction
                ),
                (100, projected, missing, 100 - projected)
            );
            assert_eq!(
                exceeds_threshold(
                    metrics.missing_available_identities,
                    metrics.previous_available
                ),
                !pass
            );
        }
    }

    #[test]
    fn provincial_loss_exactly_twenty_percent_is_eligible() {
        let previous: HashSet<String> = (0..100).map(|n| format!("14-{n:03}")).collect();
        let candidate = candidate_with_ids("s2", (20..100).map(|n| format!("14-{n:03}")), "14");
        let mut by = std::collections::BTreeMap::new();
        by.insert("06".into(), HashSet::new());
        by.insert("14".into(), previous);
        let state = admitted_state(LocalityInventory {
            available_by_province: by,
            retired_ids: Default::default(),
        });
        assert_eq!(
            decide(&candidate, &auth_for(&candidate, Some("s1")), &state),
            Ok(AdmissionDecision::Eligible)
        );
    }

    #[test]
    fn provincial_loss_above_twenty_percent_rejects_when_global_passes() {
        let p14: HashSet<String> = (0..100).map(|n| format!("14-{n:03}")).collect();
        let p06: HashSet<String> = (0..900).map(|n| format!("06-{n:03}")).collect();
        let mut ids: Vec<String> = (21..100).map(|n| format!("14-{n:03}")).collect();
        ids.extend((0..900).map(|n| format!("06-{n:03}")));
        let candidate = candidate_with_ids("s2", ids, "14");
        let mut by = std::collections::BTreeMap::new();
        by.insert("06".into(), p06);
        by.insert("14".into(), p14);
        let state = admitted_state(LocalityInventory {
            available_by_province: by,
            retired_ids: Default::default(),
        });
        match decide(&candidate, &auth_for(&candidate, Some("s1")), &state) {
            Err(AdmissionRejection::CompletenessReduction {
                scope,
                province_id,
                previous,
                projected,
                missing,
                net_reduction,
                disappearance_violation,
                net_reduction_violation,
                ..
            }) => {
                assert_eq!(
                    (
                        scope,
                        province_id,
                        previous,
                        projected,
                        missing,
                        net_reduction
                    ),
                    ("province".into(), Some("14".into()), 100, 79, 21, 21)
                );
                assert!(disappearance_violation && net_reduction_violation);
            }
            result => panic!("unexpected result: {result:?}"),
        }
    }

    #[test]
    fn additions_cannot_mask_disappeared_identities() {
        let previous: HashSet<String> = (0..100).map(|n| format!("14-{n:03}")).collect();
        let mut ids: Vec<String> = (21..100).map(|n| format!("14-{n:03}")).collect();
        ids.extend((100..121).map(|n| format!("new-{n:03}")));
        let candidate = candidate_with_ids("s2", ids, "14");
        let mut by = std::collections::BTreeMap::new();
        by.insert("14".into(), previous);
        let state = admitted_state(LocalityInventory {
            available_by_province: by,
            retired_ids: Default::default(),
        });
        match decide(&candidate, &auth_for(&candidate, Some("s1")), &state) {
            Err(AdmissionRejection::CompletenessReduction {
                projected,
                missing,
                net_reduction,
                net_reduction_violation,
                ..
            }) => {
                assert_eq!((projected, missing, net_reduction), (100, 21, 0));
                assert!(!net_reduction_violation);
            }
            result => panic!("unexpected result: {result:?}"),
        }
    }

    #[test]
    fn retired_identities_do_not_increase_projected_availability() {
        let previous: HashSet<String> = (0..100).map(|n| format!("14-{n:03}")).collect();
        let mut ids: Vec<String> = (0..100).map(|n| format!("14-{n:03}")).collect();
        ids.push("retired-001".into());
        let candidate = candidate_with_ids("s2", ids, "14");
        let mut by = std::collections::BTreeMap::new();
        by.insert("14".into(), previous);
        let state = admitted_state(LocalityInventory {
            available_by_province: by,
            retired_ids: ["retired-001".into()].into_iter().collect(),
        });
        assert_eq!(
            decide(&candidate, &auth_for(&candidate, Some("s1")), &state),
            Ok(AdmissionDecision::Eligible)
        );
    }

    #[test]
    fn multiple_failing_provinces_report_lowest_province_id() {
        let p06: HashSet<String> = (0..10).map(|n| format!("06-{n:03}")).collect();
        let p14: HashSet<String> = (0..10).map(|n| format!("14-{n:03}")).collect();
        let p08: HashSet<String> = (0..980).map(|n| format!("08-{n:03}")).collect();
        let mut ids: Vec<String> = (3..10).map(|n| format!("06-{n:03}")).collect();
        ids.extend((3..10).map(|n| format!("14-{n:03}")));
        ids.extend((0..980).map(|n| format!("08-{n:03}")));
        let candidate = candidate_with_ids("s2", ids, "08");
        let mut by = std::collections::BTreeMap::new();
        by.insert("14".into(), p14);
        by.insert("06".into(), p06);
        by.insert("08".into(), p08);
        let state = admitted_state(LocalityInventory {
            available_by_province: by,
            retired_ids: Default::default(),
        });
        match decide(&candidate, &auth_for(&candidate, Some("s1")), &state) {
            Err(AdmissionRejection::CompletenessReduction { province_id, .. }) => {
                assert_eq!(province_id, Some("06".into()))
            }
            result => panic!("unexpected result: {result:?}"),
        }
    }

    #[test]
    fn empty_provincial_denominator_is_safe() {
        let candidate = candidate("s2", &"a".repeat(64), &"b".repeat(64));
        let state = admitted_state(LocalityInventory {
            available_by_province: [("14".into(), HashSet::new())].into_iter().collect(),
            retired_ids: Default::default(),
        });
        assert_eq!(
            decide(&candidate, &auth_for(&candidate, Some("s1")), &state),
            Ok(AdmissionDecision::Eligible)
        );
    }
}
