use crate::voice::{self, Update};
use crate::{Id, config, open};
use anyhow::{Result, bail, ensure};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};
use tokio::sync::{Semaphore, mpsc};
use twilight_gateway::{Event, EventTypeFlags, Intents, Shard, ShardId, StreamExt};
use twilight_http::Client;
use twilight_model::gateway::payload::incoming::GuildCreate;
use twilight_model::{
    application::{
        command::Command,
        interaction::{Interaction, InteractionData},
    },
    channel::message::MessageFlags,
    guild::Permissions,
    http::interaction::{InteractionResponse, InteractionResponseData, InteractionResponseType},
};

fn commands(user_install: bool) -> Result<Vec<Command>> {
    let (contexts, installations) = if user_install {
        (vec![0, 1, 2], vec![0, 1])
    } else {
        (vec![0, 1], vec![0])
    };
    Ok(serde_json::from_value(json!([
       {"name":"config","description":"Manage Herald for this server","version":"1","type":1,"contexts":[0],"integration_types":[0],"default_member_permissions":Permissions::MANAGE_GUILD.bits().to_string()},
       {"name":"Show user ID","description":"","version":"1","type":2,"contexts":[0],"integration_types":[0]},
       {"name":"about","description":"Identify this Herald instance","version":"1","type":1,"contexts":contexts,"integration_types":installations},
    {"name":"room","description":"Manage your temporary voice room","version":"1","type":1,"contexts":[0],"integration_types":[0],"options":[
    {"type":3,"name":"name","description":"New room name","min_length":1,"max_length":60},
    {"type":4,"name":"limit","description":"Maximum members (0 for unlimited)","min_value":0,"max_value":99},
    {"type":5,"name":"lock","description":"Block new connections for @everyone"}]}
       ]))?)
}

async fn client(app: Id, token: String) -> Result<(Client, bool)> {
    let http = Client::new(token);
    let info = http.current_user_application().await?.model().await?;
    ensure!(info.id.get() == app.get(), "wrong application");
    let user_install = info
        .integration_types_config
        .is_some_and(|cfg| cfg.user.is_some());
    Ok((http, user_install))
}

pub async fn register(app: Id, token: String) -> Result<()> {
    let (http, user_install) = client(app, token).await?;
    let commands = commands(user_install)?;
    let api = http.interaction(app.into());
    let existing = api.global_commands().await?.model().await?;
    ensure!(
        existing.iter().all(|current| commands
            .iter()
            .any(|c| c.name == current.name && c.kind == current.kind)),
        "unrelated commands exist"
    );
    api.set_global_commands(&commands).await?;
    Ok(())
}

