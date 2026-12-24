use crate::{
    database::Database,
    domain_error::{DomainError, DomainResult},
    pastes::Principal,
    time::unix_timestamp,
};
use serde::Serialize;
use sqlx::FromRow;
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, FromRow)]
pub struct Folder {
    pub id: i64,
    #[serde(skip)]
    pub owner_id: i64,
    pub name: String,
    pub created_at: i64,
    pub item_count: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct FolderOverview {
    pub items: Vec<Folder>,
    pub total_count: i64,
    pub unfiled_count: i64,
}

fn validate_folder_name(library: Library, name: &str) -> DomainResult<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(DomainError::validation(
            "Folder name must contain 1 to 100 printable characters",
        ));
    }
    if name.eq_ignore_ascii_case("uncategorized")
        || name.eq_ignore_ascii_case(match library {
            Library::Paste => "All pastes",
            Library::Upload => "All uploads",
        })
    {
        return Err(DomainError::validation("Folder name is reserved"));
    }
    Ok(name)
}

fn folder_database_error(error: sqlx::Error) -> DomainError {
    if matches!(&error, sqlx::Error::Database(database) if database.is_unique_violation()) {
        DomainError::conflict("folder_exists", "A folder with that name already exists")
    } else {
        DomainError::internal(error)
    }
}

fn folder_name_key(name: &str) -> String {
    name.to_lowercase()
}

