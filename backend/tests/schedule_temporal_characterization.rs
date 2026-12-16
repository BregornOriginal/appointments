use chrono::{DateTime, NaiveTime, Timelike, Utc};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

async fn pool() -> PgPool {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be configured");
    let pool = PgPoolOptions::new()
        .max_connections(6)
        .connect(&url)
        .await
        .expect("PostgreSQL connection failed");
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("PostgreSQL migrations failed");
    pool
}

type DstRow = (
    DateTime<Utc>,
    DateTime<Utc>,
    DateTime<Utc>,
    DateTime<Utc>,
    DateTime<Utc>,
    DateTime<Utc>,
    DateTime<Utc>,
);

#[tokio::test]
async fn postgres_time_precision_and_dst_conversion_are_characterized() {
    let pool = pool().await;

    let midnight: NaiveTime = sqlx::query_scalar("SELECT '00:00:00'::time")
        .fetch_one(&pool)
        .await
        .unwrap();
    let latest: NaiveTime = sqlx::query_scalar("SELECT '23:59:59.999999'::time")
        .fetch_one(&pool)
        .await
        .unwrap();
    let fractional: NaiveTime = sqlx::query_scalar("SELECT '12:34:56.123456789'::time")
        .fetch_one(&pool)
        .await
        .unwrap();
    let end_of_day_text: String = sqlx::query_scalar("SELECT '24:00:00'::time::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    let leap_second_text: String = sqlx::query_scalar("SELECT '23:59:60'::time::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    let end_of_day_decode: Result<NaiveTime, sqlx::Error> =
        sqlx::query_scalar("SELECT '24:00:00'::time")
            .fetch_one(&pool)
            .await;

    println!(
        "TIME midnight={midnight:?} latest={latest:?} fractional={fractional:?} 24h_text={end_of_day_text:?} 24h_decode={end_of_day_decode:?} leap_second_text={leap_second_text:?}"
    );
    assert_eq!(midnight, NaiveTime::from_hms_opt(0, 0, 0).unwrap());
    assert_eq!(latest.nanosecond(), 999_999_000);
    assert_eq!(fractional.nanosecond(), 123_457_000);
    assert_eq!(end_of_day_text, "24:00:00");
    assert_eq!(end_of_day_decode.unwrap(), midnight);
    assert_eq!(leap_second_text, "24:00:00");
    assert!(NaiveTime::from_hms_nano_opt(23, 59, 59, 1_000_000_000).is_some());

    let (normal, spring_gap, fall_fold, spring_start, spring_end, fall_start, fall_end): DstRow =
        sqlx::query_as(
            "SELECT
          TIMESTAMP '2027-07-01 09:00:00' AT TIME ZONE 'America/Phoenix',
          TIMESTAMP '2027-03-14 02:30:00' AT TIME ZONE 'America/New_York',
          TIMESTAMP '2027-11-07 01:30:00' AT TIME ZONE 'America/New_York',
          TIMESTAMP '2027-03-14 01:30:00' AT TIME ZONE 'America/New_York',
          TIMESTAMP '2027-03-14 03:30:00' AT TIME ZONE 'America/New_York',
          TIMESTAMP '2027-11-07 01:30:00' AT TIME ZONE 'America/New_York',
          TIMESTAMP '2027-11-07 02:30:00' AT TIME ZONE 'America/New_York'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
    println!(
        "DST Phoenix normal={normal}; spring_gap={spring_gap}; fall_fold={fall_fold}; spring_interval={spring_start}..{spring_end}; fall_interval={fall_start}..{fall_end}"
    );
    assert_eq!(
        normal,
        "2027-07-01 16:00:00Z".parse::<DateTime<Utc>>().unwrap()
    );
    assert_eq!(
        spring_gap,
        "2027-03-14 07:30:00Z".parse::<DateTime<Utc>>().unwrap()
    );
    assert_eq!(
        fall_fold,
        "2027-11-07 06:30:00Z".parse::<DateTime<Utc>>().unwrap()
    );
    assert_eq!(spring_end - spring_start, chrono::Duration::hours(1));
    assert_eq!(fall_end - fall_start, chrono::Duration::hours(1));
}

#[tokio::test]
async fn adjacent_schedule_intervals_are_merged_by_existing_availability_window_logic() {
    let pool = pool().await;
    let clinic = Uuid::new_v4();
    let professional = Uuid::new_v4();
    let service = Uuid::new_v4();
    sqlx::query("INSERT INTO clinics(id,slug,name,timezone,publication_status) VALUES($1,$2,'Adjacent','UTC','published')")
        .bind(clinic)
        .bind(format!("adjacent-{}", clinic.simple()))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO professionals(id,clinic_id,display_name,active) VALUES($1,$2,'Adjacent Professional',true)")
        .bind(professional)
        .bind(clinic)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO services(id,clinic_id,name,duration_minutes,price_cents,active) VALUES($1,$2,'Adjacent Service',60,0,true)")
        .bind(service)
        .bind(clinic)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO professional_services(professional_id,clinic_id,service_id) VALUES($1,$2,$3)",
    )
    .bind(professional)
    .bind(clinic)
    .bind(service)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO professional_schedules(id,professional_id,day_of_week,start_time,end_time) VALUES($1,$2,1,'09:00','10:00'),($3,$2,1,'10:00','11:00')")
        .bind(Uuid::new_v4())
        .bind(professional)
        .bind(Uuid::new_v4())
        .execute(&pool)
        .await
        .unwrap();

    let merged: (DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
        "SELECT min((DATE '2027-01-04' + start_time) AT TIME ZONE 'UTC'), max((DATE '2027-01-04' + end_time) AT TIME ZONE 'UTC') FROM professional_schedules WHERE professional_id=$1 AND day_of_week=1",
    )
    .bind(professional)
    .fetch_one(&pool)
    .await
    .unwrap();
    let eligible: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM professional_schedules ps JOIN clinics c ON c.id = $1 WHERE ps.professional_id = $2 AND (($3 AT TIME ZONE c.timezone)::date = (($3 + ($4 || ' minutes')::interval) AT TIME ZONE c.timezone)::date) AND ps.day_of_week = EXTRACT(DOW FROM ($3 AT TIME ZONE c.timezone))::int AND ps.start_time <= ($3 AT TIME ZONE c.timezone)::time AND ps.end_time >= (($3 + ($4 || ' minutes')::interval) AT TIME ZONE c.timezone)::time)",
    )
    .bind(clinic)
    .bind(professional)
        .bind("2027-01-04T09:30:00Z".parse::<DateTime<Utc>>().unwrap())
    .bind(60_i32)
    .fetch_one(&pool)
    .await
    .unwrap();
    println!("adjacent merged_window={merged:?} 09:30-10:30 eligible={eligible}");
    assert_eq!(
        merged.0,
        "2027-01-04 09:00:00Z".parse::<DateTime<Utc>>().unwrap()
    );
    assert_eq!(
        merged.1,
        "2027-01-04 11:00:00Z".parse::<DateTime<Utc>>().unwrap()
    );
    assert!(!eligible);
}
