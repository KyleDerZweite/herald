use crate::{Id, card, open};
use anyhow::{Result, bail, ensure};
use rusqlite::{Connection, params};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};
use twilight_http::Client;
use twilight_model::{
    channel::{
        ChannelType,
        message::{AllowedMentions, Component, MessageFlags},
    },
    gateway::payload::incoming::MemberAdd,
    http::attachment::Attachment,
};

pub const DEFAULT: &str = "We're glad you're here. Say hello and make yourself at home.";
pub struct Settings {
    pub channel: Option<Id>,
    pub role: Option<Id>,
    pub message: String,
}

pub fn settings(
    db: &Connection,
    app: Id,
    guild: Id,
    change: Option<(&str, &str)>,
) -> Result<Settings> {
    let key = (app.to_string(), guild.to_string());
    if let Some((field, value)) = change {
        match field {
            "role" | "channel" if value != "off" => {
                value.parse::<Id>()?;
            }
            "message" => ensure!(
                !value.trim().is_empty() && value.encode_utf16().count() <= 500,
                "expected 1–500 characters"
            ),
            "role" | "channel" => {}
            _ => bail!("unknown setting"),
        }
        if field != "message" && value == "off" {
            db.execute(
                "DELETE FROM onboarding WHERE app=?1 AND guild=?2 AND field=?3",
                params![key.0, key.1, field],
            )?;
        } else {
            db.execute("INSERT INTO onboarding VALUES (?1,?2,?3,?4) ON CONFLICT(app,guild,field) DO UPDATE SET value=excluded.value",params![key.0,key.1,field,value])?;
        }
    }
    let mut cfg = Settings {
        channel: None,
        role: None,
        message: DEFAULT.into(),
    };
    let mut stmt = db.prepare("SELECT field,value FROM onboarding WHERE app=?1 AND guild=?2")?;
    let mut rows = stmt.query(key)?;
    while let Some(row) = rows.next()? {
        let value: String = row.get(1)?;
        match row.get::<_, String>(0)?.as_str() {
            "channel" => cfg.channel = Some(value.parse()?),
            "role" => cfg.role = Some(value.parse()?),
            "message" => cfg.message = value,
            _ => {}
        }
    }
    Ok(cfg)
}

pub fn components(user: u64, message: &str) -> Result<Vec<Component>> {
    Ok(serde_json::from_value(
        json!([{"type":17,"accent_color":5793266,"components":[
        {"type":12,"items":[{"media":{"url":"attachment://welcome.png"},"description":"Herald beneath a moonlit alpine sky"}]},
        {"type":10,"content":format!("### Welcome, <@{user}>!\n{message}")}
        ]}]),
    )?)
}

async fn welcome(http: &Client, member: &MemberAdd, channel: Id, message: &str) -> Result<()> {
    let target = http.channel(channel.into()).await?.model().await?;
    ensure!(
        target.guild_id == Some(member.guild_id) && target.kind == ChannelType::GuildText,
        "invalid welcome channel"
    );
    let name = member.user.name.clone();
    let data = tokio::task::spawn_blocking(move || card::render(&name)).await??;
    let file = Attachment::from_bytes("welcome.png".into(), data, 0);
    http.create_message(target.id)
        .flags(MessageFlags::IS_COMPONENTS_V2)
        .allowed_mentions(Some(&AllowedMentions::default()))
        .components(&components(member.user.id.get(), message)?)
        .attachments(&[file])
        .await?;
    Ok(())
}

async fn assign(http: &Client, member: &MemberAdd, role: Id) -> Result<()> {
    let roles = http.roles(member.guild_id).await?.model().await?;
    // Recheck at assignment time. A previously harmless role may have changed.
    ensure!(
        roles.iter().any(|r| r.id.get() == role.get()
            && role.get() != member.guild_id.get()
            && !r.managed
            && r.permissions.is_empty()),
        "unsafe role"
    );
    http.add_guild_member_role(member.guild_id, member.user.id, role.into())
        .await?;
    Ok(())
}

pub async fn join(http: Arc<Client>, app: Id, path: PathBuf, member: MemberAdd) -> Result<()> {
    if member.user.bot {
        return Ok(());
    }
    let guild = Id::new(member.guild_id.get()).unwrap();
    let cfg =
        tokio::task::spawn_blocking(move || settings(&open(&path)?, app, guild, None)).await??;
    tokio::join!(
        async {
            if let Some(channel) = cfg.channel
                && welcome(&http, &member, channel, &cfg.message)
                    .await
                    .is_err()
            {
                eprintln!("tenant={app} guild={guild} welcome failed");
            }
        },
        async {
            if let Some(role) = cfg.role
                && assign(&http, &member, role).await.is_err()
            {
                eprintln!("tenant={app} guild={guild} auto-role failed");
            }
        }
    );
    Ok(())
}
