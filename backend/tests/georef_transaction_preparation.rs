//! T-007.2 deterministic preparation inventory.
//!
//! This is traceability evidence only. It does not implement admission,
//! lifecycle, persistence, locking, or timeout policy. The behavioral cases
//! remain blocked until the proposed production interface exists or deferred
//! to T-009 for PostgreSQL evidence.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreparationStatus {
    BlockedInterface,
    DeferredT009,
    BlockedInterfaceAndDeferredT009,
}

#[derive(Debug, Clone, Copy)]
struct PreparedCase {
    id: &'static str,
    status: PreparationStatus,
}

const CASES: &[PreparedCase] = &[
    PreparedCase {
        id: "T007-ACC-001",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-002",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-003",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-004",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-005",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-006",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-007",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-008",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-009",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-010",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-011",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-012",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-013",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-014",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-015",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-016",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-017",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-018",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-019",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-020",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-021",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-022",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-023",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-024",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-025",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-026",
        status: PreparationStatus::BlockedInterfaceAndDeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-027",
        status: PreparationStatus::BlockedInterfaceAndDeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-028",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-029",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-030",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-031",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-032",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-033",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-034",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-035",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-036",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-037",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-038",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-039",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-040",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-041",
        status: PreparationStatus::BlockedInterfaceAndDeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-042",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-043",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-044",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-045",
        status: PreparationStatus::BlockedInterfaceAndDeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-046",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-047",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-048",
        status: PreparationStatus::DeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-049",
        status: PreparationStatus::BlockedInterfaceAndDeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-050",
        status: PreparationStatus::BlockedInterfaceAndDeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-051",
        status: PreparationStatus::BlockedInterfaceAndDeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-052",
        status: PreparationStatus::BlockedInterface,
    },
    PreparedCase {
        id: "T007-ACC-053",
        status: PreparationStatus::BlockedInterfaceAndDeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-054",
        status: PreparationStatus::BlockedInterfaceAndDeferredT009,
    },
    PreparedCase {
        id: "T007-ACC-055",
        status: PreparationStatus::DeferredT009,
    },
];

#[test]
fn t007_matrix_contains_all_55_unique_cases_without_behavioral_red() {
    assert_eq!(CASES.len(), 55);
    for (index, case) in CASES.iter().enumerate() {
        assert_eq!(case.id, format!("T007-ACC-{:03}", index + 1));
        assert!(matches!(
            case.status,
            PreparationStatus::BlockedInterface
                | PreparationStatus::DeferredT009
                | PreparationStatus::BlockedInterfaceAndDeferredT009
        ));
    }
}
