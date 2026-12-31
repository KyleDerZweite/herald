//! Discovery and naming rules for per-tenant token files.
//!
//! A token file is a `*.token` entry whose stem is the decimal application ID,
//! for example `1234567890.token`. Both the gateway process and the health
//! check classify the same directory so they cannot disagree about which
//! tenants are configured.

use crate::Id;
use anyhow::Result;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Why a `*.token` file cannot identify a tenant.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NameError {
    /// The file stem is not a positive decimal application ID.
    NotNumeric,
    /// The stem parses, but the filename is not the canonical decimal form
    /// (for example `01.token` instead of `1.token`).
    NonCanonical,
}

/// A classified `*.token` entry in the tokens directory.
pub(crate) enum TokenEntry {
    /// A canonical `<application-id>.token` file for a tenant.
    Tenant(Id),
    /// A `*.token` file that does not map to a tenant.
    Invalid { path: PathBuf, error: NameError },
}

/// Classify one path by its filename.
///
/// Returns `None` for entries that are not `*.token` files. The check is
/// purely lexical and does not inspect the file contents.
pub(crate) fn classify(path: &Path, dir: &Path) -> Option<TokenEntry> {
    if path
        .extension()
        .is_none_or(|extension| extension != "token")
    {
        return None;
    }
    let Some(app) = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(|stem| stem.parse::<Id>().ok())
    else {
        return Some(TokenEntry::Invalid {
            path: path.to_path_buf(),
            error: NameError::NotNumeric,
        });
    };
    if path != dir.join(format!("{app}.token")) {
        return Some(TokenEntry::Invalid {
            path: path.to_path_buf(),
            error: NameError::NonCanonical,
        });
    }
    Some(TokenEntry::Tenant(app))
}

/// List and classify every `*.token` entry in `dir`.
pub(crate) fn discover(dir: &Path) -> Result<Vec<TokenEntry>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if let Some(entry) = classify(&path, dir) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_canonical_numeric_names() {
        let dir = Path::new("/srv/herald/tokens");
        let entry = classify(Path::new("/srv/herald/tokens/7.token"), dir);
        assert!(matches!(entry, Some(TokenEntry::Tenant(app)) if app.get() == 7));
    }

    #[test]
    fn rejects_non_numeric_and_non_canonical_names() {
        let dir = Path::new("/srv/herald/tokens");

        let bad_name = classify(Path::new("/srv/herald/tokens/example.token"), dir);
        assert!(matches!(
            bad_name,
            Some(TokenEntry::Invalid {
                error: NameError::NotNumeric,
                ..
            })
        ));

        let leading_zero = classify(Path::new("/srv/herald/tokens/07.token"), dir);
        assert!(matches!(
            leading_zero,
            Some(TokenEntry::Invalid {
                error: NameError::NonCanonical,
                ..
            })
        ));
    }

    #[test]
    fn ignores_entries_that_are_not_token_files() {
        let dir = Path::new("/srv/herald/tokens");
        for name in ["notes.txt", "7.txt", "7.token.bak", ".token"] {
            assert!(
                classify(&dir.join(name), dir).is_none(),
                "{name} should be ignored"
            );
        }
    }

    #[test]
    fn discover_keeps_tenants_and_invalid_names_apart() -> Result<()> {
        let dir = PathBuf::from("target").join(format!("tokens-discover-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("1.token"), b"not-a-real-token")?;
        fs::write(dir.join("02.token"), b"not-a-real-token")?;
        fs::write(dir.join("notes.txt"), b"ignore me")?;
        fs::write(dir.join("3.token.bak"), b"ignore me")?;

        let entries = discover(&dir)?;
        let tenants: Vec<_> = entries
            .iter()
            .filter_map(|entry| match entry {
                TokenEntry::Tenant(app) => Some(app.get()),
                TokenEntry::Invalid { .. } => None,
            })
            .collect();
        let invalid: Vec<_> = entries
            .iter()
            .filter_map(|entry| match entry {
                TokenEntry::Invalid { error, .. } => Some(error),
                TokenEntry::Tenant(_) => None,
            })
            .collect();

        assert_eq!(tenants, vec![1]);
        assert_eq!(invalid, vec![&NameError::NonCanonical]);

        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
