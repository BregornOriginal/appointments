//! T-006.1 acceptance cases for BF-M7-026 through BF-M7-028.
use super::*;
use crate::geographic::{GeographicLocality, LocalityId, ProvinceId};
use crate::georef_admission::{
    AcceptedSnapshot, AdmissionDecision, Authorization, CatalogState, LocalityInventory, decide,
};
use crate::georef_validation::{
    APPROVED_PROVINCE_IDS, ValidatedCandidate, parse_manifest, sha256_hex,
};
use serde_json::json;

fn locality(id: &str, province: &str, name: &str, available: bool) -> GeographicLocality {
    GeographicLocality::try_new(
        LocalityId::try_new(id).unwrap(),
        ProvinceId::try_new(province).unwrap(),
        name,
        None,
        None,
        "localidad",
        available,
    )
    .unwrap()
}

fn locality_with_details(
    id: &str,
    province: &str,
    name: &str,
    department_id: Option<&str>,
    department_name: Option<&str>,
    category: &str,
) -> GeographicLocality {
    GeographicLocality::try_new(
        LocalityId::try_new(id).unwrap(),
        ProvinceId::try_new(province).unwrap(),
        name,
        department_id.map(str::to_owned),
        department_name.map(str::to_owned),
        category,
        true,
    )
    .unwrap()
}

fn candidate(snapshot: &str, localities: Vec<GeographicLocality>) -> ValidatedCandidate {
    let provinces = APPROVED_PROVINCE_IDS
        .iter()
        .map(|id| json!({ "id": id, "name": format!("Provincia {id}") }))
        .collect::<Vec<_>>();
    let localities_json = localities
        .iter()
        .map(|locality| {
            json!({
                "id": locality.id().as_str(),
                "province_id": locality.province_id().as_str(),
                "name": locality.name(),
                "department_id": locality.department_id(),
                "department_name": locality.department_name(),
                "category": locality.category()
            })
        })
        .collect::<Vec<_>>();
    let province_bytes = serde_json::to_vec(&provinces).unwrap();
    let locality_bytes = serde_json::to_vec(&localities_json).unwrap();
    let manifest = json!({
        "snapshot_id": snapshot,
        "schema_version": 1,
        "normalized_sha256": {
            "provinces_json": sha256_hex(&province_bytes),
            "localities_json": sha256_hex(&locality_bytes)
        },
        "record_counts": {
            "provinces": provinces.len(),
            "localities": localities.len()
        }
    });
    crate::georef_validation::validate_candidate(
        parse_manifest(&serde_json::to_vec(&manifest).unwrap()).unwrap(),
        &province_bytes,
        &locality_bytes,
    )
    .unwrap()
}

fn duplicate_candidate(localities: Vec<GeographicLocality>) -> ValidatedCandidate {
    let base = candidate("duplicate", vec![locality("seed", "02", "seed", true)]);
    ValidatedCandidate::test_fixture(
        base.manifest().clone(),
        base.provinces().to_vec(),
        localities,
    )
}

fn snapshot(snapshot_id: &str, localities_sha256: &str, active: bool) -> AcceptedSnapshot {
    AcceptedSnapshot {
        snapshot_id: snapshot_id.into(),
        schema_version: 1,
        provinces_sha256: "a".repeat(64),
        localities_sha256: localities_sha256.into(),
        active,
    }
}

fn state(rows: Vec<PersistedLocality>) -> PersistedCatalog {
    PersistedCatalog::new(Some(snapshot("old", &"b".repeat(64), true)), rows)
}

fn eligible() -> AdmissionDecision {
    AdmissionDecision::Eligible
}

fn accepted_for(candidate: &ValidatedCandidate, active: bool) -> AcceptedSnapshot {
    AcceptedSnapshot {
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
        active,
    }
}

fn authorization_for(candidate: &ValidatedCandidate) -> Authorization {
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
        expected_active_snapshot_id: Some(candidate.manifest().snapshot_id.clone()),
    }
}

