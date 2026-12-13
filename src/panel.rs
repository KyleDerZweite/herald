use crate::{
    Id, config,
    onboarding::{self, settings},
};
use anyhow::{Result, bail};
use rusqlite::Connection;
use serde_json::json;
use twilight_model::{
    application::interaction::{
        Interaction, InteractionData, modal::ModalInteractionComponent as Input,
    },
    channel::message::{AllowedMentions, MessageFlags},
    guild::Permissions,
    http::{
        attachment::Attachment,
        interaction::{
            InteractionResponse as Response, InteractionResponseData as Data,
            InteractionResponseType as Kind,
        },
    },
};

fn private(text: &str) -> Response {
    Response {
        kind: Kind::ChannelMessageWithSource,
        data: Some(Data {
            content: Some(text.into()),
            flags: Some(MessageFlags::EPHEMERAL),
            ..Default::default()
        }),
    }
}

fn modal(text: &str) -> Result<Response> {
    Ok(Response {
        kind: Kind::Modal,
        data: Some(Data {
            title: Some("Welcome message".into()),
            custom_id: Some("welcome:save".into()),
            components: Some(serde_json::from_value(
                json!([{"type":18,"label":"Message below the card","description":"Discord Markdown is supported. Mentions will not ping.","component":{
                "type":4,"custom_id":"message","value":text,"style":2,"min_length":1,"max_length":500,"required":true
                }}]),
            )?),
            ..Default::default()
        }),
    })
}

pub fn handle(db: &Connection, app: Id, guild: Id, i: &Interaction) -> Result<Response> {
    let permissions = i
        .member
        .as_ref()
        .and_then(|m| m.permissions)
        .unwrap_or_else(Permissions::empty);
    let admin = permissions.contains(Permissions::ADMINISTRATOR);
    if !admin && !permissions.contains(Permissions::MANAGE_GUILD) {
        return Ok(private("Manage Server is required."));
    }
    let mut lookup = None;
    let mut change = None;
    let update = match i.data.as_ref() {
        Some(InteractionData::ApplicationCommand(c)) if c.name == "config" => false,
        Some(InteractionData::MessageComponent(c)) => {
            match c.custom_id.as_str() {
                "lookup:on" => lookup = Some(true),
                "lookup:off" => lookup = Some(false),
                "welcome:preview" => {
                    let user = i
                        .author()
                        .ok_or_else(|| anyhow::anyhow!("missing author"))?;
                    let cfg = settings(db, app, guild, None)?;
                    return Ok(Response {
                        kind: Kind::ChannelMessageWithSource,
                        data: Some(Data {
                            flags: Some(MessageFlags::EPHEMERAL | MessageFlags::IS_COMPONENTS_V2),
                            allowed_mentions: Some(AllowedMentions::default()),
                            components: Some(onboarding::components(user.id.get(), &cfg.message)?),
                            attachments: Some(vec![Attachment::from_bytes(
                                "welcome.png".into(),
                                crate::card::render(&user.name)?,
                                0,
                            )]),
                            ..Default::default()
                        }),
                    });
                }
                _ if !admin => return Ok(private("Only administrators can change onboarding.")),
                "welcome:edit" => return modal(&settings(db, app, guild, None)?.message),
                "welcome:channel" | "welcome:role" => {
                    let field = if c.custom_id == "welcome:role" {
                        "role"
                    } else {
                        "channel"
                    };
                    let value = match c.values.as_slice() {
                        [] => "off",
                        [v] => v.as_str(),
                        _ => bail!("invalid selection"),
                    };
                    if field == "role" && value != "off" {
                        let id = value.parse::<Id>()?;
                        if id == guild
                            || c.resolved
                                .as_ref()
                                .and_then(|r| r.roles.get(&id.into()))
                                .is_some_and(|r| r.managed || !r.permissions.is_empty())
                        {
                            return Ok(private(
                                "Choose an unmanaged role with no server permissions.",
                            ));
                        }
                    }
                    change = Some((field, value));
                }
                _ => return Ok(private("Unknown action. Reopen /config.")),
            }
            true
        }
        Some(InteractionData::ModalSubmit(m)) if admin && m.custom_id == "welcome:save" => {
            let [Input::Label(label)] = m.components.as_slice() else {
                bail!("expected a label")
            };
            let Input::TextInput(text) = label.component.as_ref() else {
                bail!("expected text")
            };
            if text.custom_id != "message" {
                bail!("unknown field")
            }
            change = Some(("message", text.value.as_str()));
            true
        }
        _ => return Ok(private("Action unavailable. Reopen /config.")),
    };
    let enabled = config(db, app, guild, lookup)?;
    let cfg = settings(db, app, guild, change)?;
    let channel = cfg
        .channel
        .map_or("Off".to_owned(), |id| format!("<#{id}>"));
    let role = cfg.role.map_or("Off".to_owned(), |id| format!("<@&{id}>"));
    let mut items = vec![
        json!({"type":10,"content":format!("## Herald　·　Server settings\n-# Changes apply immediately on this server.\n### New members\nWelcome channel　**{channel}**\nAuto-role　**{role}**")}),
    ];
    if admin {
        items.extend([
 json!({"type":1,"components":[{"type":8,"custom_id":"welcome:channel","channel_types":[0],"placeholder":"Choose a welcome channel","min_values":0,"max_values":1,"disabled":false,"default_values":cfg.channel.map(|id|vec![json!({"id":id.to_string(),"type":"channel"})]).unwrap_or_default()}]}),
 json!({"type":1,"components":[{"type":6,"custom_id":"welcome:role","placeholder":"Choose a starter role","min_values":0,"max_values":1,"disabled":false,"default_values":cfg.role.map(|id|vec![json!({"id":id.to_string(),"type":"role"})]).unwrap_or_default()}]}),
 json!({"type":10,"content":"-# Choose a role with no server permissions. Clear a selection to turn it off."})
 ]);
    }
    items.extend([
 json!({"type":1,"components":[{"type":2,"custom_id":"welcome:preview","style":1,"label":"Preview card","disabled":false},{"type":2,"custom_id":"welcome:edit","style":2,"label":"Edit message","disabled":!admin}]}),
 json!({"type":14,"divider":true,"spacing":1}),
 json!({"type":10,"content":format!("### User lookup　·　{}\n-# Members can find a user ID from the Apps menu.",if enabled{"On"}else{"Off"})}),
 json!({"type":1,"components":[{"type":2,"custom_id":if enabled{"lookup:off"}else{"lookup:on"},"style":2,"label":if enabled{"Disable lookup"}else{"Enable lookup"},"disabled":false}]})
 ]);
    Ok(Response {
        kind: if update {
            Kind::UpdateMessage
        } else {
            Kind::ChannelMessageWithSource
        },
        data: Some(Data {
            flags: Some(if update {
                MessageFlags::IS_COMPONENTS_V2
            } else {
                MessageFlags::IS_COMPONENTS_V2 | MessageFlags::EPHEMERAL
            }),
            allowed_mentions: Some(AllowedMentions::default()),
            components: Some(serde_json::from_value(
                json!([{"type":17,"accent_color":5793266,"components":items}]),
            )?),
            ..Default::default()
        }),
    })
}

