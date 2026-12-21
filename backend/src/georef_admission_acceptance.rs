//! Test-only acceptance cases for D-005/D-006.
//! Register as a child of georef_admission.rs; do not expose in production.
use super::*;
use crate::georef_validation::{
    APPROVED_PROVINCE_IDS, ManifestDto, ValidatedCandidate, parse_manifest, sha256_hex,
    validate_candidate,
};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

fn candidate_for(
    snapshot_id: &str,
    description: &str,
    entries: &[(String, String)],
) -> ValidatedCandidate {
    let provinces = APPROVED_PROVINCE_IDS
        .iter()
        .map(|id| json!({"id": id, "name": format!("Provincia {id}")}))
        .collect::<Vec<_>>();
    let localities = entries.iter().map(|(province, id)| json!({"id": id, "province_id": province, "name": description, "department_id": null, "department_name": null, "category": "localidad"})).collect::<Vec<_>>();
    let p = serde_json::to_vec(&provinces).unwrap();
    let l = serde_json::to_vec(&localities).unwrap();
    let manifest = json!({"snapshot_id": snapshot_id, "schema_version": 1, "normalized_sha256": {"provinces_json": sha256_hex(&p), "localities_json": sha256_hex(&l)}, "record_counts": {"provinces": provinces.len(), "localities": localities.len()}});
    validate_candidate(
        parse_manifest(&serde_json::to_vec(&manifest).unwrap()).unwrap(),
        &p,
        &l,
    )
    .unwrap()
}

fn real_baseline() -> ValidatedCandidate {
    validate_candidate(
        parse_manifest(include_bytes!("../data/georef/manifest.json")).unwrap(),
        include_bytes!("../data/georef/provinces.json"),
        include_bytes!("../data/georef/localities.json"),
    )
    .unwrap()
}

fn auth(candidate: &ValidatedCandidate, expected: Option<&str>) -> Authorization {
    let m = candidate.manifest();
    Authorization {
        snapshot_id: m.snapshot_id.clone(),
        schema_version: m.schema_version,
        provinces_sha256: m.normalized_sha256.provinces_json.clone(),
        localities_sha256: m.normalized_sha256.localities_json.clone(),
        expected_active_snapshot_id: expected.map(str::to_owned),
    }
}

fn accepted(candidate: &ValidatedCandidate, active: bool) -> AcceptedSnapshot {
    let a = auth(candidate, None);
    AcceptedSnapshot {
        snapshot_id: a.snapshot_id,
        schema_version: a.schema_version,
        provinces_sha256: a.provinces_sha256,
        localities_sha256: a.localities_sha256,
        active,
    }
}

fn initial() -> CatalogState {
    CatalogState::try_new(None, vec![], LocalityInventory::default()).unwrap()
}
fn entries(province: &str, start: usize, end: usize) -> Vec<(String, String)> {
    (start..end)
        .map(|n| (province.to_owned(), format!("{province}{n:06}")))
        .collect()
}
fn inventory(available: &[(String, String)], retired: &[(String, String)]) -> LocalityInventory {
    let mut by = BTreeMap::<String, HashSet<String>>::new();
    for (province, id) in available {
        by.entry(province.clone()).or_default().insert(id.clone());
    }
    LocalityInventory {
        available_by_province: by,
        retired_ids: retired.iter().map(|(_, id)| id.clone()).collect(),
    }
}
fn state_with(
    active: &ValidatedCandidate,
    history: &[&ValidatedCandidate],
    inv: LocalityInventory,
) -> CatalogState {
    let mut snapshots: Vec<_> = history.iter().map(|c| accepted(c, false)).collect();
    snapshots.push(accepted(active, true));
    CatalogState::try_new(Some(active.manifest().snapshot_id.clone()), snapshots, inv).unwrap()
}
fn reject(
    candidate: &ValidatedCandidate,
    authorization: &Authorization,
    state: &CatalogState,
    expected: AdmissionRejection,
) {
    let candidate_before = candidate.clone();
    let authorization_before = authorization.clone();
    let state_before = state.clone();
    assert_eq!(decide(candidate, authorization, state), Err(expected));
    assert_eq!(candidate, &candidate_before, "candidate mutated");
    assert_eq!(
        authorization, &authorization_before,
        "authorization mutated"
    );
    assert_eq!(state, &state_before, "catalog state mutated");
}

