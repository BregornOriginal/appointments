//! Test-only acceptance cases for candidate-independent validation.
use super::*;
use serde_json::{Value, json};

fn valid_rows() -> (Vec<Value>, Vec<Value>) {
    let provinces = APPROVED_PROVINCE_IDS
        .iter()
        .map(|id| json!({"id":id,"name":format!("Provincia {id}")}))
        .collect();
    let localities = vec![
        json!({"id":"0001","province_id":"14","name":"San José","department_id":null,"department_name":null,"category":"localidad"}),
        json!({"id":"0002","province_id":"14","name":"Peña","department_id":"D01","department_name":"Departamento","category":"localidad"}),
    ];
    (provinces, localities)
}
fn payload(p: &[Value], l: &[Value]) -> (Value, Vec<u8>, Vec<u8>) {
    let pb = serde_json::to_vec(p).unwrap();
    let lb = serde_json::to_vec(l).unwrap();
    (
        json!({"snapshot_id":"synthetic-acceptance","schema_version":1,"normalized_sha256":{"provinces_json":sha256_hex(&pb),"localities_json":sha256_hex(&lb)},"record_counts":{"provinces":p.len(),"localities":l.len()}}),
        pb,
        lb,
    )
}
fn parse(v: &Value) -> Result<ManifestDto, CandidateValidationError> {
    parse_manifest(&serde_json::to_vec(v).unwrap())
}
fn checked(p: &[Value], l: &[Value]) -> Result<ValidatedCandidate, CandidateValidationError> {
    let (m, pb, lb) = payload(p, l);
    validate_candidate(parse(&m).unwrap(), &pb, &lb)
}

#[test]
fn acceptance_structural_rejections_reach_exact_branches() {
    let (p, l) = valid_rows();
    assert!(checked(&p, &l).is_ok());
    assert_eq!(
        checked(&[], &l),
        Err(CandidateValidationError::EmptyProvinces)
    );
    assert_eq!(
        checked(&p, &[]),
        Err(CandidateValidationError::EmptyLocalities)
    );
    let mut dup = p.clone();
    dup.push(p[0].clone());
    assert_eq!(
        checked(&dup, &l),
        Err(CandidateValidationError::DuplicateProvince("02".into()))
    );
    let mut dup = l.clone();
    dup.push(l[0].clone());
    assert_eq!(
        checked(&p, &dup),
        Err(CandidateValidationError::DuplicateLocality("0001".into()))
    );
    let mut invalid = l.clone();
    invalid[0]["province_id"] = json!("99");
    assert_eq!(
        checked(&p, &invalid),
        Err(CandidateValidationError::UnknownProvinceReference(
            "99".into()
        ))
    );
    let mut missing = p.clone();
    missing.retain(|v| v["id"].as_str() != Some("06"));
    assert_eq!(
        checked(&missing, &l),
        Err(CandidateValidationError::JurisdictionSetMismatch)
    );
    let mut extra = p.clone();
    extra.push(json!({"id":"99","name":"Unexpected"}));
    assert_eq!(
        checked(&extra, &l),
        Err(CandidateValidationError::JurisdictionSetMismatch)
    );
    let mut replaced = missing;
    replaced.push(json!({"id":"99","name":"Unexpected"}));
    assert_eq!(
        checked(&replaced, &l),
        Err(CandidateValidationError::JurisdictionSetMismatch)
    );
    let candidate = checked(&p, &l).unwrap();
    assert_eq!(
        candidate
            .provinces()
            .iter()
            .map(|p| p.id().as_str())
            .collect::<HashSet<_>>(),
        APPROVED_PROVINCE_IDS.into_iter().collect::<HashSet<_>>()
    );
    assert_eq!(candidate.localities()[0].id().as_str(), "0001");
    assert_eq!(candidate.localities()[0].province_id().as_str(), "14");
    assert_eq!(candidate.localities()[0].name(), "San José");
    assert_eq!(candidate.localities()[1].id().as_str(), "0002");
    assert_eq!(candidate.localities()[1].name(), "Peña");
}

