mod info;
mod queue;
mod skip;

use crate::{
    chat::{command::ChatCommand, parse::opt_next_space},
    AppAccessToken, PgPool, RedisConn, RedisPool,
};
use anyhow::{anyhow, Result as AnyResult};
use async_trait::async_trait;
use models::{
    editor::Editor,
    spotify::{SpotifyQueueRoles, SpotifyQueueSettings, SpotifySettings},
};
use std::sync::Arc;
use tokio::sync::RwLock;
use twitch_irc::message::PrivmsgMessage;

pub enum SpotifyAction {
    Skip(Option<String>),
    Info,
    Queue {
        spec: String,
        settings: Option<SpotifyQueueSettings>,
        is_privileged: bool,
    },
}

#[async_trait]
impl ChatCommand for SpotifyAction {
    async fn execute(
        &mut self,
        msg: PrivmsgMessage,
        pool: &PgPool,
        redis: RedisPool,
        _: Arc<RwLock<AppAccessToken>>,
    ) -> AnyResult<String> {
        match &self {
            SpotifyAction::Skip(Some(_)) => {
                Err(anyhow!("Removing a specific song from the queue is not supported because of missing functionality in Spotify's API."))
            },
            SpotifyAction::Skip(None) => skip::execute(msg, pool).await,
            SpotifyAction::Info => info::execute(msg, pool).await,
            SpotifyAction::Queue {
                spec,
                settings,
                is_privileged,
            } => {
                queue::execute(
                    msg,
                    spec,
                    settings.clone().unwrap_or_default(),
                    *is_privileged,
                    pool,
                    &redis,
                )
                .await
            }
        }
    }

    fn parse(
        _cmd: &str,
        args: Option<&str>,
    ) -> AnyResult<Box<dyn ChatCommand + Send>>
    where
        Self: Sized + Send,
    {
        const OPTIONS: &str = "spotify <(i)nfo/(s)kip/(q)ueue>";

        let (target, args) = args
            .ok_or_else(|| anyhow!("No option specified ({OPTIONS})"))
            .map(opt_next_space)?;
        let target = target.to_lowercase();
        let cmd = match target.as_str() {
            "i" | "info" => Self::Info,
            "s" | "skip" => Self::Skip(args.map(|a| a.to_owned())),
            "q" | "queue" => {
                let spec = args
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                    .ok_or_else(|| {
                        anyhow!(
                            "No track specified (spotify queue <track/url>)"
                        )
                    })?;
                Self::Queue {
                    spec: spec.to_owned(),
                    settings: None,
                    is_privileged: false,
                }
            }
            _ => return Err(anyhow!("Unknown subcommand ({OPTIONS})")),
        };
        Ok(Box::new(cmd))
    }

    async fn check_permission(
        &mut self,
        msg: &PrivmsgMessage,
        pool: &PgPool,
        _redis: &mut RedisConn,
    ) -> bool {
        match self {
            Self::Info => true,
            // When updating this, remember to check the token privilege when executing!
            Self::Skip(_) => is_broadcaster_or_editor(msg, pool).await,
            Self::Queue {
                settings,
                is_privileged,
                ..
            } => {
                let loaded = SpotifySettings::by_id(&msg.channel_id, pool)
                    .await
                    .ok()
                    .flatten();

                if is_broadcaster_or_editor(msg, pool).await {
                    *settings = loaded.map(|s| s.queue_settings.0);
                    *is_privileged = true;
                    return true;
                }

                let Some(loaded) = loaded else {
                    return false;
                };
                let queue_settings = loaded.queue_settings.0;
                if user_matches_queue_roles(msg, &queue_settings.roles) {
                    *settings = Some(queue_settings);
                    *is_privileged = false;
                    true
                } else {
                    false
                }
            }
        }
    }
}

async fn is_broadcaster_or_editor(msg: &PrivmsgMessage, pool: &PgPool) -> bool {
    msg.sender.id == msg.channel_id
        || Editor::get_broadcaster_for_editor(
            &msg.sender.id,
            &msg.channel_id,
            pool,
        )
        .await
        .is_ok()
}