#[test]
fn acceptance_c001_precedence_and_rejection_preservation() {
    let rows = entries("14", 0, 1);
    let historical = candidate_for("historical", "Historical", &rows);
    let active = candidate_for("active", "Active", &rows);
    let novel = candidate_for("novel", "New description", &rows);
    let state = state_with(&active, &[&historical], inventory(&rows, &[]));
    let mut wrong = auth(&active, Some("stale"));
    wrong.snapshot_id = "wrong".into();
    reject(
        &active,
        &wrong,
        &state,
        AdmissionRejection::AuthorizationMismatch,
    );
    for a in [
        Authorization {
            schema_version: 2,
            ..auth(&active, Some("stale"))
        },
        Authorization {
            provinces_sha256: "e".repeat(64),
            ..auth(&active, Some("stale"))
        },
        Authorization {
            localities_sha256: "f".repeat(64),
            ..auth(&active, Some("stale"))
        },
    ] {
        reject(
            &active,
            &a,
            &state,
            AdmissionRejection::AuthorizationMismatch,
        );
    }
    for id in ["active", "historical"] {
        let conflict = candidate_for(id, "Conflicting content", &rows);
        reject(
            &conflict,
            &auth(&conflict, Some("stale")),
            &state,
            AdmissionRejection::SnapshotIdentityConflict,
        );
    }
    for expected in [Some("active"), Some("stale"), None] {
        assert_eq!(
            decide(&active, &auth(&active, expected), &state),
            Ok(AdmissionDecision::NoOp)
        );
    }
    reject(
        &historical,
        &auth(&historical, Some("stale")),
        &state,
        AdmissionRejection::HistoricalReplay,
    );
    let active_alias = candidate_for("active-alias", "Active", &rows);
    let history_alias = candidate_for("history-alias", "Historical", &rows);
    for alias in [&active_alias, &history_alias] {
        reject(
            alias,
            &auth(alias, Some("stale")),
            &state,
            AdmissionRejection::ContentAlias,
        );
    }
    reject(
        &novel,
        &auth(&novel, Some("stale")),
        &state,
        AdmissionRejection::StaleCas,
    );
    assert_eq!(
        decide(&novel, &auth(&novel, Some("active")), &state),
        Ok(AdmissionDecision::Eligible)
    );
}

#[test]
fn acceptance_real_initial_admission_and_independent_baseline_mismatches() {
    let c = real_baseline();
    let state = initial();
    assert_eq!(c.manifest().snapshot_id, INITIAL_SNAPSHOT_ID);
    assert_eq!(c.manifest().schema_version, 1);
    assert_eq!(c.provinces().len(), 24);
    assert_eq!(c.localities().len(), 4028);
    assert_eq!(
        sha256_hex(include_bytes!("../data/georef/provinces.json")),
        INITIAL_PROVINCES_SHA256
    );
    assert_eq!(
        sha256_hex(include_bytes!("../data/georef/localities.json")),
        INITIAL_LOCALITIES_SHA256
    );
    let approved = Authorization {
        snapshot_id: INITIAL_SNAPSHOT_ID.into(),
        schema_version: 1,
        provinces_sha256: INITIAL_PROVINCES_SHA256.into(),
        localities_sha256: INITIAL_LOCALITIES_SHA256.into(),
        expected_active_snapshot_id: None,
    };
    assert_eq!(
        decide(&c, &approved, &state),
        Ok(AdmissionDecision::Eligible)
    );
    let mut m = c.manifest().clone();
    m.snapshot_id = "not-the-approved-baseline".into();
    let wrong_id = validate_candidate(
        m,
        include_bytes!("../data/georef/provinces.json"),
        include_bytes!("../data/georef/localities.json"),
    )
    .unwrap();
    reject(
        &wrong_id,
        &auth(&wrong_id, None),
        &state,
        AdmissionRejection::InitialBaselineMismatch,
    );
    for field in [
        "province_hash",
        "locality_hash",
        "province_count",
        "locality_count",
    ] {
        let mut m: ManifestDto = c.manifest().clone();
        let mut p = c.provinces().to_vec();
        let mut l = c.localities().to_vec();
        match field {
            "province_hash" => m.normalized_sha256.provinces_json = "0".repeat(64),
            "locality_hash" => m.normalized_sha256.localities_json = "0".repeat(64),
            "province_count" => {
                p.pop().unwrap();
                m.record_counts.provinces = p.len();
            }
            "locality_count" => {
                l.pop().unwrap();
                m.record_counts.localities = l.len();
            }
            _ => unreachable!(),
        }
        let changed = ValidatedCandidate::test_fixture(m, p, l);
        reject(
            &changed,
            &auth(&changed, None),
            &state,
            AdmissionRejection::InitialBaselineMismatch,
        );
    }
}