#[test]
fn admin_controls_share_state_and_recheck_permissions() -> Result<()> {
    let app = Id::new(1).unwrap();
    let guild = Id::new(2).unwrap();
    let db = crate::open(std::path::Path::new(":memory:"))?;
    let mut payload = json!({
    "id":"3","application_id":"1","type":3,"token":"fixture","guild_id":"2",
    "attachment_size_limit":1024,"authorizing_integration_owners":{"0":"2"},
    "member":{"permissions":"8","roles":[],"deaf":false,"mute":false,"flags":0},
    "data":{"component_type":8,"custom_id":"welcome:channel","values":["42"]}
    });
    let run = |value: &serde_json::Value| -> Result<Response> {
        handle(&db, app, guild, &serde_json::from_value(value.clone())?)
    };
    let panel = run(&payload)?.data.unwrap();
    assert!(
        panel
            .flags
            .unwrap()
            .contains(MessageFlags::IS_COMPONENTS_V2)
    );
    assert!(panel.content.is_none());
    assert_eq!(settings(&db, app, guild, None)?.channel.unwrap().get(), 42);
    assert!(settings(&db, guild, app, None)?.channel.is_none());
    payload["data"] = json!({"component_type":6,"custom_id":"welcome:role","values":["55"]});
    run(&payload)?;
    assert_eq!(settings(&db, app, guild, None)?.role.unwrap().get(), 55);
    payload["data"] = json!({"component_type":2,"custom_id":"welcome:edit"});
    assert_eq!(run(&payload)?.kind, Kind::Modal);
    payload["type"] = json!(5);
    payload["data"] = json!({"custom_id":"welcome:save","components":[{"id":1,"type":18,"component":{"id":2,"type":4,"custom_id":"message","value":"**Hello**"}}]});
    payload["member"]["permissions"] = json!("32");
    run(&payload)?;
    assert_eq!(
        settings(&db, app, guild, None)?.message,
        onboarding::DEFAULT
    );
    payload["member"]["permissions"] = json!("8");
    run(&payload)?;
    assert_eq!(settings(&db, app, guild, None)?.message, "**Hello**");
    assert!(settings(&db, app, guild, Some(("message", &"x".repeat(501)))).is_err());
    assert!(
        settings(&db, app, guild, Some(("role", "off")))?
            .role
            .is_none()
    );
    let card = serde_json::to_value(onboarding::components(99, "Welcome!")?)?;
    assert_eq!(
        card[0]["components"][0]["items"][0]["media"]["url"],
        "attachment://welcome.png"
    );
    Ok(())
}
