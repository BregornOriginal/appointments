//! T-007.2 isolated compatibility probe.
//!
//! This source has no runtime test and performs no database work. `cargo check`
//! type-checks the exact SQLx 0.8.6 ownership/API surface required by the
//! approved transaction contract. It is intentionally separate from the
//! production implementation and from PostgreSQL behavioral evidence.

use sqlx::{Acquire, PgPool, Pool, Postgres, Transaction, pool::PoolConnection};

#[allow(dead_code)]
async fn locked_sqlx_surface(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut connection: PoolConnection<Postgres> = pool.acquire().await?;

    // Explicit ownership: begin through Acquire on the mutable connection,
    // not through a pool helper that hides the connection lifetime.
    let mut transaction: Transaction<'_, Postgres> = (&mut connection).begin().await?;
    sqlx::query("SELECT 1").execute(&mut *transaction).await?;
    transaction.rollback().await?;

    // These are disposal strategies for a connection whose transaction state
    // is known. The production uncertain-commit path must choose close/detach
    // deliberately and must never return an uncertain connection to the pool.
    connection.close().await?;
    Ok(())
}

#[allow(dead_code)]
fn locked_sqlx_disposal_surface(connection: PoolConnection<Postgres>) {
    let mut connection = connection;
    connection.close_on_drop();
}

#[allow(dead_code)]
fn locked_sqlx_detach_surface(connection: PoolConnection<Postgres>) {
    let _database_connection = connection.detach();
}

#[allow(dead_code)]
fn locked_sqlx_pool_type() {
    let _: Option<Pool<Postgres>> = None;
}
