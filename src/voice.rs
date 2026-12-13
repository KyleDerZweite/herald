use crate::{Id as App, open};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use twilight_http::Client;
use twilight_model::{
    application::interaction::{
        Interaction, InteractionData, application_command::CommandOptionValue as Value,
    },
    channel::{
        ChannelType,
        permission_overwrite::{PermissionOverwrite, PermissionOverwriteType},
    },
    guild::Permissions,
    id::{
        Id,
        marker::{ChannelMarker, GuildMarker, UserMarker},
    },
};

type Guild = Id<GuildMarker>;
type User = Id<UserMarker>;
type Channel = Id<ChannelMarker>;

pub fn hub(db: &Connection, app: App, guild: Guild, value: &str) -> Result<Option<Channel>> {
    let key = (app.to_string(), guild.to_string());
    match value {
        "get" => {}
        "off" => {
            db.execute(
                "DELETE FROM voice_hubs WHERE app=? AND guild=?",
                key.clone(),
            )?;
        }
        _ => {
            let channel = value.parse::<App>()?;
            db.execute(
                "INSERT OR REPLACE INTO voice_hubs VALUES (?,?,?)",
                params![key.0, key.1, channel.to_string()],
            )?;
        }
    }
    let value: Option<String> = db
        .query_row(
            "SELECT channel FROM voice_hubs WHERE app=? AND guild=?",
            key,
            |row| row.get(0),
        )
        .optional()?;
    Ok(value
        .map(|s| s.parse::<App>().map(Channel::from))
        .transpose()?)
}

pub enum Update {
    Snapshot(Guild, Vec<(User, Channel)>, Vec<Channel>),
    State(Guild, User, Option<Channel>, Option<String>),
    Forget(Guild),
    Reset,
    Online(bool),
}

#[derive(Default)]
struct State {
    members: HashMap<User, Channel>,
    rooms: HashMap<Channel, User>,
    empty: HashMap<Channel, Instant>,
}
impl State {
    fn expired(&mut self, now: Instant) -> Vec<Channel> {
        let mut due = vec![];
        for room in self.rooms.keys() {
            if self.members.values().any(|id| id == room) {
                self.empty.remove(room);
            } else if now.duration_since(*self.empty.entry(*room).or_insert(now))
                >= Duration::from_secs(30)
            {
                due.push(*room)
            }
        }
        due
    }
}
fn rooms(db: &Connection, app: App, g: Guild) -> Result<HashMap<Channel, User>> {
    let mut stmt = db.prepare("SELECT channel,owner FROM voice_rooms WHERE app=? AND guild=?")?;
    let mut map = HashMap::new();
    let mut rows = stmt.query([app.to_string(), g.to_string()])?;
    while let Some(row) = rows.next()? {
        map.insert(
            Channel::from(row.get::<_, String>(0)?.parse::<App>()?),
            User::from(row.get::<_, String>(1)?.parse::<App>()?),
        );
    }
    Ok(map)
}
fn forget(db: &Connection, app: App, g: Guild, c: Channel) -> Result<()> {
    db.execute(
        "DELETE FROM voice_rooms WHERE app=? AND guild=? AND channel=?",
        [app.to_string(), g.to_string(), c.to_string()],
    )?;
    Ok(())
}

pub fn worker(http: Arc<Client>, app: App, path: PathBuf) -> tokio::sync::mpsc::Sender<Update> {
    let (tx, mut rx) = tokio::sync::mpsc::channel(512);
    tokio::spawn(async move {
        let mut guilds = HashMap::<Guild, State>::new();
        let mut tick = tokio::time::interval(Duration::from_secs(10));
        let mut online = false;
        loop {
            let msg = tokio::select! {
                biased;
                msg=rx.recv()=>msg,
                _=tick.tick(), if online=>{
                    for (g,state) in &mut guilds{
                        for c in state.expired(Instant::now()){
                            if !rx.is_empty(){break}
                            if cleanup(&http,app,&path,*g,c).await.is_ok(){
                                state.rooms.remove(&c);
                                state.empty.remove(&c);
                            }else{eprintln!("tenant={app} voice cleanup failed");}
                        }
                    }
                    continue;
                }
            };
            let Some(msg) = msg else { break };
            match msg {
                Update::Online(connected) => {
                    online = connected;
                    continue;
                }
                Update::Reset => {
                    online = true;
                    guilds.clear();
                    continue;
                }
                _ => {}
            }
            if process(&http, app, &path, &mut guilds, msg).await.is_err() {
                eprintln!("tenant={app} voice update failed");
            }
        }
    });
    tx
}

