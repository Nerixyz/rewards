use errors::sql::SqlResult;
use serde::{Deserialize, Serialize};
use sqlx::{types::Json, FromRow, PgPool};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyQueueRoles {
    #[serde(default)]
    pub moderators: bool,
    #[serde(default)]
    pub vips: bool,
    #[serde(default)]
    pub subscribers: bool,
    #[serde(default)]
    pub non_subscribers: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyQueueSettings {
    #[serde(default)]
    pub roles: SpotifyQueueRoles,
    #[serde(default)]
    pub allow_explicit: bool,
    #[serde(default = "default_user_cooldown")]
    pub user_cooldown_secs: u32,
    #[serde(default = "default_channel_cooldown")]
    pub channel_cooldown_secs: u32,
}

const fn default_user_cooldown() -> u32 {
    60
}

const fn default_channel_cooldown() -> u32 {
    15
}

impl Default for SpotifyQueueSettings {
    fn default() -> Self {
        Self {
            roles: SpotifyQueueRoles::default(),
            allow_explicit: false,
            user_cooldown_secs: default_user_cooldown(),
            channel_cooldown_secs: default_channel_cooldown(),
        }
    }
}

#[derive(FromRow)]
pub struct SpotifyData {
    pub user_id: String,
    pub access_token: String,
    pub refresh_token: String,
    pub only_while_live: bool,
    pub allow_commands: bool,
    pub allow_song_alias: bool,
    pub queue_settings: Json<SpotifyQueueSettings>,
}

#[derive(FromRow, Serialize, Deserialize)]
pub struct SpotifySettings {
    pub only_while_live: bool,
    pub allow_commands: bool,
    pub allow_song_alias: bool,
    #[serde(default)]
    pub queue_settings: Json<SpotifyQueueSettings>,
}

impl SpotifyData {
    pub async fn get_by_id(id: &str, pool: &PgPool) -> SqlResult<Option<Self>> {
        // language=PostgreSQL
        let data = sqlx::query_as!(
            Self,
            r#"
            SELECT
                user_id,
                access_token,
                refresh_token,
                only_while_live,
                allow_commands,
                allow_song_alias,
                queue_settings as "queue_settings: Json<SpotifyQueueSettings>"
            FROM spotify
            WHERE user_id = $1
            "#,
            id
        )
        .fetch_optional(pool)
        .await?;

        Ok(data)
    }

    pub async fn get_all(pool: &PgPool) -> SqlResult<Vec<Self>> {
        // language=PostgreSQL
        let data = sqlx::query_as!(
            Self,
            r#"
            SELECT
                user_id,
                access_token,
                refresh_token,
                only_while_live,
                allow_commands,
                allow_song_alias,
                queue_settings as "queue_settings: Json<SpotifyQueueSettings>"
            FROM spotify
            "#
        )
        .fetch_all(pool)
        .await?;

        Ok(data)
    }

    pub async fn add(
        id: &str,
        access_token: &str,
        refresh_token: &str,
        pool: &PgPool,
    ) -> SqlResult<()> {
        // language=PostgreSQL
        sqlx::query!(
            "
            INSERT INTO spotify (user_id, access_token, refresh_token)
            VALUES ($1, $2, $3)
            ",
            id,
            access_token,
            refresh_token
        )
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn update_token(
        id: &str,
        access_token: &str,
        pool: &PgPool,
    ) -> SqlResult<()> {
        // language=PostgreSQL
        sqlx::query!(
            "UPDATE spotify SET access_token=$2 WHERE user_id=$1",
            id,
            access_token
        )
        .execute(pool)
        .await?;

        Ok(())
    }

    pub async fn remove_for_id(id: &str, pool: &PgPool) -> SqlResult<()> {
        // language=PostgreSQL
        sqlx::query!("DELETE FROM spotify WHERE user_id = $1", id,)
            .execute(pool)
            .await?;

        Ok(())
    }

    pub async fn get_song_alias_channel_ids(
        pool: &PgPool,
    ) -> SqlResult<Vec<String>> {
        // language=PostgreSQL
        let data = sqlx::query_scalar!(
            "SELECT user_id FROM spotify WHERE allow_commands = true AND allow_song_alias = true"
        )
        .fetch_all(pool)
        .await?;

        Ok(data)
    }
}

impl SpotifySettings {
    pub fn song_alias_active(&self) -> bool {
        self.allow_commands && self.allow_song_alias
    }

    pub async fn by_id(id: &str, pool: &PgPool) -> SqlResult<Option<Self>> {
        // language=PostgreSQL
        let data = sqlx::query_as!(
            Self,
            r#"
            SELECT
                only_while_live,
                allow_commands,
                allow_song_alias,
                queue_settings as "queue_settings: Json<SpotifyQueueSettings>"
            FROM spotify
            WHERE user_id = $1
            "#,
            id
        )
        .fetch_optional(pool)
        .await?;

        Ok(data)
    }

    pub async fn save(&self, user_id: &str, pool: &PgPool) -> SqlResult<()> {
        // language=PostgreSQL
        sqlx::query!(
            "
            UPDATE spotify 
            SET
                only_while_live = $2,
                allow_commands = $3,
                allow_song_alias = $4,
                queue_settings = $5
            WHERE user_id = $1
            ",
            user_id,
            self.only_while_live,
            self.allow_commands,
            self.allow_song_alias,
            Json(&self.queue_settings.0) as _,
        )
        .execute(pool)
        .await?;

        Ok(())
    }
}
