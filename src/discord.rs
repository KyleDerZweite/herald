use crate::{Id, config, open};
use anyhow::{Result, bail, ensure};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};
use tokio::sync::{Semaphore, mpsc};
use twilight_gateway::{Event, EventTypeFlags, Intents, Shard, ShardId, StreamExt};
use twilight_http::Client;
use twilight_model::{
    application::{
        command::Command,
        interaction::{Interaction, InteractionData},
    },
    channel::message::{
        Component, MessageFlags,
        component::{ActionRow, Button, ButtonStyle},
    },
    guild::Permissions,
    http::interaction::{InteractionResponse, InteractionResponseData, InteractionResponseType},
};

fn commands() -> Result<Vec<Command>> {
    Ok(serde_json::from_value(json!([
    {"name":"config","description":"Manage Herald for this server","version":"1","type":1,"contexts":[0],"integration_types":[0],"default_member_permissions":Permissions::MANAGE_GUILD.bits().to_string()},
    {"name":"Show user ID","description":"","version":"1","type":2,"contexts":[0],"integration_types":[0]},
    {"name":"about","description":"Identify this Herald instance","version":"1","type":1,"contexts":[0,1,2],"integration_types":[0,1]}
    ]))?)
}

async fn client(app: Id, token: String) -> Result<Client> {
    let http = Client::new(token);
    ensure!(
        http.current_user_application()
            .await?
            .model()
            .await?
            .id
            .get()
            == app.get(),
        "wrong application"
    );
    Ok(http)
}

pub async fn register(app: Id, token: String) -> Result<()> {
    let http = client(app, token).await?;
    http.interaction(app.into())
        .set_global_commands(&commands()?)
        .await?;
    Ok(())
}

pub async fn serve(app: Id, token: String, db: PathBuf) -> Result<()> {
    let http = Arc::new(client(app, token.clone()).await?);
    let mut shard = Shard::new(ShardId::ONE, token, Intents::GUILDS);
    let slots = Arc::new(Semaphore::new(32));
    // Observers get only event categories. Never forward interaction tokens.
    let (audit, mut events) = mpsc::channel::<&'static str>(128);
    tokio::spawn(async move {
        while let Some(kind) = events.recv().await {
            eprintln!("tenant={app} interaction={kind}");
        }
    });
    while let Some(event) = shard
        .next_event(EventTypeFlags::INTERACTION_CREATE | EventTypeFlags::READY)
        .await
    {
        let i = match event {
            Ok(Event::Ready(_)) => {
                eprintln!("tenant={app} ready");
                continue;
            }
            Ok(Event::InteractionCreate(i)) if i.application_id.get() == app.get() => i.0,
            Err(_) => {
                eprintln!("tenant={app} gateway error");
                continue;
            }
            _ => continue,
        };
        let _ = audit.try_send(
            if matches!(i.data, Some(InteractionData::MessageComponent(_))) {
                "component"
            } else {
                "command"
            },
        );
        let Ok(permit) = slots.clone().try_acquire_owned() else {
            eprintln!("tenant={app} overloaded");
            continue;
        };
        let http = http.clone();
        let db = db.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let id = i.id;
            let token = i.token.clone();
            let response = tokio::task::spawn_blocking(move || respond(app, &db, &i)).await;
            let reply = match response {
                Ok(Ok(reply)) => reply,
                _ => reply("Could not load or save settings.", None, false),
            };
            if http
                .interaction(app.into())
                .create_response(id, &token, &reply)
                .await
                .is_err()
            {
                eprintln!("tenant={app} response failed");
            }
        });
    }
    bail!("gateway closed")
}