async fn cleanup(http: &Client, app: App, path: &Path, g: Guild, c: Channel) -> Result<()> {
    if let Err(e) = http.delete_channel(c).await
        && !matches!(e.kind(),twilight_http::error::ErrorType::Response{status,..} if status.get()==404)
    {
        return Err(e.into());
    }
    forget(&open(path)?, app, g, c)
}

async fn process(
    http: &Client,
    app: App,
    path: &Path,
    guilds: &mut HashMap<Guild, State>,
    msg: Update,
) -> Result<()> {
    let (g, u, channel, name) = match msg {
        Update::Reset | Update::Online(_) => {
            guilds.clear();
            return Ok(());
        }
        Update::Forget(g) => {
            guilds.remove(&g);
            return Ok(());
        }
        Update::Snapshot(g, members, channels) => {
            let db = open(path)?;
            let mut state = State {
                members: members.into_iter().collect(),
                ..State::default()
            };
            for (c, u) in rooms(&db, app, g)? {
                if channels.contains(&c) {
                    state.rooms.insert(c, u);
                } else {
                    forget(&db, app, g, c)?;
                }
            }
            guilds.insert(g, state);
            return Ok(());
        }
        Update::State(g, u, c, name) => (g, u, c, name),
    };
    let Some(state) = guilds.get_mut(&g) else {
        return Ok(());
    };
    let previous = state.members.remove(&u);
    let Some(c) = channel else { return Ok(()) };
    state.members.insert(u, c);
    state.empty.remove(&c);
    let Some(name) = name else { return Ok(()) };
    if previous == channel || hub(&open(path)?, app, g, "get")? != Some(c) {
        return Ok(());
    }
    let room = if let Some((&room, _)) = state.rooms.iter().find(|(_, owner)| **owner == u) {
        room
    } else {
        ensure!(state.rooms.len() < 20, "room capacity");
        let lobby = http.channel(c).await?.model().await?;
        ensure!(
            lobby.guild_id == Some(g) && lobby.kind == ChannelType::GuildVoice,
            "invalid lobby"
        );
        let parent = lobby
            .parent_id
            .ok_or_else(|| anyhow::anyhow!("missing voice category"))?;
        let title = format!("{name}’s room");
        let room = http
            .create_guild_channel(g, &title)
            .kind(ChannelType::GuildVoice)
            .parent_id(parent)
            .await?
            .model()
            .await?
            .id;
        state.rooms.insert(room, u);
        open(path)?.execute(
            "INSERT INTO voice_rooms VALUES (?,?,?,?)",
            [
                app.to_string(),
                g.to_string(),
                room.to_string(),
                u.to_string(),
            ],
        )?;
        room
    };
    if http.user_voice_state(g, u).await?.model().await?.channel_id == Some(c) {
        http.update_guild_member(g, u)
            .channel_id(Some(room))
            .await?;
    }
    Ok(())
}

