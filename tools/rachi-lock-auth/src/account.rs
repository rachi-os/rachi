//! Who runs the lock: the name PAM is asked about.

use std::fs;

use rachi_paths::SystemPaths;

/// The name the text of the local user database names for `uid`: the first field of the first
/// line whose third field is the uid. A user the database does not list has no answer here.
pub fn name_in_database(database: &str, uid: u32) -> Option<String> {
    let wanted = uid.to_string();
    database.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let listed = fields.nth(1)?;
        (listed == wanted && !name.is_empty()).then(|| name.to_string())
    })
}

/// The name of the user this process runs as, or `None` when the database cannot be read or does
/// not list the uid.
pub fn current_user() -> Option<String> {
    let database = fs::read_to_string(SystemPaths::default().user_database()).ok()?;
    name_in_database(&database, rustix::process::getuid().as_raw())
}

#[cfg(test)]
mod tests {
    use super::name_in_database;

    const DATABASE: &str =
        "root:x:0:0::/root:/bin/bash\nrachi:x:1000:1000:R:/home/rachi:/bin/zsh\n";

    #[test]
    fn the_database_names_a_listed_uid() {
        assert_eq!(name_in_database(DATABASE, 1000).as_deref(), Some("rachi"));
        assert_eq!(name_in_database(DATABASE, 0).as_deref(), Some("root"));
    }

    #[test]
    fn an_unlisted_uid_has_no_name() {
        assert_eq!(name_in_database(DATABASE, 4242), None);
        assert_eq!(name_in_database("broken line", 0), None);
    }
}