#[test]
fn acceptance_schema_and_blank_snapshot_id() {
    let (p, l) = valid_rows();
    let (m, pb, lb) = payload(&p, &l);
    for version in [0, 2] {
        let mut invalid = m.clone();
        invalid["schema_version"] = json!(version);
        assert_eq!(
            validate_candidate(parse(&invalid).unwrap(), &pb, &lb),
            Err(CandidateValidationError::UnsupportedSchemaVersion)
        );
    }
    for id in ["", " \t\n", "\u{2003}"] {
        let mut invalid = m.clone();
        invalid["snapshot_id"] = json!(id);
        assert_eq!(
            validate_candidate(parse(&invalid).unwrap(), &pb, &lb),
            Err(CandidateValidationError::BlankSnapshotId)
        );
    }
}

#[test]
fn acceptance_manifest_required_nested_and_optional_semantics() {
    let (p, l) = valid_rows();
    let (m, pb, lb) = payload(&p, &l);
    for field in [
        "snapshot_id",
        "schema_version",
        "normalized_sha256",
        "record_counts",
    ] {
        let mut absent = m.clone();
        absent.as_object_mut().unwrap().remove(field);
        assert!(matches!(
            parse(&absent),
            Err(CandidateValidationError::Manifest(_))
        ));
        let mut null = m.clone();
        null[field] = Value::Null;
        assert!(matches!(
            parse(&null),
            Err(CandidateValidationError::Manifest(_))
        ));
    }
    let mut raw = m.clone();
    raw["raw_sha256"] = json!({"provincias_json":"a".repeat(64),"localidades_json":"b".repeat(64)});
    for (parent, fields) in [
        (
            "normalized_sha256",
            vec!["provinces_json", "localities_json"],
        ),
        ("record_counts", vec!["provinces", "localities"]),
        ("raw_sha256", vec!["provincias_json", "localidades_json"]),
    ] {
        let base = if parent == "raw_sha256" { &raw } else { &m };
        for field in fields {
            let mut absent = base.clone();
            absent[parent].as_object_mut().unwrap().remove(field);
            assert!(matches!(
                parse(&absent),
                Err(CandidateValidationError::Manifest(_))
            ));
            let mut null = base.clone();
            null[parent][field] = Value::Null;
            assert!(matches!(
                parse(&null),
                Err(CandidateValidationError::Manifest(_))
            ));
        }
        let mut unknown = base.clone();
        unknown[parent]["unexpected"] = json!(true);
        assert!(matches!(
            parse(&unknown),
            Err(CandidateValidationError::Manifest(_))
        ));
    }
    let mut unknown = m.clone();
    unknown["unexpected"] = json!(true);
    assert!(matches!(
        parse(&unknown),
        Err(CandidateValidationError::Manifest(_))
    ));
    let optional = [
        "retrieved_at",
        "source",
        "source_urls",
        "raw_sha256",
        "transformation",
        "license",
        "attribution",
        "modified",
    ];
    let mut nulls = m.clone();
    for field in optional {
        assert!(m.get(field).is_none());
        nulls[field] = Value::Null;
    }
    assert_eq!(parse(&m).unwrap(), parse(&nulls).unwrap());
    assert!(validate_candidate(parse(&m).unwrap(), &pb, &lb).is_ok());
    assert!(validate_candidate(parse(&nulls).unwrap(), &pb, &lb).is_ok());
    assert!(validate_candidate(parse(&raw).unwrap(), &pb, &lb).is_ok());
}

