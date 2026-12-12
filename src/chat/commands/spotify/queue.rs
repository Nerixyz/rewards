use crate::{
    services::spotify::rewards::{
        get_token_and_verify, get_track_uri_from_input_with_token,
        queue_track_with_token, VerifyRole,
    },
    RedisConn, RedisPool,
};
use anyhow::{bail, Result as AnyResult};
use deadpool_redis::{redis, redis::AsyncCommands};
use models::{reward::SpotifyPlayOptions, spotify::SpotifyQueueSettings};
use sqlx::PgPool;
use std::time::Duration;
use twitch_irc::message::PrivmsgMessage;

fn user_cooldown_key(channel_id: &str, user_id: &str) -> String {
    format!("rewards:spotify-queue:user:{channel_id}:{user_id}")
}

fn channel_cooldown_key(channel_id: &str) -> String {
    format!("rewards:spotify-queue:channel:{channel_id}")
}

async fn check_cooldown(
    conn: &mut RedisConn,
    channel_id: &str,
    user_id: &str,
    settings: &SpotifyQueueSettings,
) -> AnyResult<()> {
    if settings.user_cooldown_secs > 0 {
        let ttl: i64 = conn.ttl(user_cooldown_key(channel_id, user_id)).await?;
        if ttl > 0 {
            bail!(
                "Hold on ✋😐 ({} remaining)",
                humantime::format_duration(Duration::from_secs(ttl as u64))
            );
        }
    }

    if settings.channel_cooldown_secs > 0 {
        let ttl: i64 = conn.ttl(channel_cooldown_key(channel_id)).await?;
        if ttl > 0 {
            bail!(
                "Channel is on cooldown 😶‍🌫️ ({} remaining)",
                humantime::format_duration(Duration::from_secs(ttl as u64))
            );
        }
    }

    Ok(())
}

async fn set_cooldown(
    conn: &mut RedisConn,
    channel_id: &str,
    user_id: &str,
    settings: &SpotifyQueueSettings,
) -> AnyResult<()> {
    if settings.user_cooldown_secs == 0 && settings.channel_cooldown_secs == 0 {
        return Ok(());
    }

    let mut pipe = redis::pipe();
    if settings.user_cooldown_secs > 0 {
        pipe.cmd("SETEX")
            .arg(user_cooldown_key(channel_id, user_id))
            .arg(settings.user_cooldown_secs)
            .arg(1);
    }
    if settings.channel_cooldown_secs > 0 {
        pipe.cmd("SETEX")
            .arg(channel_cooldown_key(channel_id))
            .arg(settings.channel_cooldown_secs)
            .arg(1);
    }
    pipe.query_async::<()>(conn).await?;
    Ok(())
}

pub async fn execute(
    msg: PrivmsgMessage,
    spec: &str,
    settings: SpotifyQueueSettings,
    is_privileged: bool,
    pool: &PgPool,
    redis: &RedisPool,
) -> AnyResult<String> {
    let token = get_token_and_verify(
        &msg.channel_id,
        VerifyRole::ModifyCommand { is_privileged },
        pool,
    )
    .await?;

    if !is_privileged {
        let mut conn = redis.get().await?;
        check_cooldown(&mut conn, &msg.channel_id, &msg.sender.id, &settings)
            .await?;
    }

    let options = SpotifyPlayOptions {
        allow_explicit: settings.allow_explicit,
    };
    let track =
        get_track_uri_from_input_with_token(spec, &token, &options).await?;
    let name = queue_track_with_token(&token, track).await?;

    if !is_privileged {
        let mut conn = redis.get().await?;
        set_cooldown(&mut conn, &msg.channel_id, &msg.sender.id, &settings)
            .await?;
    }

    Ok(format!("@{}, 🗒 Queued {name}", msg.sender.login))
}
