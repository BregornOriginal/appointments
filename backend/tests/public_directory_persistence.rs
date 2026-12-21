use bookflow_backend::{
    application::AppointmentRepository,
    geographic::normalize_search_text,
    persistence::PostgresAppointmentRepository,
    public_directory::{PublicDirectoryQuery, PublicDirectoryValidationError},
};
use serde_json::json;
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

async fn pool() -> PgPool {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let pool = PgPoolOptions::new()
        .max_connections(6)
        .connect(&url)
        .await
        .unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    pool
}

#[tokio::test]
async fn public_directory_queries_filter_order_paginate_and_preserve_profiles() {
    let pool = pool().await;
    let suffix = Uuid::new_v4().simple().to_string();
    let clinic_with_profile = Uuid::new_v4();
    let clinic_without_profile = Uuid::new_v4();
    let draft_clinic = Uuid::new_v4();
    let tie_first = Uuid::new_v4();
    let tie_second = Uuid::new_v4();
    let wildcard_literal = Uuid::new_v4();
    let wildcard_other = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    let snapshot = format!("t02-{suffix}");
    let province = format!("t02-province-{suffix}");
    let locality = format!("t02-locality-{suffix}");
    let hash = format!("{suffix}{suffix}");

    sqlx::query("INSERT INTO georef_snapshots (snapshot_id, schema_version, admission_sequence, provinces_sha256, localities_sha256) SELECT $1, 1, COALESCE(MAX(admission_sequence), 0) + 1, $2, $3 FROM georef_snapshots")
        .bind(&snapshot)
        .bind(&hash)
        .bind(&hash)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_provinces (id, name, source, snapshot_id) VALUES ($1, 'T02 Province', 't02', $2)")
        .bind(&province)
        .bind(&snapshot)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO geographic_localities (id, province_id, name, category, source, last_seen_snapshot_id) VALUES ($1, $2, 'T02 Locality', 'localidad', 't02', $3)")
        .bind(&locality)
        .bind(&province)
        .bind(&snapshot)
        .execute(&pool)
        .await
        .unwrap();
    let name_filter = format!("t02-{suffix}");
    let profile_name = format!("T02-{suffix} Árbol");
    let no_profile_name = format!("T02-{suffix} Alfa");
    let draft_name = format!("T02-{suffix} Árbol Draft");
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1, $2, $7, 'UTC', 'published'), ($3, $4, $8, 'UTC', 'published'), ($5, $6, $9, 'UTC', 'draft')")
        .bind(clinic_with_profile)
        .bind(format!("t02-profile-{suffix}"))
        .bind(clinic_without_profile)
        .bind(format!("t02-no-profile-{suffix}"))
        .bind(draft_clinic)
        .bind(format!("t02-draft-{suffix}"))
        .bind(&profile_name)
        .bind(&no_profile_name)
        .bind(&draft_name)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinic_directory_profiles (clinic_id, locality_id, address_line, short_description) VALUES ($1, $2, 'Public address', 'Public summary')")
        .bind(clinic_with_profile)
        .bind(&locality)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professionals (id, clinic_id, display_name, active) VALUES ($1, $2, 'Dr. T02', true)")
        .bind(professional)
        .bind(clinic_with_profile)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services (id, clinic_id, name, duration_minutes, price_cents, active) VALUES ($1, $2, 'Consultation', 30, 5000, true)")
        .bind(service)
        .bind(clinic_with_profile)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professional_services (professional_id, clinic_id, service_id) VALUES ($1, $2, $3)")
        .bind(professional)
        .bind(clinic_with_profile)
        .bind(service)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1, $2, $3, 'UTC', 'published'), ($4, $5, $3, 'UTC', 'published')")
        .bind(tie_first)
        .bind(format!("t02-tie-first-{suffix}"))
        .bind(format!("Tie-{suffix}"))
        .bind(tie_second)
        .bind(format!("t02-tie-second-{suffix}"))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO clinics (id, slug, name, timezone, publication_status) VALUES ($1, $2, $3, 'UTC', 'published'), ($4, $5, $6, 'UTC', 'published')")
        .bind(wildcard_literal)
        .bind(format!("t02-wildcard-literal-{suffix}"))
        .bind(format!("Wildcard-{suffix} 100%"))
        .bind(wildcard_other)
        .bind(format!("t02-wildcard-other-{suffix}"))
        .bind(format!("Wildcard-{suffix} 1000"))
        .execute(&pool)
        .await
        .unwrap();

    let repository = PostgresAppointmentRepository::new(pool.clone());
    let all = repository
        .list_public_directory(
            PublicDirectoryQuery::new(Some(&name_filter), None, None, Some(1), None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(all.items.len(), 1);
    assert_eq!(all.items[0].name, no_profile_name);
    let cursor = all.next_cursor.clone().expect("first page cursor");
    assert_eq!(
        serde_json::to_value(&all).unwrap(),
        json!({
            "items": [{
                "id": clinic_without_profile,
                "slug": format!("t02-no-profile-{suffix}"),
                "name": no_profile_name,
                "timezone": "UTC",
                "province": null,
                "locality": null,
                "short_description": null
            }],
            "next_cursor": cursor.as_str()
        })
    );

    let second = repository
        .list_public_directory(
            PublicDirectoryQuery::new(
                Some(&name_filter),
                None,
                None,
                Some(1),
                Some(cursor.clone()),
            )
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(second.items.len(), 1);
    assert_eq!(second.items[0].name, profile_name);
    assert!(second.next_cursor.is_none());
    assert_eq!(
        serde_json::to_value(&second).unwrap(),
        json!({
            "items": [{
                "id": clinic_with_profile,
                "slug": format!("t02-profile-{suffix}"),
                "name": profile_name,
                "timezone": "UTC",
                "province": "T02 Province",
                "locality": "T02 Locality",
                "short_description": "Public summary"
            }],
            "next_cursor": null
        })
    );

    let by_name = repository
        .list_public_directory(
            PublicDirectoryQuery::new(
                Some(&format!("{name_filter} arbol")),
                None,
                None,
                None,
                None,
            )
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        by_name
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        [profile_name.as_str()]
    );

    let by_geo = repository
        .list_public_directory(
            PublicDirectoryQuery::new(
                None,
                Some(bookflow_backend::geographic::ProvinceId::try_new(&province).unwrap()),
                Some(bookflow_backend::geographic::LocalityId::try_new(&locality).unwrap()),
                None,
                None,
            )
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        by_geo
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        [profile_name.as_str()]
    );

    let tie_page = repository
        .list_public_directory(
            PublicDirectoryQuery::new(Some(&format!("tie-{suffix}")), None, None, None, None)
                .unwrap(),
        )
        .await
        .unwrap();
    let expected_first = tie_first.min(tie_second);
    assert_eq!(tie_page.items.len(), 2);
    assert_eq!(tie_page.items[0].id, expected_first);
    assert_eq!(tie_page.items[1].id, tie_first.max(tie_second));

    let wildcard_page = repository
        .list_public_directory(
            PublicDirectoryQuery::new(
                Some(&format!("wildcard-{suffix} 100%")),
                None,
                None,
                None,
                None,
            )
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wildcard_page.items.len(), 1);
    assert_eq!(wildcard_page.items[0].id, wildcard_literal);

    let mismatch = repository
        .list_public_directory(
            PublicDirectoryQuery::new(Some("different filter"), None, None, Some(1), Some(cursor))
                .unwrap(),
        )
        .await;
    assert!(matches!(
        mismatch,
        Err(bookflow_backend::domain::DomainError::InvalidRequest)
    ));

    let detail = repository
        .public_directory_detail(&format!("t02-profile-{suffix}"))
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(detail).unwrap(),
        json!({
            "summary": {
                "id": clinic_with_profile,
                "slug": format!("t02-profile-{suffix}"),
                "name": profile_name,
                "timezone": "UTC",
                "province": "T02 Province",
                "locality": "T02 Locality",
                "short_description": "Public summary"
            },
            "profile": {
                "province": "T02 Province",
                "locality": "T02 Locality",
                "address_line": "Public address",
                "postal_code": null,
                "website_url": null,
                "short_description": "Public summary"
            },
            "professionals": [{
                "id": professional,
                "display_name": "Dr. T02",
                "service_ids": [service]
            }],
            "services": [{
                "id": service,
                "name": "Consultation",
                "duration_minutes": 30,
                "price_cents": 5000
            }]
        })
    );

    let no_profile = repository
        .public_directory_detail(&format!("t02-no-profile-{suffix}"))
        .await
        .unwrap();
    assert!(no_profile.profile.is_none());
    assert!(matches!(
        repository
            .public_directory_detail(&format!("t02-draft-{suffix}"))
            .await,
        Err(bookflow_backend::domain::DomainError::NotFound)
    ));
    assert!(matches!(
        repository
            .list_public_directory(PublicDirectoryQuery::new(None, None, None, None, None).unwrap())
            .await,
        Ok(page) if page.items.len() >= 2 && page.items.iter().all(|item| item.id != draft_clinic)
    ));
}

#[tokio::test]
async fn postgres_native_normalization_matches_the_rust_policy() {
    let pool = pool().await;
    let sql = "SELECT trim(regexp_replace(translate(regexp_replace(replace(normalize(lower($1), NFD), 'ñ', 'ñ'), '[̀-ͯ]', '', 'g'), chr(9)||chr(10)||chr(11)||chr(12)||chr(13)||chr(32)||chr(133)||chr(160)||chr(5760)||chr(8192)||chr(8193)||chr(8194)||chr(8195)||chr(8196)||chr(8197)||chr(8198)||chr(8199)||chr(8200)||chr(8201)||chr(8202)||chr(8232)||chr(8233)||chr(8239)||chr(8287)||chr(12288), repeat(' ', 25)), '[[:space:]]+', ' ', 'g'))";
    for input in ["  CÓRDOBA  ÑANDÚ ", "Café", "Ñandu", "  A\u{00a0}\tB  "] {
        let actual: String = sqlx::query_scalar(sql)
            .bind(input)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(actual, normalize_search_text(input), "input={input:?}");
    }
}

#[test]
fn invalid_cursor_shape_is_rejected_before_persistence() {
    assert!(matches!(
        bookflow_backend::public_directory::PublicDirectoryCursor::try_from("bad\nvalue"),
        Err(PublicDirectoryValidationError::InvalidCursor)
    ));
}
