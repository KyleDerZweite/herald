use crate::Id;
use anyhow::{Result, bail, ensure};
use rusqlite::{Connection, OpenFlags};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub struct Gateway {
    marker: PathBuf,
    ready: bool,
}
impl Gateway {
    pub fn new(db: &Path, app: Id) -> Result<Self> {
        let mut gateway = Self {
            marker: marker(db, app),
            ready: false,
        };
        gateway.disconnect()?;
        Ok(gateway)
    }
    pub fn connected(&mut self) -> Result<()> {
        self.ready = true;
        self.heartbeat()
    }
    pub fn heartbeat(&self) -> Result<()> {
        if self.ready {
            fs::write(&self.marker, [])?;
        }
        Ok(())
    }
    pub fn disconnect(&mut self) -> Result<()> {
        self.ready = false;
        if let Err(e) = fs::remove_file(&self.marker)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e.into());
        }
        Ok(())
    }
}
impl Drop for Gateway {
    fn drop(&mut self) {
        let _ = self.disconnect();
    }
}

fn marker(db: &Path, app: Id) -> PathBuf {
    db.with_added_extension(format!("{app}.ready"))
}

pub fn check(db: &Path, dir: &Path) -> Result<()> {
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.query_row("SELECT EXISTS(SELECT 1 FROM settings)", [], |_| Ok(()))?;
    let mut count = 0;
    for entry in crate::tokens::discover(dir)? {
        let app = match entry {
            crate::tokens::TokenEntry::Tenant(app) => app,
            crate::tokens::TokenEntry::Invalid { error, .. } => match error {
                crate::tokens::NameError::NotNumeric => bail!("invalid tenant file"),
                crate::tokens::NameError::NonCanonical => bail!("noncanonical tenant ID"),
            },
        };
        ensure!(
            fs::metadata(marker(db, app))?.modified()?.elapsed()? < Duration::from_secs(110),
            "stale gateway"
        );
        count += 1;
    }
    ensure!(count > 0, "no tenants");
    println!("healthy tenants={count}");
    Ok(())
}

#[test]
fn readiness_requires_all_gateways_and_a_database() -> Result<()> {
    let dir = PathBuf::from("target").join(format!("health-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let db = dir.join("state.sqlite");
    crate::open(&db)?;
    assert!(check(&db, &dir).is_err());
    let app = Id::new(1).unwrap();
    fs::write(dir.join("1.token"), [])?;
    let mut gateway = Gateway::new(&db, app)?;
    gateway.heartbeat()?;
    assert!(check(&db, &dir).is_err());
    gateway.connected()?;
    check(&db, &dir)?;
    fs::File::open(marker(&db, app))?.set_modified(std::time::UNIX_EPOCH)?;
    assert!(check(&db, &dir).is_err());
    gateway.heartbeat()?;
    check(&db, &dir)?;
    fs::write(dir.join("2.token"), [])?;
    assert!(check(&db, &dir).is_err());
    fs::remove_file(dir.join("2.token"))?;
    gateway.disconnect()?;
    assert!(check(&db, &dir).is_err());
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn rejects_noncanonical_token_filename() -> Result<()> {
    let dir = PathBuf::from("target").join(format!("health-bad-name-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let db = dir.join("state.sqlite");
    crate::open(&db)?;
    fs::write(dir.join("01.token"), [])?;

    let error = check(&db, &dir).unwrap_err();
    assert!(
        error.to_string().contains("noncanonical"),
        "expected a noncanonical tenant error, got {error}"
    );

    fs::remove_dir_all(dir)?;
    Ok(())
}
