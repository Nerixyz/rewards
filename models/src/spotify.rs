use errors::sql::SqlResult;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};

#[derive(FromRow)]
pub struct SpotifyData {
    pub user_id: String,
    pub access_token: String,
    pub refresh_token: String,
    pub only_while_live: bool,
    pub allow_commands: bool,
    pub allow_song_alias: bool,
}

#[derive(FromRow, Serialize, Deserialize)]
pub struct SpotifySettings {
    pub only_while_live: bool,
    pub allow_commands: bool,
    pub allow_song_alias: bool,
}

impl SpotifyData {
    pub async fn get_by_id(id: &str, pool: &PgPool) -> SqlResult<Option<Self>> {
        // language=PostgreSQL
        let data =
            sqlx::query_as!(Self, "SELECT * FROM spotify WHERE user_id=$1", id)
                .fetch_optional(pool)
                .await?;

        Ok(data)
    }

    pub async fn get_all(pool: &PgPool) -> SqlResult<Vec<Self>> {
        // language=PostgreSQL
        let data = sqlx::query_as!(Self, "SELECT * FROM spotify")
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
            "SELECT only_while_live, allow_commands, allow_song_alias FROM spotify WHERE user_id=$1",
            id
        )
        .fetch_optional(pool)
        .await?;

        Ok(data)
    }

    pub async fn save(&self, user_id: &str, pool: &PgPool) -> SqlResult<()> {
        // language=PostgreSQL
        sqlx::query!(
            "UPDATE spotify SET only_while_live = $2, allow_commands = $3, allow_song_alias = $4 WHERE user_id = $1",
            user_id,
            self.only_while_live,
            self.allow_commands,
            self.allow_song_alias,
        )
        .execute(pool)
        .await?;

        Ok(())
    }
}