fn respond(app: Id, path: &std::path::Path, i: &Interaction) -> Result<InteractionResponse> {
    let data = i.data.as_ref();
    if matches!(data,Some(InteractionData::ApplicationCommand(c)) if c.name=="about") {
        return Ok(reply(&format!("Herald · application {app}"), None, false));
    }
    let Some(guild) = i.guild_id else {
        return Ok(reply("Use this in a server.", None, false));
    };
    let guild = Id::new(guild.get()).unwrap();
    let set = match data {
        Some(InteractionData::ApplicationCommand(c)) if c.name == "Show user ID" => {
            let text = if config(&open(path)?, app, guild, None)? {
                format!(
                    "User ID: {}",
                    c.target_id
                        .ok_or_else(|| anyhow::anyhow!("missing target"))?
                )
            } else {
                "User lookup is disabled on this server.".into()
            };
            return Ok(reply(&text, None, false));
        }
        Some(InteractionData::ApplicationCommand(c)) if c.name == "config" => None,
        Some(InteractionData::MessageComponent(c)) if c.custom_id == "lookup:on" => Some(true),
        Some(InteractionData::MessageComponent(c)) if c.custom_id == "lookup:off" => Some(false),
        _ => return Ok(reply("Unknown action.", None, false)),
    };
    let permissions = i
        .member
        .as_ref()
        .and_then(|m| m.permissions)
        .unwrap_or_else(Permissions::empty);
    if !permissions.intersects(Permissions::MANAGE_GUILD | Permissions::ADMINISTRATOR) {
        return Ok(reply("Manage Server is required.", None, false));
    }
    let enabled = config(&open(path)?, app, guild, set)?;
    Ok(reply(
        if enabled {
            "User lookup is on."
        } else {
            "User lookup is off."
        },
        Some(enabled),
        set.is_some(),
    ))
}

fn reply(text: &str, panel: Option<bool>, update: bool) -> InteractionResponse {
    let components = panel.map(|enabled| {
        vec![Component::ActionRow(ActionRow {
            id: None,
            components: vec![Component::Button(Button {
                id: None,
                custom_id: Some(if enabled { "lookup:off" } else { "lookup:on" }.into()),
                label: Some(
                    if enabled {
                        "Disable user lookup"
                    } else {
                        "Enable user lookup"
                    }
                    .into(),
                ),
                disabled: false,
                emoji: None,
                sku_id: None,
                url: None,
                style: ButtonStyle::Primary,
            })],
        })]
    });
    InteractionResponse {
        kind: if update {
            InteractionResponseType::UpdateMessage
        } else {
            InteractionResponseType::ChannelMessageWithSource
        },
        data: Some(InteractionResponseData {
            content: Some(text.into()),
            components,
            flags: (!update).then_some(MessageFlags::EPHEMERAL),
            ..Default::default()
        }),
    }
}

#[test]
fn registration_scopes() {
    let commands = commands().unwrap();
    let payload = serde_json::to_value(commands).unwrap();
    assert_eq!(payload[0]["default_member_permissions"], "32");
    assert_eq!(payload[0]["integration_types"], json!([0]));
    assert_eq!(payload[2]["integration_types"], json!([0, 1]));
}

#[test]
fn button_rechecks_permissions_and_shares_cli_state() -> Result<()> {
    let app = Id::new(1).unwrap();
    let guild = Id::new(2).unwrap();
    let dir = std::env::current_dir()?
        .join("target")
        .join(format!("herald-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("settings.sqlite");
    let db = open(&path)?;
    config(&db, app, guild, Some(false))?;
    let mut i: Interaction = serde_json::from_value(json!({
    "id":"3","application_id":"1","type":3,"token":"fixture","guild_id":"2",
    "attachment_size_limit":1024,"authorizing_integration_owners":{"0":"2"},
    "member":{"permissions":"32","roles":[],"deaf":false,"mute":false,"flags":0},
    "data":{"component_type":2,"custom_id":"lookup:on"}
    }))?;
    let result = respond(app, &path, &i)?;
    assert_eq!(result.kind, InteractionResponseType::UpdateMessage);
    assert!(config(&db, app, guild, None)?);
    config(&db, app, guild, Some(false))?;
    i.member.as_mut().unwrap().permissions = None;
    let denied = respond(app, &path, &i)?.data.unwrap();
    assert_eq!(denied.flags, Some(MessageFlags::EPHEMERAL));
    assert!(!config(&db, app, guild, None)?);
    i.kind = twilight_model::application::interaction::InteractionType::ApplicationCommand;
    i.data = Some(InteractionData::ApplicationCommand(serde_json::from_value(
        json!({"id":"5","name":"Show user ID","type":2,"target_id":"99"}),
    )?));
    assert!(
        respond(app, &path, &i)?
            .data
            .unwrap()
            .content
            .unwrap()
            .contains("disabled")
    );
    config(&db, app, guild, Some(true))?;
    assert_eq!(
        respond(app, &path, &i)?.data.unwrap().content.as_deref(),
        Some("User ID: 99")
    );
    drop(db);
    std::fs::remove_file(path)?;
    std::fs::remove_dir(dir)?;
    Ok(())
}