pub async fn serve(app: Id, token: String, db: PathBuf) -> Result<()> {
    let mut gateway = crate::health::Gateway::new(&db, app)?;
    let http = Arc::new(client(app, token.clone()).await?.0);
    let mut shard = Shard::new(
        ShardId::ONE,
        token,
        Intents::GUILDS | Intents::GUILD_MEMBERS | Intents::GUILD_VOICE_STATES,
    );
    let voice = voice::worker(http.clone(), app, db.clone());
    let (joins, mut pending) = mpsc::channel(128);
    let worker_http = http.clone();
    let worker_db = db.clone();
    tokio::spawn(async move {
        let permits = Arc::new(Semaphore::new(4));
        while let Some(member) = pending.recv().await {
            let Ok(permit) = permits.clone().acquire_owned().await else {
                break;
            };
            let http = worker_http.clone();
            let db = worker_db.clone();
            tokio::spawn(async move {
                let _permit = permit;
                if crate::onboarding::join(http, app, db, member)
                    .await
                    .is_err()
                {
                    eprintln!("tenant={app} onboarding settings unavailable");
                }
            });
        }
    });
    let slots = Arc::new(Semaphore::new(32));
    // Observers get only event categories. Never forward interaction tokens.
    let (audit, mut events) = mpsc::channel::<&'static str>(128);
    tokio::spawn(async move {
        while let Some(kind) = events.recv().await {
            eprintln!("tenant={app} interaction={kind}");
        }
    });
    while let Some(event) = shard
        .next_event(
            EventTypeFlags::INTERACTION_CREATE
                | EventTypeFlags::READY
                | EventTypeFlags::MEMBER_ADD
                | EventTypeFlags::GATEWAY_HEARTBEAT_ACK
                | EventTypeFlags::RESUMED
                | EventTypeFlags::GUILD_CREATE
                | EventTypeFlags::GUILD_DELETE
                | EventTypeFlags::VOICE_STATE_UPDATE,
        )
        .await
    {
        let i = match event {
            Ok(Event::GuildCreate(guild)) => {
                if let GuildCreate::Available(g) = *guild {
                    voice
                        .send(Update::Snapshot(
                            g.id,
                            g.voice_states
                                .iter()
                                .filter_map(|s| Some((s.user_id, s.channel_id?)))
                                .collect(),
                            g.channels.iter().map(|c| c.id).collect(),
                        ))
                        .await?;
                }
                continue;
            }
            Ok(Event::GuildDelete(g)) => {
                voice.send(Update::Forget(g.id)).await?;
                continue;
            }
            Ok(Event::VoiceStateUpdate(v)) => {
                let v = v.0;
                if let Some(g) = v.guild_id {
                    let name = v.member.filter(|m| !m.user.bot).map(|m| m.user.name);
                    voice
                        .send(Update::State(g, v.user_id, v.channel_id, name))
                        .await?;
                }
                continue;
            }
            Ok(Event::MemberAdd(member)) => {
                if !member.user.bot && joins.try_send(*member).is_err() {
                    eprintln!("tenant={app} join queue full or unavailable");
                }
                continue;
            }
            Ok(Event::GatewayHeartbeatAck) => {
                gateway.heartbeat()?;
                continue;
            }
            Ok(Event::GatewayClose(_)) => {
                voice.send(Update::Online(false)).await?;
                gateway.disconnect()?;
                continue;
            }
            Ok(Event::Ready(_)) => {
                voice.send(Update::Reset).await?;
                gateway.connected()?;
                eprintln!("tenant={app} ready");
                continue;
            }
            Ok(Event::Resumed) => {
                voice.send(Update::Online(true)).await?;
                gateway.connected()?;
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
            if matches!(&i.data,Some(InteractionData::ApplicationCommand(c)) if c.name=="room") {
                let text=voice::manage(&http,app,&db,&i).await.unwrap_or_else(|_|"Could not update the room. Make sure you are connected and try again shortly.".into());
                if http
                    .interaction(app.into())
                    .create_response(id, &token, &reply(&text))
                    .await
                    .is_err()
                {
                    eprintln!("tenant={app} room response failed");
                }
                return;
            }
            let response = tokio::task::spawn_blocking(move || respond(app, &db, &i)).await;
            let reply = match response {
                Ok(Ok(reply)) => reply,
                _ => reply("Could not load or save settings."),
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
        return Ok(reply(&format!("Herald · application {app}")));
    }
    let Some(guild) = i.guild_id else {
        return Ok(reply("Use this in a server."));
    };
    let guild = Id::new(guild.get()).unwrap();
    if let Some(InteractionData::ApplicationCommand(c)) = data
        && c.name == "Show user ID"
    {
        let text = if config(&open(path)?, app, guild, None)? {
            format!(
                "User ID: {}",
                c.target_id
                    .ok_or_else(|| anyhow::anyhow!("missing target"))?
            )
        } else {
            "User lookup is disabled on this server.".into()
        };
        return Ok(reply(&text));
    }
    crate::panel::handle(&open(path)?, app, guild, i)
}

fn reply(text: &str) -> InteractionResponse {
    InteractionResponse {
        kind: InteractionResponseType::ChannelMessageWithSource,
        data: Some(InteractionResponseData {
            content: Some(text.into()),
            flags: Some(MessageFlags::EPHEMERAL),
            ..Default::default()
        }),
    }
}

#[test]
fn registration_scopes() {
    let guild = serde_json::to_value(commands(false).unwrap()).unwrap();
    assert_eq!(guild[2]["integration_types"], json!([0]));
    assert_eq!(guild[2]["contexts"], json!([0, 1]));
    let commands = commands(true).unwrap();
    let payload = serde_json::to_value(commands).unwrap();
    assert_eq!(payload[0]["default_member_permissions"], "32");
    assert_eq!(payload[0]["integration_types"], json!([0]));
    assert_eq!(payload[2]["integration_types"], json!([0, 1]));
    assert_eq!(payload[3]["name"], "room");
    assert_eq!(payload[3]["options"][1]["max_value"], 99);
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