#[test]
fn acceptance_all_four_hash_declarations_and_byte_checks() {
    let (p, l) = valid_rows();
    let (m, pb, lb) = payload(&p, &l);
    let mut raw = m.clone();
    raw["raw_sha256"] = json!({"provincias_json":"a".repeat(64),"localidades_json":"b".repeat(64)});
    for (parent, key, diagnostic) in [
        ("normalized_sha256", "provinces_json", "provinces_sha256"),
        ("normalized_sha256", "localities_json", "localities_sha256"),
        ("raw_sha256", "provincias_json", "raw_provincias_sha256"),
        ("raw_sha256", "localidades_json", "raw_localidades_sha256"),
    ] {
        for invalid in [
            "A".repeat(64),
            "0".repeat(63),
            "0".repeat(65),
            "g".repeat(64),
        ] {
            let mut changed = raw.clone();
            changed[parent][key] = json!(invalid);
            assert_eq!(
                validate_candidate(parse(&changed).unwrap(), &pb, &lb),
                Err(CandidateValidationError::NoncanonicalHash { field: diagnostic })
            );
        }
    }
    for (field, diagnostic) in [
        ("provinces_json", "provinces_sha256"),
        ("localities_json", "localities_sha256"),
    ] {
        let mut changed = m.clone();
        changed["normalized_sha256"][field] = json!("0".repeat(64));
        assert_eq!(
            validate_candidate(parse(&changed).unwrap(), &pb, &lb),
            Err(CandidateValidationError::ArtifactChecksumMismatch { field: diagnostic })
        );
    }
    for field in ["provinces", "localities"] {
        let mut changed = m.clone();
        changed["record_counts"][field] = json!(999);
        assert_eq!(
            validate_candidate(parse(&changed).unwrap(), &pb, &lb),
            Err(CandidateValidationError::RecordCountMismatch { field })
        );
    }
}

#[test]
fn acceptance_artifact_json_contract_and_domain_failures() {
    let (p, l) = valid_rows();
    let (m, pb, lb) = payload(&p, &l);
    let mut bad = m.clone();
    bad["normalized_sha256"]["provinces_json"] = json!(sha256_hex(b"not-json"));
    assert!(matches!(
        validate_candidate(parse(&bad).unwrap(), b"not-json", &lb),
        Err(CandidateValidationError::ProvinceArtifactJson(_))
    ));
    let mut bad = m;
    bad["normalized_sha256"]["localities_json"] = json!(sha256_hex(b"not-json"));
    assert!(matches!(
        validate_candidate(parse(&bad).unwrap(), &pb, b"not-json"),
        Err(CandidateValidationError::LocalityArtifactJson(_))
    ));
    let mut bad_p = p.clone();
    bad_p[0]["unexpected"] = json!(true);
    assert!(matches!(
        checked(&bad_p, &l),
        Err(CandidateValidationError::ProvinceArtifactJson(_))
    ));
    let mut bad_l = l.clone();
    bad_l[0]["unexpected"] = json!(true);
    assert!(matches!(
        checked(&p, &bad_l),
        Err(CandidateValidationError::LocalityArtifactJson(_))
    ));
    for field in ["id", "province_id", "name", "category"] {
        let mut absent = l.clone();
        absent[0].as_object_mut().unwrap().remove(field);
        assert!(matches!(
            checked(&p, &absent),
            Err(CandidateValidationError::LocalityArtifactJson(_))
        ));
        let mut null = l.clone();
        null[0][field] = Value::Null;
        assert!(matches!(
            checked(&p, &null),
            Err(CandidateValidationError::LocalityArtifactJson(_))
        ));
    }
    for field in ["id", "name"] {
        let mut absent = p.clone();
        absent[0].as_object_mut().unwrap().remove(field);
        assert!(matches!(
            checked(&absent, &l),
            Err(CandidateValidationError::ProvinceArtifactJson(_))
        ));
        let mut null = p.clone();
        null[0][field] = Value::Null;
        assert!(matches!(
            checked(&null, &l),
            Err(CandidateValidationError::ProvinceArtifactJson(_))
        ));
    }
    let mut absent_department = l.clone();
    absent_department[0]
        .as_object_mut()
        .unwrap()
        .remove("department_id");
    absent_department[0]
        .as_object_mut()
        .unwrap()
        .remove("department_name");
    assert_eq!(
        checked(&p, &absent_department).unwrap().localities(),
        checked(&p, &l).unwrap().localities()
    );
    let mut incomplete = l.clone();
    incomplete[0]["department_id"] = json!("D01");
    assert!(matches!(
        checked(&p, &incomplete),
        Err(CandidateValidationError::Domain(_))
    ));
}
