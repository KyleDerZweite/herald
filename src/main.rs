mod card;
mod discord;
mod health;
mod onboarding;
mod panel;
mod tokens;
mod voice;
use anyhow::{Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    env, fs,
    num::NonZeroU64 as Id,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::task::JoinSet;

fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_millis(500))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS settings (
 app TEXT NOT NULL, guild TEXT NOT NULL, lookup INTEGER NOT NULL,
 PRIMARY KEY(app,guild));
 CREATE TABLE IF NOT EXISTS onboarding (
 app TEXT NOT NULL, guild TEXT NOT NULL, field TEXT NOT NULL, value TEXT NOT NULL,
 PRIMARY KEY(app,guild,field));
 CREATE TABLE IF NOT EXISTS voice_hubs (app TEXT,guild TEXT,channel TEXT,PRIMARY KEY(app,guild));
 CREATE TABLE IF NOT EXISTS voice_rooms (app TEXT,guild TEXT,channel TEXT,owner TEXT,PRIMARY KEY(app,guild,channel),UNIQUE(app,guild,owner))",
    )?;
    Ok(conn)
}

fn config(db: &Connection, app: Id, guild: Id, set: Option<bool>) -> Result<bool> {
    let key = (app.to_string(), guild.to_string());
    if let Some(value) = set {
        db.execute(
            "INSERT INTO settings VALUES (?1,?2,?3)
 ON CONFLICT(app,guild) DO UPDATE SET lookup=excluded.lookup",
            params![key.0, key.1, value],
        )?;
        return Ok(value);
    }
    Ok(db
        .query_row(
            "SELECT lookup FROM settings WHERE app=?1 AND guild=?2",
            key,
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(false))
}

fn token(dir: &Path, id: Id) -> Result<String> {
    let raw = fs::read_to_string(dir.join(format!("{id}.token")))?;
    let value = raw.trim();
    ensure!(
        !value.is_empty() && !value.chars().any(char::is_whitespace),
        "invalid token file"
    );
    Ok(value.into())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    if let [cmd, name, path] = args.as_slice()
        && cmd == "card"
    {
        fs::write(path, card::render(name)?)?;
        return Ok(());
    }
    let db =
        PathBuf::from(env::var_os("HERALD_DB").unwrap_or_else(|| ".herald/state.sqlite".into()));
    let dir =
        PathBuf::from(env::var_os("HERALD_TOKENS").unwrap_or_else(|| ".herald/tokens".into()));
    if args == ["health"] {
        return health::check(&db, &dir);
    }
    if let Some(parent) = db.parent() {
        fs::create_dir_all(parent)?;
    }
    if let [cmd, app, guild, value] = args.as_slice()
        && cmd == "voice"
    {
        let channel = voice::hub(
            &open(&db)?,
            app.parse()?,
            guild.parse::<Id>()?.into(),
            value,
        )?;
        println!(
            "{}",
            serde_json::json!({"channel":channel.map(|v|v.to_string())})
        );
        return Ok(());
    }
    if let [cmd, app, guild, action] = args.as_slice()
        && cmd == "config"
    {
        let set = match action.as_str() {
            "get" => None,
            "on" => Some(true),
            "off" => Some(false),
            _ => bail!("expected get, on or off"),
        };
        let enabled = config(&open(&db)?, app.parse()?, guild.parse()?, set)?;
        println!(
            "{}",
            serde_json::json!({"application":app,"guild":guild,"lookup":enabled})
        );
        return Ok(());
    }
    if let [cmd, app, guild, rest @ ..] = args.as_slice()
        && cmd == "welcome"
    {
        let change = match rest {
            [get] if get == "get" => None,
            [field, value] => Some((field.as_str(), value.as_str())),
            _ => bail!("expected get | channel ID|off | role ID|off | message TEXT"),
        };
        let cfg = onboarding::settings(&open(&db)?, app.parse()?, guild.parse()?, change)?;
        println!(
            "{}",
            serde_json::json!({"application":app,"guild":guild,"channel":cfg.channel.map(|v|v.to_string()),"role":cfg.role.map(|v|v.to_string()),"message":cfg.message})
        );
        return Ok(());
    }
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .ok();
    match args.as_slice() {
        [cmd, id] if cmd == "register" => {
            let app = id.parse()?;
            discord::register(app, token(&dir, app)?)
                .await
                .map_err(|_| {
                    anyhow::anyhow!(
                        "registration failed for {app}, check token, installation contexts and unrelated global commands"
                    )
                })
        }
        [cmd] if cmd == "serve" => {
            open(&db)?;
            let mut tasks = JoinSet::new();
            for entry in tokens::discover(&dir)? {
                let app = match entry {
                    tokens::TokenEntry::Tenant(app) => app,
                    tokens::TokenEntry::Invalid { path, error } => {
                        let reason = match error {
                            tokens::NameError::NotNumeric => {
                                "filename is not a numeric application ID"
                            }
                            tokens::NameError::NonCanonical => {
                                "application ID is not canonical; rename to <application-id>.token"
                            }
                        };
                        eprintln!("Ignoring token file {}: {reason}", path.display());
                        continue;
                    }
                };
                let db = db.clone();
                let dir = dir.clone();
                tasks.spawn(async move {
                    if run(app, &dir, db).await.is_err() {
                        eprintln!("Tenant {app} stopped. Check credentials and gateway access.");
                    }
                });
            }
            ensure!(!tasks.is_empty(), "no tenant token files found");
            supervise(tasks).await
        }
        _ => bail!(
            "usage: herald config APP GUILD get|on|off | welcome APP GUILD get|channel|role|message [VALUE] | voice APP GUILD get|off|CHANNEL | card NAME PATH | register APP | health | serve"
        ),
    }
}

async fn supervise(mut tasks: JoinSet<()>) -> Result<()> {
    loop {
        tokio::select! {
            result = tokio::signal::ctrl_c() => return Ok(result?),
            finished = tasks.join_next() => match finished {
                Some(Ok(())) => (),
                Some(Err(_)) => eprintln!("Tenant task failed"),
                None => bail!("all tenants stopped"),
            }
        }
    }
}

async fn run(app: Id, dir: &Path, db: PathBuf) -> Result<()> {
    discord::serve(app, token(dir, app)?, db).await
}

#[test]
fn config_is_scoped_and_reversible() {
    let db = open(Path::new(":memory:")).unwrap();
    let (a, b) = (Id::new(1).unwrap(), Id::new(2).unwrap());
    config(&db, a, a, Some(true)).unwrap();
    assert!(config(&db, a, a, None).unwrap());
    assert!(!config(&db, b, a, None).unwrap());
    assert!(!config(&db, a, b, None).unwrap());
    config(&db, a, a, Some(false)).unwrap();
    assert!(!config(&db, a, a, None).unwrap());
}