#[test]
fn acceptance_catalog_invariants_at_constructor() {
    let rows = entries("14", 0, 1);
    let a = candidate_for("active", "Active", &rows);
    let b = candidate_for("historical", "Historical", &rows);
    let alias = candidate_for("alias", "Active", &rows);
    let inv = inventory(&rows, &[]);
    for (active_id, snapshots) in [
        (None, vec![accepted(&a, false)]),
        (Some("absent".into()), vec![accepted(&a, true)]),
        (Some("active".into()), vec![]),
        (
            Some("active".into()),
            vec![accepted(&a, true), accepted(&b, true)],
        ),
        (
            Some("active".into()),
            vec![accepted(&a, true), accepted(&a, false)],
        ),
        (
            Some("active".into()),
            vec![accepted(&a, true), accepted(&alias, false)],
        ),
    ] {
        assert_eq!(
            CatalogState::try_new(active_id, snapshots, LocalityInventory::default()),
            Err(AdmissionRejection::InconsistentCatalogState)
        );
    }
    let mut duplicated = inv.clone();
    duplicated
        .available_by_province
        .insert("06".into(), [rows[0].1.clone()].into_iter().collect());
    let overlap = inventory(&rows, &rows);
    for bad in [duplicated, overlap] {
        assert_eq!(
            CatalogState::try_new(Some("active".into()), vec![accepted(&a, true)], bad),
            Err(AdmissionRejection::InconsistentCatalogState)
        );
    }
    let retired = entries("14", 100, 101);
    for bad in [inv, inventory(&[], &retired), inventory(&rows, &retired)] {
        assert_eq!(
            CatalogState::try_new(None, vec![], bad),
            Err(AdmissionRejection::InconsistentCatalogState)
        );
    }
    assert!(CatalogState::try_new(None, vec![], LocalityInventory::default()).is_ok());
}

