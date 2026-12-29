use crate::geographic::{GeographicLocality, LocalityId};
use crate::georef_admission::{AcceptedSnapshot, AdmissionDecision};
use crate::georef_validation::ValidatedCandidate;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedLocality {
    locality: GeographicLocality,
    last_seen_snapshot_id: String,
    retired_in_snapshot_id: Option<String>,
    source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PersistedStateError {
    #[error("available locality cannot have retirement metadata")]
    AvailableWithRetirementMetadata,
    #[error("unavailable locality requires retirement metadata")]
    UnavailableWithoutRetirementMetadata,
    #[error("required snapshot identity must be nonblank")]
    BlankSnapshotIdentity,
    #[error("persisted locality identity is duplicated: {0}")]
    DuplicateLocalityId(String),
    #[error("persisted province identity is duplicated: {0}")]
    DuplicateProvinceId(String),
    #[error("persisted row references an unknown snapshot: {0}")]
    UnknownSnapshotReference(String),
    #[error("persisted locality references an unknown province: {0}")]
    UnknownProvinceReference(String),
    #[error("persisted localities require an active snapshot")]
    MissingActiveSnapshot,
    #[error("active snapshot metadata must be marked active")]
    InactiveActiveSnapshot,
    #[error("catalog and persisted active snapshot projections disagree")]
    CatalogProjectionMismatch,
}

impl PersistedLocality {
    pub fn try_new(
        locality: GeographicLocality,
        last_seen_snapshot_id: impl Into<String>,
        retired_in_snapshot_id: Option<String>,
        source: Option<String>,
    ) -> Result<Self, PersistedStateError> {
        let last_seen_snapshot_id = last_seen_snapshot_id.into();
        if last_seen_snapshot_id.trim().is_empty()
            || retired_in_snapshot_id
                .as_deref()
                .is_some_and(|identity| identity.trim().is_empty())
        {
            return Err(PersistedStateError::BlankSnapshotIdentity);
        }
        if locality.is_available() && retired_in_snapshot_id.is_some() {
            return Err(PersistedStateError::AvailableWithRetirementMetadata);
        }
        if !locality.is_available() && retired_in_snapshot_id.is_none() {
            return Err(PersistedStateError::UnavailableWithoutRetirementMetadata);
        }
        Ok(Self {
            locality,
            last_seen_snapshot_id,
            retired_in_snapshot_id,
            source,
        })
    }

    pub fn active(locality: GeographicLocality, last_seen_snapshot_id: impl Into<String>) -> Self {
        Self::try_new(locality, last_seen_snapshot_id, None, None).expect("valid active fixture")
    }
    pub fn retired(
        locality: GeographicLocality,
        last_seen_snapshot_id: impl Into<String>,
        retired_in_snapshot_id: impl Into<String>,
    ) -> Self {
        Self::try_new(
            locality,
            last_seen_snapshot_id,
            Some(retired_in_snapshot_id.into()),
            None,
        )
        .expect("valid retired fixture")
    }
    pub fn locality(&self) -> &GeographicLocality {
        &self.locality
    }
    pub fn last_seen_snapshot_id(&self) -> &str {
        &self.last_seen_snapshot_id
    }
    pub fn retired_in_snapshot_id(&self) -> Option<&str> {
        self.retired_in_snapshot_id.as_deref()
    }
    pub fn source(&self) -> Option<&str> {
        self.source.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedCatalog {
    active_snapshot: Option<AcceptedSnapshot>,
    provinces: Vec<PersistedProvince>,
    localities: Vec<PersistedLocality>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedProvince {
    id: String,
    name: String,
    source: String,
    observation_snapshot_id: String,
}

impl PersistedProvince {
    pub fn try_new(
        id: impl Into<String>,
        name: impl Into<String>,
        source: impl Into<String>,
        observation_snapshot_id: impl Into<String>,
    ) -> Result<Self, PersistedStateError> {
        let province = Self {
            id: id.into(),
            name: name.into(),
            source: source.into(),
            observation_snapshot_id: observation_snapshot_id.into(),
        };
        if province.id.trim().is_empty()
            || province.name.trim().is_empty()
            || province.source.trim().is_empty()
            || province.observation_snapshot_id.trim().is_empty()
        {
            return Err(PersistedStateError::BlankSnapshotIdentity);
        }
        Ok(province)
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn observation_snapshot_id(&self) -> &str {
        &self.observation_snapshot_id
    }
}

impl PersistedCatalog {
    pub fn try_new(
        active_snapshot: Option<AcceptedSnapshot>,
        localities: Vec<PersistedLocality>,
    ) -> Result<Self, PersistedStateError> {
        Self::try_new_with_provinces(active_snapshot, Vec::new(), localities)
    }
    pub fn try_new_with_provinces(
        active_snapshot: Option<AcceptedSnapshot>,
        provinces: Vec<PersistedProvince>,
        localities: Vec<PersistedLocality>,
    ) -> Result<Self, PersistedStateError> {
        if (!localities.is_empty() || !provinces.is_empty()) && active_snapshot.is_none() {
            return Err(PersistedStateError::MissingActiveSnapshot);
        }
        if let Some(snapshot) = &active_snapshot {
            if !snapshot.active {
                return Err(PersistedStateError::InactiveActiveSnapshot);
            }
            if snapshot.snapshot_id.trim().is_empty()
                || snapshot.provinces_sha256.trim().is_empty()
                || snapshot.localities_sha256.trim().is_empty()
            {
                return Err(PersistedStateError::BlankSnapshotIdentity);
            }
        }
        let mut province_ids = std::collections::BTreeSet::new();
        for province in &provinces {
            if !province_ids.insert(province.id.as_str()) {
                return Err(PersistedStateError::DuplicateProvinceId(
                    province.id.clone(),
                ));
            }
        }
        if let Some(active) = &active_snapshot {
            for province in &provinces {
                if province.observation_snapshot_id != active.snapshot_id {
                    return Err(PersistedStateError::UnknownSnapshotReference(
                        province.observation_snapshot_id.clone(),
                    ));
                }
            }
        }
        let mut ids = std::collections::BTreeSet::new();
        for locality in &localities {
            if !province_ids.is_empty()
                && !province_ids.contains(locality.locality().province_id().as_str())
            {
                return Err(PersistedStateError::UnknownProvinceReference(
                    locality.locality().province_id().as_str().to_owned(),
                ));
            }
            if !ids.insert(locality.locality().id().as_str()) {
                return Err(PersistedStateError::DuplicateLocalityId(
                    locality.locality().id().as_str().to_owned(),
                ));
            }
        }
        Ok(Self {
            active_snapshot,
            provinces,
            localities,
        })
    }
    pub fn new(
        active_snapshot: Option<AcceptedSnapshot>,
        localities: Vec<PersistedLocality>,
    ) -> Self {
        Self::try_new(active_snapshot, localities).expect("valid persisted catalog fixture")
    }
    pub fn active_snapshot(&self) -> Option<&AcceptedSnapshot> {
        self.active_snapshot.as_ref()
    }
    pub fn provinces(&self) -> &[PersistedProvince] {
        &self.provinces
    }
    pub fn localities(&self) -> &[PersistedLocality] {
        &self.localities
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleLocality {
    locality: GeographicLocality,
    last_seen_snapshot_id: String,
    retired_in_snapshot_id: Option<String>,
    source: Option<String>,
}
impl LifecycleLocality {
    pub fn locality(&self) -> &GeographicLocality {
        &self.locality
    }
    pub fn last_seen_snapshot_id(&self) -> &str {
        &self.last_seen_snapshot_id
    }
    pub fn retired_in_snapshot_id(&self) -> Option<&str> {
        self.retired_in_snapshot_id.as_deref()
    }
    pub fn source(&self) -> Option<&str> {
        self.source.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LifecycleOperation {
    Inserted { locality: LifecycleLocality },
    Updated { locality: LifecycleLocality },
    Unchanged { locality: LifecycleLocality },
    Retired { locality: LifecycleLocality },
    ObservedRetired { locality: LifecycleLocality },
}
impl LifecycleOperation {
    fn locality_id(&self) -> &LocalityId {
        self.locality().locality.id()
    }
    pub fn locality(&self) -> &LifecycleLocality {
        match self {
            Self::Inserted { locality }
            | Self::Updated { locality }
            | Self::Unchanged { locality }
            | Self::Retired { locality }
            | Self::ObservedRetired { locality } => locality,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LifecycleCounters {
    pub candidate_count: usize,
    pub inserted: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub observed_retired: usize,
    pub retired: usize,
    pub reactivated: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecyclePlan {
    snapshot_id: String,
    operations: Vec<LifecycleOperation>,
    counters: LifecycleCounters,
}
impl LifecyclePlan {
    pub fn snapshot_id(&self) -> &str {
        &self.snapshot_id
    }
    pub fn operations(&self) -> &[LifecycleOperation] {
        &self.operations
    }
    pub fn counters(&self) -> &LifecycleCounters {
        &self.counters
    }
}

/// Projects the geographic state that the accepted lifecycle plan would leave
/// after admission. This is a representation helper; it does not decide or
/// alter lifecycle policy.
pub fn expected_inventory_after_plan(
    plan: &LifecyclePlan,
    persisted: &PersistedCatalog,
) -> crate::georef_admission::LocalityInventory {
    if plan.operations().is_empty() {
        let mut inventory = crate::georef_admission::LocalityInventory::default();
        for stored in persisted.localities() {
            let locality = stored.locality();
            let id = locality.id().as_str().to_owned();
            if locality.is_available() {
                inventory
                    .available_by_province
                    .entry(locality.province_id().as_str().to_owned())
                    .or_default()
                    .insert(id);
            } else {
                inventory.retired_ids.insert(id);
            }
        }
        return inventory;
    }
    let mut inventory = crate::georef_admission::LocalityInventory::default();
    let planned_ids = plan
        .operations
        .iter()
        .map(|operation| operation.locality().locality.id().as_str())
        .collect::<std::collections::BTreeSet<_>>();
    for operation in &plan.operations {
        let locality = operation.locality();
        let id = locality.locality.id().as_str().to_owned();
        if locality.retired_in_snapshot_id.is_some() || !locality.locality.is_available() {
            inventory.retired_ids.insert(id);
        } else {
            inventory
                .available_by_province
                .entry(locality.locality.province_id().as_str().to_owned())
                .or_default()
                .insert(id);
        }
    }
    for stored in &persisted.localities {
        if !planned_ids.contains(stored.locality().id().as_str()) {
            inventory
                .retired_ids
                .insert(stored.locality().id().as_str().to_owned());
        }
    }
    inventory
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvinceReassignmentConflict {
    pub locality_id: String,
    pub persisted_province_id: String,
    pub candidate_province_id: String,
    pub persisted_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LifecyclePlanningError {
    #[error("LOCALITY_PROVINCE_REASSIGNMENT")]
    LocalityProvinceReassignment {
        conflicts: Vec<ProvinceReassignmentConflict>,
    },
}

pub fn plan_lifecycle(
    candidate: &ValidatedCandidate,
    persisted: &PersistedCatalog,
    admission: &AdmissionDecision,
) -> Result<LifecyclePlan, LifecyclePlanningError> {
    let manifest = candidate.manifest();
    if matches!(admission, AdmissionDecision::NoOp) {
        return Ok(empty_plan(manifest.snapshot_id.clone()));
    }
    let persisted_by_id = persisted
        .localities()
        .iter()
        .map(|stored| (stored.locality().id().as_str(), stored))
        .collect::<std::collections::BTreeMap<&str, &PersistedLocality>>();
    let candidate_ids = candidate
        .localities()
        .iter()
        .map(|locality| locality.id().as_str())
        .collect::<std::collections::BTreeSet<&str>>();
    let mut conflicts = candidate
        .localities()
        .iter()
        .filter_map(|candidate_locality| {
            persisted_by_id
                .get(candidate_locality.id().as_str())
                .copied()
                .and_then(|stored| {
                    (stored.locality().province_id() != candidate_locality.province_id()).then(
                        || ProvinceReassignmentConflict {
                            locality_id: candidate_locality.id().as_str().to_owned(),
                            persisted_province_id: stored
                                .locality()
                                .province_id()
                                .as_str()
                                .to_owned(),
                            candidate_province_id: candidate_locality
                                .province_id()
                                .as_str()
                                .to_owned(),
                            persisted_available: stored.locality().is_available(),
                        },
                    )
                })
        })
        .collect::<Vec<_>>();
    if !conflicts.is_empty() {
        conflicts.sort_by(|left, right| left.locality_id.cmp(&right.locality_id));
        return Err(LifecyclePlanningError::LocalityProvinceReassignment { conflicts });
    }
    let mut operations = Vec::new();
    for locality in candidate.localities() {
        match persisted_by_id.get(locality.id().as_str()).copied() {
            None => operations.push(LifecycleOperation::Inserted {
                locality: candidate_record(locality, manifest.snapshot_id.clone()),
            }),
            Some(stored) if stored.retired_in_snapshot_id().is_some() => {
                operations.push(LifecycleOperation::ObservedRetired {
                    locality: observed_retired_record(stored, manifest.snapshot_id.clone()),
                })
            }
            Some(stored) if descriptive_fields_equal(stored.locality(), locality) => operations
                .push(LifecycleOperation::Unchanged {
                    locality: candidate_record(locality, manifest.snapshot_id.clone()),
                }),
            Some(_) => operations.push(LifecycleOperation::Updated {
                locality: candidate_record(locality, manifest.snapshot_id.clone()),
            }),
        }
    }
    for stored in persisted.localities().iter().filter(|stored| {
        stored.retired_in_snapshot_id().is_none()
            && !candidate_ids.contains(stored.locality().id().as_str())
    }) {
        operations.push(LifecycleOperation::Retired {
            locality: retired_record(stored, manifest.snapshot_id.clone()),
        });
    }
    operations.sort_by(|left, right| {
        left.locality_id()
            .as_str()
            .cmp(right.locality_id().as_str())
    });
    let mut counters = LifecycleCounters::default();
    for operation in &operations {
        match operation {
            LifecycleOperation::Inserted { .. } => counters.inserted += 1,
            LifecycleOperation::Updated { .. } => counters.updated += 1,
            LifecycleOperation::Unchanged { .. } => counters.unchanged += 1,
            LifecycleOperation::Retired { .. } => counters.retired += 1,
            LifecycleOperation::ObservedRetired { .. } => counters.observed_retired += 1,
        }
    }
    counters.candidate_count =
        counters.inserted + counters.updated + counters.unchanged + counters.observed_retired;
    Ok(LifecyclePlan {
        snapshot_id: manifest.snapshot_id.clone(),
        operations,
        counters,
    })
}

fn empty_plan(snapshot_id: String) -> LifecyclePlan {
    LifecyclePlan {
        snapshot_id,
        operations: Vec::new(),
        counters: LifecycleCounters::default(),
    }
}
fn candidate_record(locality: &GeographicLocality, snapshot_id: String) -> LifecycleLocality {
    LifecycleLocality {
        locality: locality.clone(),
        last_seen_snapshot_id: snapshot_id,
        retired_in_snapshot_id: None,
        source: None,
    }
}
fn retired_record(stored: &PersistedLocality, snapshot_id: String) -> LifecycleLocality {
    let locality = GeographicLocality::try_new(
        stored.locality().id().clone(),
        stored.locality().province_id().clone(),
        stored.locality().name(),
        stored.locality().department_id().map(str::to_owned),
        stored.locality().department_name().map(str::to_owned),
        stored.locality().category(),
        false,
    )
    .expect("validated persisted locality remains constructible");
    LifecycleLocality {
        locality,
        last_seen_snapshot_id: stored.last_seen_snapshot_id().to_owned(),
        retired_in_snapshot_id: Some(snapshot_id),
        source: stored.source.clone(),
    }
}
fn observed_retired_record(stored: &PersistedLocality, snapshot_id: String) -> LifecycleLocality {
    LifecycleLocality {
        locality: stored.locality().clone(),
        last_seen_snapshot_id: snapshot_id,
        retired_in_snapshot_id: stored.retired_in_snapshot_id.as_deref().map(str::to_owned),
        source: stored.source.clone(),
    }
}
fn descriptive_fields_equal(left: &GeographicLocality, right: &GeographicLocality) -> bool {
    left.name() == right.name()
        && left.department_id() == right.department_id()
        && left.department_name() == right.department_name()
        && left.category() == right.category()
}

#[cfg(test)]
mod inventory_projection_tests {
    use super::*;
    use crate::geographic::ProvinceId;
    use std::collections::{BTreeMap, HashSet};

    fn locality(id: &str, province: &str, available: bool) -> GeographicLocality {
        GeographicLocality::try_new(
            LocalityId::try_new(id).unwrap(),
            ProvinceId::try_new(province).unwrap(),
            format!("Locality {id}"),
            None,
            None,
            "localidad",
            available,
        )
        .unwrap()
    }

    fn catalog(localities: Vec<PersistedLocality>) -> PersistedCatalog {
        PersistedCatalog::new(
            Some(AcceptedSnapshot {
                snapshot_id: "snapshot-1".into(),
                schema_version: 1,
                provinces_sha256: "p".into(),
                localities_sha256: "l".into(),
                active: true,
            }),
            localities,
        )
    }

    fn expected(
        available_by_province: &[(&str, &[&str])],
        retired_ids: &[&str],
    ) -> crate::georef_admission::LocalityInventory {
        crate::georef_admission::LocalityInventory {
            available_by_province: available_by_province
                .iter()
                .map(|(province, ids)| {
                    (
                        (*province).into(),
                        ids.iter().map(|id| (*id).into()).collect::<HashSet<_>>(),
                    )
                })
                .collect::<BTreeMap<_, _>>(),
            retired_ids: retired_ids.iter().map(|id| (*id).into()).collect(),
        }
    }

    fn empty_plan() -> LifecyclePlan {
        super::empty_plan("snapshot-1".into())
    }

    #[test]
    fn empty_plan_preserves_available_localities_by_province() {
        let persisted = catalog(vec![
            PersistedLocality::active(locality("a", "01", true), "snapshot-1"),
            PersistedLocality::active(locality("b", "02", true), "snapshot-1"),
        ]);
        assert_eq!(
            expected_inventory_after_plan(&empty_plan(), &persisted),
            expected(&[("01", &["a"]), ("02", &["b"])], &[])
        );
    }

    #[test]
    fn empty_plan_preserves_retired_localities() {
        let persisted = catalog(vec![PersistedLocality::retired(
            locality("r", "01", false),
            "snapshot-1",
            "snapshot-1",
        )]);
        assert_eq!(
            expected_inventory_after_plan(&empty_plan(), &persisted),
            expected(&[], &["r"])
        );
    }

    #[test]
    fn empty_plan_preserves_mixed_inventory_exactly() {
        let persisted = catalog(vec![
            PersistedLocality::active(locality("a", "01", true), "snapshot-1"),
            PersistedLocality::retired(locality("r", "02", false), "snapshot-1", "snapshot-1"),
        ]);
        assert_eq!(
            expected_inventory_after_plan(&empty_plan(), &persisted),
            expected(&[("01", &["a"])], &["r"])
        );
    }

    #[test]
    fn empty_plan_with_empty_catalog_has_empty_inventory() {
        let persisted = PersistedCatalog::new(None, vec![]);
        assert_eq!(
            expected_inventory_after_plan(&empty_plan(), &persisted),
            expected(&[], &[])
        );
    }

    #[test]
    fn non_empty_plan_retains_existing_projection_semantics() {
        let persisted = catalog(vec![PersistedLocality::active(
            locality("old", "01", true),
            "snapshot-1",
        )]);
        let inserted = LifecycleLocality {
            locality: locality("new", "02", true),
            last_seen_snapshot_id: "snapshot-2".into(),
            retired_in_snapshot_id: None,
            source: None,
        };
        let plan = LifecyclePlan {
            snapshot_id: "snapshot-2".into(),
            operations: vec![LifecycleOperation::Inserted { locality: inserted }],
            counters: LifecycleCounters::default(),
        };
        assert_eq!(
            expected_inventory_after_plan(&plan, &persisted),
            expected(&[("02", &["new"])], &["old"])
        );
    }
}

#[cfg(test)]
#[path = "georef_lifecycle_acceptance.rs"]
mod acceptance;