#[derive(Clone, Copy)]
enum Library {
    Paste,
    Upload,
}
pub struct Folders<'a> {
    db: &'a Database,
    library: Library,
}
impl Database {
    pub fn paste_folders(&self) -> Folders<'_> {
        Folders {
            db: self,
            library: Library::Paste,
        }
    }
    pub fn upload_folders(&self) -> Folders<'_> {
        Folders {
            db: self,
            library: Library::Upload,
        }
    }
}
impl Folders<'_> {
    fn key(&self) -> &'static str {
        match self.library {
            Library::Paste => "paste",
            Library::Upload => "upload",
        }
    }
    fn owner(&self, p: &Principal, write: bool) -> DomainResult<i64> {
        let scope = match (self.library, write) {
            (Library::Paste, false) => "paste:list",
            (Library::Paste, true) => "paste:write",
            (Library::Upload, false) => "upload:list",
            (Library::Upload, true) => "upload:write",
        };
        let owner = p
            .user_id()
            .ok_or_else(|| DomainError::forbidden("Folders require a user-owned credential"))?;
        if matches!(p, Principal::ApiKey(_)) && !p.can(scope) {
            return Err(DomainError::forbidden(format!("Missing {scope} scope")));
        }
        Ok(owner)
    }

    pub(crate) async fn validate(&self, owner: i64, id: Option<i64>) -> DomainResult<()> {
        let Some(id) = id else { return Ok(()) };
        let found: Option<i64> =
            sqlx::query_scalar("SELECT id FROM folders WHERE id=$1 AND owner_id=$2 AND library=$3")
                .bind(id)
                .bind(owner)
                .bind(self.key())
                .fetch_optional(self.db.pool())
                .await?;
        found
            .map(|_| ())
            .ok_or_else(|| DomainError::not_found("Folder not found"))
    }

    async fn items(&self, owner: i64, now: i64, id: Option<i64>) -> DomainResult<Vec<Folder>> {
        let count = match self.library {
            Library::Paste => "SELECT count(*) FROM pastes WHERE folder_id=f.id AND owner_id=f.owner_id
                AND creation_state='complete' AND consumed_at IS NULL AND (expires_at IS NULL OR expires_at>$2)",
            Library::Upload => "SELECT count(*) FROM uploads WHERE folder_id=f.id AND owner_id=f.owner_id
                AND (expires_at IS NULL OR expires_at>$2)",
        };
        let sql = sqlx::AssertSqlSafe(format!(
            "SELECT f.id,f.owner_id,f.name,f.created_at, ({count}) AS item_count
             FROM folders f WHERE f.owner_id=$1 AND library=$3 AND (CAST($4 AS BIGINT) IS NULL OR f.id=$4)
             ORDER BY f.name_key,f.id"
        ));
        Ok(sqlx::query_as(sql)
            .bind(owner)
            .bind(now)
            .bind(self.key())
            .bind(id)
            .fetch_all(self.db.pool())
            .await?)
    }

    async fn by_id(&self, owner: i64, id: i64) -> DomainResult<Option<Folder>> {
        Ok(self.items(owner, unix_timestamp(), Some(id)).await?.pop())
    }

    pub async fn list(&self, p: &Principal) -> DomainResult<FolderOverview> {
        let owner = self.owner(p, false)?;
        let now = unix_timestamp();
        let unfiled = match self.library {
            Library::Paste => "SELECT count(*) FROM pastes WHERE owner_id=$1 AND folder_id IS NULL
                AND creation_state='complete' AND consumed_at IS NULL AND (expires_at IS NULL OR expires_at>$2)",
            Library::Upload => "SELECT count(*) FROM uploads WHERE owner_id=$1 AND folder_id IS NULL
                AND (expires_at IS NULL OR expires_at>$2)",
        };
        let counts = sqlx::query_scalar::<_, i64>(unfiled)
            .bind(owner)
            .bind(now)
            .fetch_one(self.db.pool());
        let (items, unfiled_count) = futures::join!(self.items(owner, now, None), counts);
        let items = items?;
        let unfiled_count = unfiled_count?;
        Ok(FolderOverview {
            total_count: unfiled_count + items.iter().map(|i| i.item_count).sum::<i64>(),
            items,
            unfiled_count,
        })
    }

    pub async fn create(&self, principal: &Principal, name: &str) -> DomainResult<Folder> {
        let owner = self.owner(principal, true)?;
        let name = validate_folder_name(self.library, name)?;
        let name_key = folder_name_key(name);
        let _write_guard = self.db.lock_writes().await;
        let mut transaction = self.db.pool().begin().await?;
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM folders WHERE owner_id=$1 AND library=$2")
                .bind(owner)
                .bind(self.key())
                .fetch_one(&mut *transaction)
                .await?;
        if count >= crate::limits::MAX_FOLDERS_PER_USER as i64 {
            return Err(DomainError::validation_code(
                "folder_limit",
                "Folder limit reached",
            ));
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO folders(owner_id,name,name_key,created_at,library) VALUES($1,$2,$3,$4,$5) RETURNING id",
        )
        .bind(owner)
        .bind(name)
        .bind(name_key)
        .bind(unix_timestamp())
        .bind(self.key())
        .fetch_one(&mut *transaction)
        .await
        .map_err(folder_database_error)?;
        transaction.commit().await?;
        self.by_id(owner, id)
            .await?
            .ok_or_else(|| DomainError::internal("Folder creation failed"))
    }

    pub async fn rename(
        &self,
        principal: &Principal,
        id: i64,
        name: &str,
    ) -> DomainResult<Option<Folder>> {
        let owner = self.owner(principal, true)?;
        let name = validate_folder_name(self.library, name)?;
        let changed = sqlx::query(
            "UPDATE folders SET name=$3,name_key=$4 WHERE id=$1 AND owner_id=$2 AND library=$5",
        )
        .bind(id)
        .bind(owner)
        .bind(name)
        .bind(folder_name_key(name))
        .bind(self.key())
        .execute(self.db.pool())
        .await
        .map_err(folder_database_error)?
        .rows_affected();
        if changed == 0 {
            Ok(None)
        } else {
            self.by_id(owner, id).await
        }
    }

    pub async fn delete(
        &self,
        principal: &Principal,
        id: i64,
    ) -> DomainResult<Option<Vec<(String, i64)>>> {
        let owner = self.owner(principal, true)?;
        let _guard = self.db.lock_writes().await;
        let mut transaction = self.db.pool().begin().await?;
        let revisions = sqlx::query_as::<_, (String, i64)>(match self.library {
            Library::Paste => {
                "UPDATE pastes SET folder_id=NULL,updated_at=$3,revision=revision+1
                    WHERE folder_id=$1 AND owner_id=$2 RETURNING id,revision"
            }
            Library::Upload => {
                "UPDATE uploads SET folder_id=NULL,updated_at=$3,revision=revision+1
                    WHERE folder_id=$1 AND owner_id=$2 RETURNING id,revision"
            }
        })
        .bind(id)
        .bind(owner)
        .bind(unix_timestamp())
        .fetch_all(&mut *transaction)
        .await?;
        let deleted = sqlx::query("DELETE FROM folders WHERE id=$1 AND owner_id=$2 AND library=$3")
            .bind(id)
            .bind(owner)
            .bind(self.key())
            .execute(&mut *transaction)
            .await?
            .rows_affected()
            == 1;
        if !deleted {
            return Ok(None);
        }
        transaction.commit().await?;
        Ok(Some(revisions))
    }

    pub async fn move_items(
        &self,
        principal: &Principal,
        ids: &[String],
        folder_id: Option<i64>,
    ) -> DomainResult<Vec<(String, i64)>> {
        let owner = self.owner(principal, true)?;
        if ids.is_empty() || ids.len() > crate::limits::MAX_BULK_ITEMS {
            return Err(DomainError::validation("Select between 1 and 100 items"));
        }
        let unique = ids.iter().collect::<HashSet<_>>();
        if unique.len() != ids.len() {
            return Err(DomainError::validation("Item IDs must be unique"));
        }
        let _guard = self.db.lock_writes().await;
        self.validate(owner, folder_id).await?;
        let mut tx = self.db.pool().begin().await?;
        let mut revisions = Vec::with_capacity(ids.len());
        for id in ids {
            let revision = sqlx::query_scalar::<_, i64>(
                match self.library {
                    Library::Paste => "UPDATE pastes SET folder_id=$3,updated_at=$4,revision=revision+1
                        WHERE id=$1 AND owner_id=$2 RETURNING revision",
                    Library::Upload => "UPDATE uploads SET folder_id=$3,updated_at=$4,revision=revision+1
                        WHERE id=$1 AND owner_id=$2 AND (expires_at IS NULL OR expires_at>$4) RETURNING revision",
                },
            )
            .bind(id)
            .bind(owner)
            .bind(folder_id)
            .bind(unix_timestamp())
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| DomainError::not_found("One or more items were not found"))?;
            revisions.push((id.clone(), revision));
        }
        tx.commit().await?;
        Ok(revisions)
    }
}