#[test]
fn acceptance_global_and_provincial_vectors_via_decide() {
    for (missing, new, observed, projected, pass) in [
        (19, 0, 0, 81, true),
        (20, 0, 0, 80, true),
        (21, 0, 0, 79, false),
        (21, 21, 0, 100, false),
        (21, 0, 21, 79, false),
        (0, 0, 50, 100, true),
        (20, 10, 10, 90, true),
    ] {
        for ballast in [false, true] {
            let previous = entries("14", 0, 100);
            let retired = entries("14", 1000, 1000 + observed);
            let mut old = previous.clone();
            let mut incoming = entries("14", missing, 100);
            incoming.extend(entries("14", 100, 100 + new));
            incoming.extend(retired.clone());
            if ballast {
                old.extend(entries("06", 0, 900));
                incoming.extend(entries("06", 0, 900));
            }
            let active = candidate_for("active", "Before", &old);
            let c = candidate_for("candidate", "After", &incoming);
            let state = state_with(&active, &[], inventory(&old, &retired));
            let auth = auth(&c, Some("active"));
            let current_ids: HashSet<_> = c.localities().iter().map(|l| l.id().as_str()).collect();
            assert_eq!(
                retired
                    .iter()
                    .filter(|(_, id)| current_ids.contains(id.as_str()))
                    .count(),
                observed
            );
            let global = calculate_metrics(
                "global",
                None,
                &state.available_ids(),
                &state.inventory.retired_ids,
                &c,
            );
            let province = calculate_metrics(
                "province",
                Some("14".into()),
                &state.inventory.available_by_province["14"],
                &state.inventory.retired_ids,
                &c,
            );
            let extra = if ballast { 900 } else { 0 };
            let net = 100usize.saturating_sub(projected);
            assert_eq!(
                (
                    global.previous_available,
                    global.projected_available,
                    global.missing_available_identities,
                    global.net_reduction
                ),
                (100 + extra, projected + extra, missing, net)
            );
            assert_eq!(
                (
                    province.previous_available,
                    province.projected_available,
                    province.missing_available_identities,
                    province.net_reduction
                ),
                (100, projected, missing, net)
            );
            if pass {
                assert_eq!(decide(&c, &auth, &state), Ok(AdmissionDecision::Eligible));
            } else {
                let disappearance = missing * 5 > 100;
                let net_violation = net * 5 > 100;
                let reduction_type = match (disappearance, net_violation) {
                    (true, true) => "available_identity_disappearance_and_net_reduction",
                    (true, false) => "available_identity_disappearance",
                    (false, true) => "net_reduction",
                    _ => unreachable!(),
                };
                reject(
                    &c,
                    &auth,
                    &state,
                    AdmissionRejection::CompletenessReduction {
                        scope: if ballast {
                            "province".into()
                        } else {
                            "global".into()
                        },
                        province_id: if ballast { Some("14".into()) } else { None },
                        reduction_type: reduction_type.into(),
                        missing,
                        previous: 100,
                        projected,
                        net_reduction: net,
                        disappearance_violation: disappearance,
                        net_reduction_violation: net_violation,
                    },
                );
            }
        }
    }
}

#[test]
fn acceptance_deterministic_order_and_empty_denominators() {
    let mut old = entries("06", 0, 10);
    old.extend(entries("14", 0, 10));
    old.extend(entries("10", 0, 980));
    let mut incoming = entries("06", 3, 10);
    incoming.extend(entries("14", 3, 10));
    incoming.extend(entries("10", 0, 980));
    let active = candidate_for("active", "Before", &old);
    let c = candidate_for("candidate", "After", &incoming);
    let a = auth(&c, Some("active"));
    for reverse in [false, true] {
        let mut ordered = old.clone();
        if reverse {
            ordered.reverse();
        }
        let state = state_with(&active, &[], inventory(&ordered, &[]));
        match decide(&c, &a, &state) {
            Err(AdmissionRejection::CompletenessReduction {
                province_id,
                previous,
                projected,
                missing,
                ..
            }) => {
                assert_eq!(province_id, Some("06".into()));
                assert_eq!((previous, projected, missing), (10, 7, 3));
            }
            result => panic!("unexpected result: {result:?}"),
        }
    }
    let old = entries("06", 0, 10);
    let mut incoming = old.clone();
    incoming.extend(entries("14", 0, 1));
    let active = candidate_for("active", "Before", &old);
    let c = candidate_for("candidate", "After", &incoming);
    let mut inv = inventory(&old, &[]);
    inv.available_by_province
        .insert("14".into(), HashSet::new());
    let state = state_with(&active, &[], inv);
    let m = calculate_metrics(
        "province",
        Some("14".into()),
        &state.inventory.available_by_province["14"],
        &state.inventory.retired_ids,
        &c,
    );
    assert_eq!(
        (
            m.previous_available,
            m.projected_available,
            m.missing_available_identities,
            m.net_reduction
        ),
        (0, 1, 0, 0)
    );
    assert_eq!(
        decide(&c, &auth(&c, Some("active")), &state),
        Ok(AdmissionDecision::Eligible)
    );
    let state = state_with(&active, &[], inventory(&[], &old));
    let m = calculate_metrics(
        "global",
        None,
        &state.available_ids(),
        &state.inventory.retired_ids,
        &c,
    );
    assert_eq!(
        (
            m.previous_available,
            m.projected_available,
            m.missing_available_identities,
            m.net_reduction
        ),
        (0, 1, 0, 0)
    );
    assert_eq!(
        decide(&c, &auth(&c, Some("active")), &state),
        Ok(AdmissionDecision::Eligible)
    );
}