fn has_badge(msg: &PrivmsgMessage, name: &str) -> bool {
    msg.badges.iter().any(|b| b.name == name)
}

fn has_tag_flag(msg: &PrivmsgMessage, key: &str) -> bool {
    msg.source.tags.0.get(key).and_then(|v| v.as_deref()) == Some("1")
}

fn user_matches_queue_roles(
    msg: &PrivmsgMessage,
    roles: &SpotifyQueueRoles,
) -> bool {
    let is_mod = has_badge(msg, "moderator") || has_tag_flag(msg, "mod");
    let is_vip = has_badge(msg, "vip") || has_tag_flag(msg, "vip");
    let is_sub =
        has_tag_flag(msg, "subscriber") || has_badge(msg, "subscriber");

    (roles.moderators && is_mod)
        || (roles.vips && is_vip)
        || (roles.subscribers && is_sub)
        || (roles.non_subscribers && !is_sub)
}

#[cfg(test)]
mod tests {
    use super::*;
    use twitch_irc::message::{IRCMessage, ServerMessage};

    fn make_privmsg(tags: &str) -> PrivmsgMessage {
        let raw = format!(
            "@badge-info=;color=;emotes=;flags=;{tags};display-name=User;id=1;room-id=100;tmi-sent-ts=1;user-id=200 :user!user@user.tmi.twitch.tv PRIVMSG #chan :hello"
        );
        let irc = IRCMessage::parse(&raw).expect("valid IRC message");
        match ServerMessage::try_from(irc).expect("valid server message") {
            ServerMessage::Privmsg(p) => p,
            _ => unreachable!(),
        }
    }

    #[test]
    fn queue_role_allow_set() {
        let none = SpotifyQueueRoles::default();
        let mod_msg = make_privmsg("badges=moderator/1;mod=1;subscriber=0");
        let vip_sub_msg =
            make_privmsg("badges=vip/1,subscriber/12;mod=0;subscriber=1");
        let founder_sub_msg =
            make_privmsg("badges=founder/0;mod=0;subscriber=1");
        let pleb_msg = make_privmsg("badges=;mod=0;subscriber=0");

        assert!(!user_matches_queue_roles(&mod_msg, &none));
        assert!(!user_matches_queue_roles(&pleb_msg, &none));

        let mods_only = SpotifyQueueRoles {
            moderators: true,
            ..Default::default()
        };
        assert!(user_matches_queue_roles(&mod_msg, &mods_only));
        assert!(!user_matches_queue_roles(&vip_sub_msg, &mods_only));
        assert!(!user_matches_queue_roles(&pleb_msg, &mods_only));

        let vips_only = SpotifyQueueRoles {
            vips: true,
            ..Default::default()
        };
        assert!(user_matches_queue_roles(&vip_sub_msg, &vips_only));
        assert!(!user_matches_queue_roles(&founder_sub_msg, &vips_only));

        let subs_only = SpotifyQueueRoles {
            subscribers: true,
            ..Default::default()
        };
        assert!(user_matches_queue_roles(&vip_sub_msg, &subs_only));
        assert!(user_matches_queue_roles(&founder_sub_msg, &subs_only));
        assert!(!user_matches_queue_roles(&mod_msg, &subs_only));
        assert!(!user_matches_queue_roles(&pleb_msg, &subs_only));

        let non_subs_only = SpotifyQueueRoles {
            non_subscribers: true,
            ..Default::default()
        };
        assert!(user_matches_queue_roles(&pleb_msg, &non_subs_only));
        assert!(user_matches_queue_roles(&mod_msg, &non_subs_only));
        assert!(!user_matches_queue_roles(&founder_sub_msg, &non_subs_only));
    }

    #[test]
    fn parses_queue_command() {
        assert!(SpotifyAction::parse("spotify", Some("queue")).is_err());
        assert!(SpotifyAction::parse("spotify", Some("q   ")).is_err());
        assert!(
            SpotifyAction::parse("spotify", Some("queue daft punk")).is_ok()
        );
        // Great song, thank you Gemini.
        assert!(SpotifyAction::parse(
            "sp",
            Some("q https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT")
        )
        .is_ok());
    }
}
