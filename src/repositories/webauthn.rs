use sqlx::{AnyPool, FromRow};

use crate::errors::AppError;

#[derive(Debug, Clone, FromRow)]
pub struct WebAuthnCredential {
    pub id: i64,
    pub user_id: String,
    pub name: String,
    pub credential_id: String,
    pub public_key: String,
    pub sign_count: i64,
    pub aaguid: String,
    pub created_at: i64,
}

#[derive(Clone)]
pub struct WebAuthnRepository {
    pool: AnyPool,
}

impl WebAuthnRepository {
    pub fn new(pool: AnyPool) -> Self {
        Self { pool }
    }

    pub async fn get_by_user(&self, user_id: &str) -> Result<Vec<WebAuthnCredential>, AppError> {
        let rows = crate::db::query_as::<WebAuthnCredential, _>(
            "SELECT id, user_id, name, credential_id, public_key, sign_count, \
             COALESCE(aaguid, '') AS aaguid, created_at \
             FROM webauthn_credentials WHERE user_id = ? ORDER BY created_at ASC",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get_by_credential_id(
        &self,
        credential_id: &str,
    ) -> Result<Option<WebAuthnCredential>, AppError> {
        let row = crate::db::query_as::<WebAuthnCredential, _>(
            "SELECT id, user_id, name, credential_id, public_key, sign_count, \
             COALESCE(aaguid, '') AS aaguid, created_at \
             FROM webauthn_credentials WHERE credential_id = ? LIMIT 1",
        )
        .bind(credential_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    pub async fn insert(&self, cred: &WebAuthnCredential) -> Result<(), AppError> {
        crate::db::query(
            "INSERT INTO webauthn_credentials \
             (user_id, name, credential_id, public_key, sign_count, aaguid, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&cred.user_id)
        .bind(&cred.name)
        .bind(&cred.credential_id)
        .bind(&cred.public_key)
        .bind(cred.sign_count)
        .bind(&cred.aaguid)
        .bind(cred.created_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn update_sign_count(&self, id: i64, sign_count: i64) -> Result<(), AppError> {
        crate::db::query("UPDATE webauthn_credentials SET sign_count = ? WHERE id = ?")
            .bind(sign_count)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_by_user_and_name(
        &self,
        user_id: &str,
        name: &str,
    ) -> Result<bool, AppError> {
        let res = crate::db::query(
            "DELETE FROM webauthn_credentials WHERE user_id = ? AND name = ?",
        )
        .bind(user_id)
        .bind(name)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected() > 0)
    }
}