fn catalog_state_for(candidate: &ValidatedCandidate) -> CatalogState {
    let mut available_by_province = std::collections::BTreeMap::new();
    for locality in candidate.localities() {
        available_by_province
            .entry(locality.province_id().as_str().to_owned())
            .or_insert_with(std::collections::HashSet::new)
            .insert(locality.id().as_str().to_owned());
    }
    CatalogState::try_new(
        Some(candidate.manifest().snapshot_id.clone()),
        vec![accepted_for(candidate, true)],
        LocalityInventory {
            available_by_province,
            retired_ids: Default::default(),
        },
    )
    .unwrap()
}

#[test]
fn acceptance_valid_empty_initial_catalog() {
    assert!(PersistedCatalog::try_new(None, vec![]).is_ok());
}

#[test]
fn acceptance_persisted_locality_and_catalog_invariants_are_rejected() {
    let available = locality("001", "02", "Active", true);
    let retired = locality("001", "02", "Retired", false);
    assert_eq!(
        PersistedLocality::try_new(available.clone(), "old", Some("retired".into()), None),
        Err(PersistedStateError::AvailableWithRetirementMetadata)
    );
    assert_eq!(
        PersistedLocality::try_new(retired.clone(), "old", None, None),
        Err(PersistedStateError::UnavailableWithoutRetirementMetadata)
    );
    assert_eq!(
        PersistedLocality::try_new(available.clone(), " ", None, None),
        Err(PersistedStateError::BlankSnapshotIdentity)
    );
    assert_eq!(
        PersistedLocality::try_new(retired.clone(), "old", Some(" ".into()), None),
        Err(PersistedStateError::BlankSnapshotIdentity)
    );
    let first = PersistedLocality::active(available.clone(), "old");
    let duplicate = PersistedLocality::active(available, "old");
    assert_eq!(
        PersistedCatalog::try_new(None, vec![first.clone()]),
        Err(PersistedStateError::MissingActiveSnapshot)
    );
    assert_eq!(
        PersistedCatalog::try_new(Some(snapshot("old", "old-localities", false)), vec![]),
        Err(PersistedStateError::InactiveActiveSnapshot)
    );
    assert_eq!(
        PersistedCatalog::try_new(Some(snapshot(" ", "old-localities", true)), vec![]),
        Err(PersistedStateError::BlankSnapshotIdentity)
    );
    assert_eq!(
        PersistedCatalog::try_new(
            Some(snapshot("old", "old-localities", true)),
            vec![first, duplicate]
        ),
        Err(PersistedStateError::DuplicateLocalityId("001".into()))
    );
}