pub async fn manage(http: &Client, app: App, path: &Path, i: &Interaction) -> Result<String> {
    let Some(g) = i.guild_id else {
        return Ok("Use this in a server.".into());
    };
    let user = i
        .author()
        .ok_or_else(|| anyhow::anyhow!("missing user"))?
        .id;
    let Some((room, _)) = rooms(&open(path)?, app, g)?
        .into_iter()
        .find(|(_, owner)| *owner == user)
    else {
        return Ok("Join the Create a room voice channel to start a room.".into());
    };
    if http
        .user_voice_state(g, user)
        .await?
        .model()
        .await?
        .channel_id
        != Some(room)
    {
        return Ok("Join your room to change its settings.".into());
    }
    let Some(InteractionData::ApplicationCommand(cmd)) = &i.data else {
        unreachable!()
    };
    let mut edit = http.update_channel(room);
    let mut changed = false;
    let mut lock = None;
    for opt in &cmd.options {
        match (opt.name.as_str(), &opt.value) {
            ("name", Value::String(name)) if !name.trim().is_empty() => {
                edit = edit.name(name.trim());
                changed = true;
            }
            ("limit", Value::Integer(n)) if (0..=99).contains(n) => {
                edit = edit.user_limit(*n as u16);
                changed = true;
            }
            ("lock", Value::Boolean(v)) => lock = Some(*v),
            _ => return Ok("Check the room name and limit.".into()),
        }
    }
    if changed {
        edit.await?;
    }
    if let Some(locked) = lock {
        let channel = http.channel(room).await?.model().await?;
        let mut everyone = channel
            .permission_overwrites
            .unwrap_or_default()
            .into_iter()
            .find(|p| p.id.get() == g.get())
            .unwrap_or(PermissionOverwrite {
                allow: Permissions::empty(),
                deny: Permissions::empty(),
                kind: PermissionOverwriteType::Role,
                id: g.cast(),
            });
        everyone.deny.set(Permissions::CONNECT, locked);
        everyone.allow.remove(Permissions::CONNECT);
        use twilight_model::http::permission_overwrite as request;
        let overwrite = request::PermissionOverwrite {
            id: everyone.id,
            kind: request::PermissionOverwriteType::Role,
            allow: Some(everyone.allow),
            deny: Some(everyone.deny),
        };
        http.update_channel_permission(room, &overwrite).await?;
    }
    Ok(format!(
        "Your room · <#{room}>\nUse `/room` with name, limit or lock. Limit 0 removes the cap."
    ))
}

#[test]
fn cleanup_needs_continuous_vacancy() {
    let mut state = State::default();
    let room = Channel::new(1);
    let owner = User::new(2);
    state.rooms.insert(room, owner);
    let now = Instant::now();
    assert!(state.expired(now).is_empty());
    state.members.insert(owner, room);
    assert!(state.expired(now + Duration::from_secs(40)).is_empty());
    state.members.clear();
    assert!(state.expired(now + Duration::from_secs(41)).is_empty());
    assert_eq!(state.expired(now + Duration::from_secs(72)), vec![room]);
}

#[test]
fn scoped_hubs_and_ownership_survive_reopen() -> Result<()> {
    let path = PathBuf::from("target").join(format!("voice-{}.sqlite", std::process::id()));
    let app = App::new(1).unwrap();
    let other = App::new(2).unwrap();
    let guild = Guild::new(3);
    let db = open(&path)?;
    assert_eq!(hub(&db, app, guild, "4")?, Some(Channel::new(4)));
    assert!(hub(&db, other, guild, "get")?.is_none());
    assert!(hub(&db, app, Guild::new(9), "get")?.is_none());
    assert!(hub(&db, app, guild, "0").is_err());
    db.execute("INSERT INTO voice_rooms VALUES ('1','3','5','6')", [])?;
    drop(db);
    let db = open(&path)?;
    assert_eq!(rooms(&db, app, guild)?[&Channel::new(5)], User::new(6));
    assert!(rooms(&db, other, guild)?.is_empty());
    assert!(hub(&db, app, guild, "off")?.is_none());
    forget(&db, app, guild, Channel::new(5))?;
    assert!(rooms(&db, app, guild)?.is_empty());
    drop(db);
    std::fs::remove_file(path)?;
    Ok(())
}

#[cfg(test)]
mod tests;