#[test]
fn acceptance_mixed_operations_have_exact_payloads_and_counters() {
    let persisted = state(vec![
        PersistedLocality::active(locality("001", "02", "same", true), "old"),
        PersistedLocality::active(locality("002", "02", "old", true), "old"),
        PersistedLocality::try_new(
            locality("003", "02", "gone", true),
            "old",
            None,
            Some("official-source".into()),
        )
        .unwrap(),
        PersistedLocality::try_new(
            locality("004", "02", "historic", false),
            "retired-last",
            Some("retired-at".into()),
            Some("historic-source".into()),
        )
        .unwrap(),
    ]);
    let candidate = candidate(
        "new",
        vec![
            locality("001", "02", "same", true),
            locality("002", "02", "changed", true),
            locality("004", "02", "candidate cannot overwrite", true),
            locality("005", "02", "new", true),
        ],
    );
    let candidate_before = candidate.clone();
    let persisted_before = persisted.clone();
    let plan = plan_lifecycle(&candidate, &persisted, &eligible()).unwrap();
    assert_eq!(plan.snapshot_id(), "new");
    assert_eq!(
        plan.counters(),
        &LifecycleCounters {
            candidate_count: 4,
            inserted: 1,
            updated: 1,
            unchanged: 1,
            observed_retired: 1,
            retired: 1,
            reactivated: 0
        }
    );
    assert_eq!(
        plan.operations()
            .iter()
            .map(|operation| operation.locality().locality().id().as_str())
            .collect::<Vec<_>>(),
        vec!["001", "002", "003", "004", "005"]
    );
    let retired = plan
        .operations()
        .iter()
        .find_map(|operation| match operation {
            LifecycleOperation::Retired { locality } => Some(locality),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        (
            retired.locality().name(),
            retired.last_seen_snapshot_id(),
            retired.retired_in_snapshot_id()
        ),
        ("gone", "old", Some("new"))
    );
    assert_eq!(
        (
            retired.locality().is_available(),
            retired.source(),
            retired.last_seen_snapshot_id(),
            retired.retired_in_snapshot_id()
        ),
        (false, Some("official-source"), "old", Some("new"))
    );
    let inserted = plan
        .operations()
        .iter()
        .find_map(|operation| match operation {
            LifecycleOperation::Inserted { locality } => Some(locality),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        (
            inserted.locality().is_available(),
            inserted.locality().name(),
            inserted.last_seen_snapshot_id(),
            inserted.retired_in_snapshot_id(),
            inserted.source()
        ),
        (true, "new", "new", None, None)
    );
    let updated = plan
        .operations()
        .iter()
        .find_map(|operation| match operation {
            LifecycleOperation::Updated { locality } => Some(locality),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        (
            updated.locality().is_available(),
            updated.locality().name(),
            updated.last_seen_snapshot_id(),
            updated.retired_in_snapshot_id()
        ),
        (true, "changed", "new", None)
    );
    let unchanged = plan
        .operations()
        .iter()
        .find_map(|operation| match operation {
            LifecycleOperation::Unchanged { locality } => Some(locality),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        (
            unchanged.locality().is_available(),
            unchanged.locality().name(),
            unchanged.last_seen_snapshot_id(),
            unchanged.retired_in_snapshot_id()
        ),
        (true, "same", "new", None)
    );
    let observed = plan
        .operations()
        .iter()
        .find_map(|operation| match operation {
            LifecycleOperation::ObservedRetired { locality } => Some(locality),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        (
            observed.locality().name(),
            observed.locality().is_available(),
            observed.last_seen_snapshot_id(),
            observed.retired_in_snapshot_id(),
            observed.source()
        ),
        (
            "historic",
            false,
            "new",
            Some("retired-at"),
            Some("historic-source")
        )
    );
    assert_eq!(candidate, candidate_before);
    assert_eq!(persisted, persisted_before);
}

#[test]
fn acceptance_independent_description_changes_and_last_seen_change_are_classified() {
    let persisted = state(vec![
        PersistedLocality::active(locality("001", "02", "name", true), "old"),
        PersistedLocality::active(locality("002", "02", "name", true), "old"),
    ]);
    let candidate = candidate(
        "new",
        vec![
            locality("001", "02", "name", true),
            locality("002", "02", "changed", true),
        ],
    );
    let plan = plan_lifecycle(&candidate, &persisted, &eligible()).unwrap();
    assert!(
        matches!(plan.operations()[0], LifecycleOperation::Unchanged { ref locality } if locality.last_seen_snapshot_id() == "new")
    );
    assert!(
        matches!(plan.operations()[1], LifecycleOperation::Updated { ref locality } if locality.locality().name() == "changed" && locality.last_seen_snapshot_id() == "new")
    );
}

#[test]
fn acceptance_name_department_id_department_name_and_category_changes_are_independent() {
    let cases = [
        (
            "name",
            locality_with_details(
                "001",
                "02",
                "new-name",
                Some("d1"),
                Some("Department"),
                "localidad",
            ),
        ),
        (
            "department_id",
            locality_with_details(
                "001",
                "02",
                "same",
                Some("d2"),
                Some("Department"),
                "localidad",
            ),
        ),
        (
            "department_name",
            locality_with_details(
                "001",
                "02",
                "same",
                Some("d1"),
                Some("Renamed"),
                "localidad",
            ),
        ),
        (
            "category",
            locality_with_details(
                "001",
                "02",
                "same",
                Some("d1"),
                Some("Department"),
                "paraje",
            ),
        ),
    ];
    for (label, changed) in cases {
        let persisted_locality = locality_with_details(
            "001",
            "02",
            "same",
            Some("d1"),
            Some("Department"),
            "localidad",
        );
        let persisted = state(vec![PersistedLocality::active(persisted_locality, "old")]);
        let plan =
            plan_lifecycle(&candidate("new", vec![changed]), &persisted, &eligible()).unwrap();
        assert!(
            matches!(plan.operations()[0], LifecycleOperation::Updated { .. }),
            "{label} change was not UPDATED"
        );
    }
}

#[test]
fn acceptance_retired_source_and_descriptions_are_preserved() {
    let retired = PersistedLocality::try_new(
        locality("004", "02", "historic", false),
        "retired-last",
        Some("retired-at".into()),
        Some("official-source".into()),
    )
    .unwrap();
    let plan = plan_lifecycle(
        &candidate("new", vec![locality("004", "02", "candidate", true)]),
        &state(vec![retired]),
        &eligible(),
    )
    .unwrap();
    let observed = plan.operations()[0].locality();
    assert_eq!(
        (
            observed.locality().name(),
            observed.source(),
            observed.retired_in_snapshot_id()
        ),
        ("historic", Some("official-source"), Some("retired-at"))
    );
}

#[test]
fn acceptance_absent_retired_identity_is_untouched_with_nonempty_candidate() {
    let retired = PersistedLocality::retired(
        locality("004", "02", "historic", false),
        "old",
        "retired-at",
    );
    let plan = plan_lifecycle(
        &candidate("new", vec![locality("005", "02", "new", true)]),
        &state(vec![retired]),
        &eligible(),
    )
    .unwrap();
    assert_eq!(plan.counters().observed_retired, 0);
    assert_eq!(plan.counters().retired, 0);
    assert!(
        plan.operations()
            .iter()
            .all(|operation| operation.locality().locality().id().as_str() == "005")
    );
}

#[test]
fn acceptance_active_and_retired_reassignment_returns_all_structured_conflicts() {
    let persisted = state(vec![
        PersistedLocality::active(locality("010", "02", "active", true), "old"),
        PersistedLocality::retired(locality("002", "02", "retired", false), "old", "retired-at"),
    ]);
    let candidate = candidate(
        "new",
        vec![
            locality("010", "06", "active", true),
            locality("002", "14", "retired", true),
        ],
    );
    let error = plan_lifecycle(&candidate, &persisted, &eligible()).unwrap_err();
    assert_eq!(error.to_string(), "LOCALITY_PROVINCE_REASSIGNMENT");
    assert!(
        matches!(error, LifecyclePlanningError::LocalityProvinceReassignment { ref conflicts } if conflicts == &vec![
            ProvinceReassignmentConflict { locality_id: "002".into(), persisted_province_id: "02".into(), candidate_province_id: "14".into(), persisted_available: false },
            ProvinceReassignmentConflict { locality_id: "010".into(), persisted_province_id: "02".into(), candidate_province_id: "06".into(), persisted_available: true },
        ])
    );
}

#[test]
fn acceptance_reassignment_rejects_without_partial_plan_and_preserves_inputs() {
    let persisted = state(vec![PersistedLocality::active(
        locality("001", "02", "old", true),
        "old",
    )]);
    let candidate = candidate("new", vec![locality("001", "06", "new", true)]);
    let candidate_before = candidate.clone();
    let persisted_before = persisted.clone();
    assert!(plan_lifecycle(&candidate, &persisted, &eligible()).is_err());
    assert_eq!(candidate, candidate_before);
    assert_eq!(persisted, persisted_before);
}

#[test]
fn acceptance_reversed_input_order_produces_identical_read_only_plan() {
    let candidate_a = candidate(
        "new",
        vec![
            locality("002", "02", "b", true),
            locality("001", "02", "a", true),
        ],
    );
    let candidate_b = candidate(
        "new",
        vec![
            locality("001", "02", "a", true),
            locality("002", "02", "b", true),
        ],
    );
    let persisted_a = state(vec![
        PersistedLocality::active(locality("002", "02", "b", true), "old"),
        PersistedLocality::active(locality("001", "02", "a", true), "old"),
    ]);
    let persisted_b = state(vec![
        PersistedLocality::active(locality("001", "02", "a", true), "old"),
        PersistedLocality::active(locality("002", "02", "b", true), "old"),
    ]);
    assert_eq!(
        plan_lifecycle(&candidate_a, &persisted_a, &eligible()).unwrap(),
        plan_lifecycle(&candidate_b, &persisted_b, &eligible()).unwrap()
    );
}

#[test]
fn acceptance_exact_active_noop_is_bound_and_has_zero_counters() {
    let candidate = candidate("active", vec![locality("001", "02", "same", true)]);
    let state = catalog_state_for(&candidate);
    let authorization = authorization_for(&candidate);
    let decision = decide(&candidate, &authorization, &state).unwrap();
    assert_eq!(decision, AdmissionDecision::NoOp);
    let active = accepted_for(&candidate, true);
    let persisted = PersistedCatalog::new(
        Some(active),
        vec![PersistedLocality::active(
            locality("001", "02", "same", true),
            "active",
        )],
    );
    let candidate_before = candidate.clone();
    let persisted_before = persisted.clone();
    let plan = plan_lifecycle(&candidate, &persisted, &decision).unwrap();
    assert_eq!(plan.snapshot_id(), "active");
    assert!(plan.operations().is_empty());
    assert_eq!(plan.counters(), &LifecycleCounters::default());
    assert_eq!(candidate, candidate_before);
    assert_eq!(persisted, persisted_before);
}

#[test]
fn acceptance_real_approved_baseline_produces_4028_insertions() {
    let candidate = crate::georef_validation::validate_candidate(
        parse_manifest(include_bytes!("../data/georef/manifest.json")).unwrap(),
        include_bytes!("../data/georef/provinces.json"),
        include_bytes!("../data/georef/localities.json"),
    )
    .unwrap();
    let plan = plan_lifecycle(
        &candidate,
        &PersistedCatalog::try_new(None, vec![]).unwrap(),
        &eligible(),
    )
    .unwrap();
    assert_eq!(plan.counters().candidate_count, 4028);
    assert_eq!(plan.counters().inserted, 4028);
    assert_eq!(plan.operations().len(), 4028);
    assert!(plan
        .operations()
        .iter()
        .all(|operation| matches!(operation, LifecycleOperation::Inserted { locality } if locality.locality().is_available() && locality.last_seen_snapshot_id() == candidate.manifest().snapshot_id && locality.retired_in_snapshot_id().is_none())));
    assert_eq!(
        plan.counters().updated
            + plan.counters().unchanged
            + plan.counters().observed_retired
            + plan.counters().retired
            + plan.counters().reactivated,
        0
    );
}

#[test]
fn acceptance_duplicate_candidate_without_persisted_match_preserves_multiplicity() {
    let candidate = duplicate_candidate(vec![
        locality("002", "02", "new", true),
        locality("002", "02", "new", true),
    ]);
    let plan = plan_lifecycle(
        &candidate,
        &PersistedCatalog::new(Some(snapshot("old", "old", true)), vec![]),
        &eligible(),
    )
    .unwrap();
    assert_eq!(plan.operations().len(), 2);
    assert_eq!(plan.counters().candidate_count, 2);
    assert_eq!(plan.counters().inserted, 2);
    assert_eq!(
        plan.operations()
            .iter()
            .map(|operation| operation.locality_id().as_str())
            .collect::<Vec<_>>(),
        vec!["002", "002"]
    );
}

#[test]
fn acceptance_duplicate_candidate_matching_persisted_state_preserves_operation_multiplicity() {
    let candidate = duplicate_candidate(vec![
        locality("002", "02", "same", true),
        locality("002", "02", "same", true),
    ]);
    let persisted = state(vec![PersistedLocality::active(
        locality("002", "02", "same", true),
        "old",
    )]);
    let plan = plan_lifecycle(&candidate, &persisted, &eligible()).unwrap();
    assert_eq!(plan.operations().len(), 2);
    assert_eq!(plan.counters().candidate_count, 2);
    assert_eq!(plan.counters().unchanged, 2);
    assert!(
        plan.operations()
            .iter()
            .all(|operation| matches!(operation, LifecycleOperation::Unchanged { .. }))
    );
}

#[test]
fn acceptance_duplicate_candidate_reassignment_preserves_conflict_multiplicity_and_order() {
    let candidate = duplicate_candidate(vec![
        locality("002", "14", "same", true),
        locality("002", "14", "same", true),
    ]);
    let persisted = state(vec![PersistedLocality::active(
        locality("002", "02", "same", true),
        "old",
    )]);
    let error = plan_lifecycle(&candidate, &persisted, &eligible()).unwrap_err();
    assert!(
        matches!(error, LifecyclePlanningError::LocalityProvinceReassignment { ref conflicts } if conflicts.len() == 2 && conflicts.iter().all(|conflict| conflict.locality_id == "002" && conflict.persisted_province_id == "02" && conflict.candidate_province_id == "14"))
    );
}

#[test]
fn acceptance_duplicate_candidate_preserves_mixed_operations_and_persisted_retirement() {
    let candidate = duplicate_candidate(vec![
        locality("002", "02", "same", true),
        locality("002", "02", "same", true),
    ]);
    let persisted = state(vec![
        PersistedLocality::active(locality("002", "02", "same", true), "old"),
        PersistedLocality::active(locality("001", "02", "retire", true), "old"),
    ]);
    let plan = plan_lifecycle(&candidate, &persisted, &eligible()).unwrap();
    assert_eq!(plan.operations().len(), 3);
    assert_eq!(plan.counters().candidate_count, 2);
    assert_eq!(plan.counters().unchanged, 2);
    assert_eq!(plan.counters().retired, 1);
    assert_eq!(
        plan.operations()
            .iter()
            .map(|operation| operation.locality_id().as_str())
            .collect::<Vec<_>>(),
        vec!["001", "002", "002"]
    );
}

fn benchmark_candidate(size: usize) -> ValidatedCandidate {
    let localities = (0..size)
        .map(|index| {
            let id = format!("{index:08}");
            let province = APPROVED_PROVINCE_IDS[index % APPROVED_PROVINCE_IDS.len()];
            locality(
                &id,
                province,
                if index % 3 == 0 { "changed" } else { "same" },
                true,
            )
        })
        .collect();
    candidate(&format!("benchmark-{size}"), localities)
}

fn benchmark_persisted(size: usize) -> PersistedCatalog {
    let mut rows = (0..(size / 2))
        .map(|index| {
            let id = format!("{index:08}");
            let province = APPROVED_PROVINCE_IDS[index % APPROVED_PROVINCE_IDS.len()];
            PersistedLocality::active(locality(&id, province, "same", true), "old")
        })
        .collect::<Vec<_>>();
    rows.extend((0..100).map(|offset| {
        let index = size + offset;
        let id = format!("{index:08}");
        let province = APPROVED_PROVINCE_IDS[index % APPROVED_PROVINCE_IDS.len()];
        PersistedLocality::active(locality(&id, province, "retired", true), "old")
    }));
    state(rows)
}

#[test]
#[ignore = "T-002.1 benchmark; run explicitly with BENCHMARK_OUTPUT_FILE"]
fn benchmark_original_lifecycle_planner() {
    let output = std::env::var("BENCHMARK_OUTPUT_FILE").expect("BENCHMARK_OUTPUT_FILE is required");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(output)
        .unwrap();
    use std::io::Write;
    for size in [500usize, 1000, 2000, 4028, 8000] {
        let candidate = benchmark_candidate(size);
        for (label, persisted) in [
            ("empty", PersistedCatalog::try_new(None, vec![]).unwrap()),
            ("populated", benchmark_persisted(size)),
        ] {
            for _ in 0..3 {
                std::hint::black_box(plan_lifecycle(&candidate, &persisted, &eligible()).unwrap());
            }
            for iteration in 0..10 {
                let start = std::time::Instant::now();
                let plan = std::hint::black_box(
                    plan_lifecycle(&candidate, &persisted, &eligible()).unwrap(),
                );
                let elapsed_us = start.elapsed().as_micros();
                writeln!(
                    file,
                    "{label}\t{size}\t{iteration}\t{elapsed_us}\t{}",
                    plan.operations().len()
                )
                .unwrap();
            }
        }
    }
}
