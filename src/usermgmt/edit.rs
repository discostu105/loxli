//! Changes to the users themselves: create, edit, delete, group membership
//! and passwords, after the reference `usermanagement-1700` (its sections are
//! named at each command).
//!
//! Tested on a real Miniserver (17.3.12.11) in December 2026. Each change is
//! sent once, then read back and compared with what was asked for.

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use std::time::Duration;

use super::{
    CHANGE_NOTE, Group, GroupRef, LlCodeError, User, UserChange, UserSummary, answer_code,
    find_user, group_list, group_type_text, ll_call, ll_value, lox_now, parse_user, uri_component,
    user_list,
};
use loxone_client::client::{LoxClient, is_uuid, validate_uuid};
use loxone_client::time::{lox_epoch, lox_timestamp_to_string};

// ── Errors ────────────────────────────────────────────────────────────────────

/// Refused by loxli: the change would lock loxli, or every administrator, out.
#[derive(Debug)]
pub struct LocksOut(String);

impl std::fmt::Display for LocksOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LocksOut {}

/// The Miniserver took the change, but reading it back shows something else.
#[derive(Debug)]
pub struct Unverified(String);

impl Unverified {
    pub(super) fn new(found: String) -> Self {
        Self(found)
    }

    /// What it shows instead.
    #[cfg(feature = "web")]
    pub fn found(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Unverified {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the Miniserver accepted the change, but {}. Look at `loxli user ls` and \
             `loxli user show` before you try again",
            self.0
        )
    }
}

impl std::error::Error for Unverified {}

/// The connection failed after a change was sent.
#[derive(Debug)]
pub struct Interrupted;

impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "the connection failed after the change was sent, so it may be done. Look at \
             `loxli user ls` and `loxli user show` before you try again",
        )
    }
}

// ── Rights ────────────────────────────────────────────────────────────────────

/// Bits of a group's `userRights`: "LOXONE Config", "User Management", "FTP" and
/// "Miniserver Backup". It is the `Rights=` of the program file, whose bits are
/// listed in `crates/loxone-config/docs/loxone-format.md`. The *List of permission
/// bit-flags* in the reference `communicating-1700` has other bits: those of a
/// token.
const RIGHT_CONFIG: i64 = 0x4;
const RIGHT_USER_MGMT: i64 = 0x100;
const RIGHT_FTP: i64 = 0x8;
const RIGHT_BACKUP: i64 = 0x800;

/// Whether members of the group are administrators: the full-access group
/// (type 4), the old admin group (type 1) and a group with the right "Loxone
/// Config" (*Required Rights*).
fn grants_admin(g: &Group) -> bool {
    matches!(g.typ, 1 | 4) || g.user_rights & RIGHT_CONFIG != 0
}

fn grants_user_management(g: &Group) -> bool {
    grants_admin(g) || g.user_rights & RIGHT_USER_MGMT != 0
}

/// Whether members get the program file, which holds the hashes of every
/// password, tag and access code: over FTP or in a backup.
fn grants_files(g: &Group) -> bool {
    grants_admin(g) || g.user_rights & (RIGHT_FTP | RIGHT_BACKUP) != 0
}

/// What a group lets its members do beyond using the house.
#[cfg(feature = "web")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Gives {
    /// Read the program and everyone's password hashes
    Files,
    /// Add, change and delete other users
    Users,
    /// Everything: its members are administrators
    Everything,
}

#[cfg(feature = "web")]
impl Gives {
    /// All of it that needs a warning, one does not hide the other.
    pub fn of(g: &Group) -> Vec<Gives> {
        if grants_admin(g) {
            return vec![Gives::Everything];
        }
        [
            (grants_user_management(g), Gives::Users),
            (grants_files(g), Gives::Files),
        ]
        .into_iter()
        .filter_map(|(yes, what)| yes.then_some(what))
        .collect()
    }
}

/// Whether one can choose the members of a group: not of the built-in groups
/// "all" and "none" (*type*).
pub fn is_joinable(g: &Group) -> bool {
    !matches!(g.typ, 2 | 3)
}

/// Why a user has to keep their access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Needed {
    /// loxli connects as this user
    Loxli,
    /// Nobody else is an administrator who is enabled without a time limit
    Admin,
    /// The user list does not have loxli's own user, so nothing is known to
    /// be safe
    Unknown,
}

// ── Validity ──────────────────────────────────────────────────────────────────

/// A point in time given as `2026-12-24`, `2026-12-24 18:00` or
/// `2026-12-24T18:00:30`, local time, as Loxone time. A day alone means its
/// first second, or its last one with `end_of_day`.
fn parse_time(flag: &str, s: &str, end_of_day: bool) -> Result<i64> {
    let s = s.trim();
    let time = ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S"]
        .iter()
        .find_map(|f| chrono::NaiveDateTime::parse_from_str(&s.replacen('T', " ", 1), f).ok())
        .or_else(|| {
            let day = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
            if end_of_day {
                day.and_hms_opt(23, 59, 59)
            } else {
                day.and_hms_opt(0, 0, 0)
            }
        })
        .with_context(|| format!("{flag} '{s}': expected 2026-12-24 or \"2026-12-24 18:00\""))?;
    let local = time
        .and_local_timezone(chrono::Local)
        .earliest()
        .with_context(|| format!("{flag} '{s}': the clock change skips this time"))?;
    let t = (local - lox_epoch()).num_seconds();
    if t <= 0 {
        bail!("{flag} '{s}': the Miniserver's time starts in 2009");
    }
    Ok(t)
}

/// `--from`: a day alone starts at midnight.
pub fn parse_valid_from(s: &str) -> Result<i64> {
    parse_time("--from", s, false)
}

/// `--until`: a day alone is included.
pub fn parse_valid_until(s: &str) -> Result<i64> {
    parse_time("--until", s, true)
}

/// `userState` and its times (*Detailed info on attributes*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct State {
    code: i64,
    from: Option<i64>,
    until: Option<i64>,
}

const DISABLED: State = State {
    code: 1,
    from: None,
    until: None,
};

impl State {
    fn valid(from: Option<i64>, until: Option<i64>) -> Result<Self> {
        if let (Some(f), Some(u)) = (from, until)
            && f >= u
        {
            bail!(
                "the validity would end ({}) before it begins ({})",
                lox_timestamp_to_string(u),
                lox_timestamp_to_string(f)
            );
        }
        let code = match (from, until) {
            (None, None) => 0,
            (None, Some(_)) => 2,
            (Some(_), None) => 3,
            (Some(_), Some(_)) => 4,
        };
        Ok(Self { code, from, until })
    }

    /// The times count only in the states that use them.
    fn of(user: &User) -> Self {
        Self {
            code: user.state,
            from: user.valid_from.filter(|_| matches!(user.state, 3 | 4)),
            until: user.valid_until.filter(|_| matches!(user.state, 2 | 4)),
        }
    }

    fn text(&self) -> String {
        match (self.from, self.until) {
            _ if self.code == 1 => "disabled".into(),
            (None, None) => "enabled without a time limit".into(),
            (from, until) => {
                let mut parts = vec!["valid".to_string()];
                parts.extend(from.map(|t| format!("from {}", lox_timestamp_to_string(t))));
                parts.extend(until.map(|t| format!("until {}", lox_timestamp_to_string(t))));
                parts.join(" ")
            }
        }
    }

    fn over(&self) -> bool {
        self.until.is_some_and(|u| u <= lox_now())
    }

    /// Add the state to the JSON of `addoredituser`. A state with an end also
    /// says what happens then (`expirationAction`): 0 deactivates the user, 1
    /// deletes them. loxli never leaves that to a default.
    fn put(&self, json: &mut Map<String, Value>, expiration: i64) {
        json.insert("userState".into(), self.code.into());
        if let Some(t) = self.from {
            json.insert("validFrom".into(), t.into());
        }
        if let Some(t) = self.until {
            json.insert("validUntil".into(), t.into());
            json.insert("expirationAction".into(), expiration.into());
        }
    }
}

// ── Plans ─────────────────────────────────────────────────────────────────────

/// A user name: one line, no `/` (the Miniserver splits its paths on it,
/// encoded or not). It replaces other characters it does not take by `_`.
fn validate_user_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        bail!("the user needs a name");
    }
    if name.contains('/') || name.chars().any(char::is_control) {
        bail!("a user name cannot contain '/' or line breaks");
    }
    Ok(name)
}

/// A user with the whole `getuser` answer, which shows afterwards what a
/// change touched.
pub struct Target {
    pub user: User,
    raw: Value,
}

impl Target {
    /// Whether the password is empty.
    pub fn lacks(&self, password: PasswordKind) -> bool {
        self.raw[password.score()].as_i64() == Some(NO_PASSWORD)
    }

    /// Whether the Miniserver deletes the user when the validity ends.
    #[cfg(feature = "web")]
    pub fn is_deleted_at_end(&self) -> bool {
        self.user.valid_until.is_some() && self.raw["expirationAction"].as_i64() == Some(1)
    }
}

/// *scorePWD*: an empty password.
const NO_PASSWORD: i64 = -1;

fn read_user(lox: &LoxClient, uuid: &str) -> Result<Target> {
    validate_uuid(uuid)?;
    let raw = ll_call(lox, &format!("getuser/{}", uuid))?;
    Ok(Target {
        user: parse_user(&raw)?,
        raw,
    })
}

/// A user to create.
#[derive(Debug, Clone, Default)]
pub struct NewUser {
    pub name: String,
    /// Names or UUIDs
    pub groups: Vec<String>,
    pub from: Option<i64>,
    pub until: Option<i64>,
    pub disabled: bool,
}

/// What to change about a user.
#[derive(Debug, Clone, Default)]
pub struct UserEdit {
    pub name: Option<String>,
    pub enable: bool,
    pub disable: bool,
    pub from: Option<i64>,
    pub until: Option<i64>,
    pub clear_validity: bool,
}

/// The two passwords of a user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordKind {
    /// For logging in
    Login,
    /// The visualization password, for secured controls
    Visu,
}

impl PasswordKind {
    fn salt_cmd(self, user: &str) -> String {
        let user = uri_component(user);
        match self {
            Self::Login => format!("/jdev/sys/getkey2/{user}"),
            Self::Visu => format!("/jdev/sys/getvisusalt/{user}"),
        }
    }

    fn path(self, uuid: &str, hash: &str) -> String {
        let cmd = match self {
            Self::Login => "updateuserpwdh",
            Self::Visu => "updateuservisupwdh",
        };
        format!("/jdev/sps/{cmd}/{uuid}/{hash}")
    }

    fn score(self) -> &'static str {
        match self {
            Self::Login => "scorePWD",
            Self::Visu => "scoreVisuPWD",
        }
    }
}

/// What [`apply`] does for a planned change.
#[derive(Debug, Clone)]
pub(super) enum Step {
    Create {
        json: Value,
        state: State,
        /// The users there were before
        known: Vec<String>,
    },
    Edit {
        json: Value,
        state: State,
        before: Value,
    },
    Delete,
    Group {
        group: GroupRef,
        add: bool,
        before: Value,
    },
    Password {
        kind: PasswordKind,
        before: Value,
    },
}

/// The users and groups of the Miniserver, and who loxli is among them.
pub struct Directory {
    users: Vec<UserSummary>,
    groups: Vec<Group>,
    /// The name loxli connects with
    me: String,
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Directory {
    pub fn load(lox: &LoxClient) -> Result<Self> {
        Ok(Self {
            users: user_list(lox)?,
            groups: group_list(lox)?,
            me: lox.connection().user.clone(),
        })
    }

    #[cfg(feature = "web")]
    pub fn users(&self) -> &[UserSummary] {
        &self.users
    }

    #[cfg(feature = "web")]
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Whether loxli connects with this name.
    #[cfg(feature = "web")]
    pub fn is_loxlis(&self, name: &str) -> bool {
        same_name(name, &self.me)
    }

    /// Why nobody may disable or delete a user.
    #[cfg(feature = "web")]
    pub fn needed(&self, user: &User) -> Option<Needed> {
        match self.is_me(user) {
            Err(_) => Some(Needed::Unknown),
            Ok(true) => Some(Needed::Loxli),
            Ok(false) => self.is_last_admin(user).then_some(Needed::Admin),
        }
    }

    /// Why a user has to stay in a group.
    pub fn needed_in(&self, user: &User, group: &Group) -> Option<Needed> {
        let enough = if user.is_admin {
            grants_admin
        } else {
            grants_user_management
        };
        match self.is_me(user) {
            Err(_) => Some(Needed::Unknown),
            Ok(true) if !self.other_groups(user, group).any(enough) => Some(Needed::Loxli),
            _ => (self.is_last_admin(user) && !self.other_groups(user, group).any(grants_admin))
                .then_some(Needed::Admin),
        }
    }

    /// The user a name, a unique part of it or a UUID means.
    pub fn target(&self, lox: &LoxClient, query: &str) -> Result<Target> {
        self.read(lox, find_user(&self.users, query)?)
    }

    fn read(&self, lox: &LoxClient, listed: &UserSummary) -> Result<Target> {
        let mut target = read_user(lox, &listed.uuid)?;
        // the checks go by this flag, so either answer is enough
        target.user.is_admin |= listed.is_admin;
        Ok(target)
    }

    /// Like [`Self::target`], but a part of the name is not enough.
    pub fn exact_target(&self, lox: &LoxClient, query: &str) -> Result<Target> {
        let user = find_user(&self.users, query)?;
        if !is_uuid(query) && !same_name(&user.name, query) {
            bail!(
                "'{}' is only a part of the name {}. Give the full name to delete this user",
                query,
                user.name
            );
        }
        self.read(lox, user)
    }

    /// A group by UUID, exact name (any case) or a unique part of the name.
    fn group(&self, query: &str) -> Result<&Group> {
        let q = query.to_lowercase();
        let exact = self
            .groups
            .iter()
            .find(|g| g.uuid.eq_ignore_ascii_case(query) || g.name.to_lowercase() == q);
        if let Some(g) = exact {
            return Ok(g);
        }
        let matches: Vec<&Group> = self
            .groups
            .iter()
            .filter(|g| g.name.to_lowercase().contains(&q))
            .collect();
        match matches.as_slice() {
            [g] => Ok(g),
            [] => bail!("No group matching '{}'. See `loxli user groups`", query),
            _ => bail!(
                "Ambiguous group '{}': {}. Use the full name or the UUID",
                query,
                names(matches.iter().map(|g| &g.name))
            ),
        }
    }

    /// Like [`Self::group`], for a group whose members one can choose.
    fn joinable_group(&self, query: &str) -> Result<&Group> {
        let g = self.group(query)?;
        if !is_joinable(g) {
            bail!(
                "{} is the Miniserver's built-in group of type '{}', and nobody joins or \
                 leaves it",
                g.name,
                group_type_text(g.typ)
            );
        }
        Ok(g)
    }

    /// The groups of `user` other than `but`, as far as `getgrouplist` has them.
    fn other_groups<'a>(
        &'a self,
        user: &'a User,
        but: &'a Group,
    ) -> impl Iterator<Item = &'a Group> {
        self.groups.iter().filter(move |g| {
            g.uuid != but.uuid
                && user
                    .groups
                    .iter()
                    .any(|m| m.uuid.eq_ignore_ascii_case(&g.uuid))
        })
    }

    /// Whether loxli connects as `user`. An error when loxli's user is not in
    /// the list: then nothing is known to be safe.
    fn is_me(&self, user: &User) -> Result<bool> {
        if !self.users.iter().any(|u| same_name(&u.name, &self.me)) {
            return Err(LocksOut(format!(
                "loxli connects as '{}', which is not in the Miniserver's user list. It cannot \
                 rule out that this change locks it out",
                self.me
            ))
            .into());
        }
        Ok(same_name(&user.name, &self.me))
    }

    /// Whether no other administrator is enabled without a time limit. The
    /// Miniserver refuses to delete the last one (*isAdmin*), but says
    /// nothing about disabled or expiring ones.
    fn is_last_admin(&self, user: &User) -> bool {
        user.is_admin
            && !self
                .users
                .iter()
                .any(|u| u.uuid != user.uuid && u.is_admin && u.state == 0)
    }

    /// Refuse a change that ends the access of loxli's own user or of the
    /// last administrator. `what` completes "loxli does not …".
    fn keep_access(&self, user: &User, what: &str) -> Result<()> {
        if self.is_me(user)? {
            return Err(LocksOut(format!(
                "loxli connects as {}, so it does not {} this user. Do it in the Loxone app, or \
                 connect as another administrator first (`loxli setup set --user <admin>`)",
                user.name, what
            ))
            .into());
        }
        if self.is_last_admin(user) {
            return Err(LocksOut(format!(
                "{} is the last administrator who is enabled without a time limit, so loxli \
                 does not {} this user. Make somebody else an administrator first",
                user.name, what
            ))
            .into());
        }
        Ok(())
    }

    fn name_is_free(&self, name: &str, uuid: &str) -> Result<()> {
        if let Some(u) = self
            .users
            .iter()
            .find(|u| u.uuid != uuid && same_name(&u.name, name))
        {
            bail!("there is a user {} already ({})", u.name, u.uuid);
        }
        Ok(())
    }

    /// *Create or Edit existing user*: `addoredituser` without a `uuid`
    /// creates one, with groups and validity in a single request.
    pub fn plan_add(&self, new: &NewUser) -> Result<UserChange> {
        let name = validate_user_name(&new.name)?;
        self.name_is_free(name, "")?;
        let mut groups: Vec<&Group> = Vec::new();
        for query in &new.groups {
            let g = self.joinable_group(query)?;
            if !groups.iter().any(|x| x.uuid == g.uuid) {
                groups.push(g);
            }
        }
        let state = if !new.disabled {
            State::valid(new.from, new.until)?
        } else if new.from.or(new.until).is_none() {
            DISABLED
        } else {
            bail!("a disabled user has no validity: give either --disabled or --from/--until");
        };

        let mut json = Map::new();
        json.insert("name".into(), name.into());
        state.put(&mut json, 0);
        if !groups.is_empty() {
            let uuids: Vec<&str> = groups.iter().map(|g| g.uuid.as_str()).collect();
            json.insert("usergroups".into(), json!(uuids));
        }
        let json = Value::Object(json);

        let mut change = UserChange::planned("add-user", name, "", edit_request(&json));
        change.changes = vec![state.text()];
        change.join(name, false, &groups);
        warn_if_over(&mut change, &state);
        change.step = Some(Step::Create {
            json,
            state,
            known: self.users.iter().map(|u| u.uuid.clone()).collect(),
        });
        Ok(change)
    }

    /// *Create or Edit existing user*: `addoredituser` with a `uuid`. Only
    /// what changes is sent, and the name, as in the document's examples.
    /// Without `usergroups` the membership stays as it is.
    pub fn plan_edit(&self, target: &Target, edit: &UserEdit) -> Result<UserChange> {
        let user = &target.user;
        let name = validate_user_name(edit.name.as_deref().unwrap_or(&user.name))?;
        let mut changes = Vec::new();
        if name != user.name {
            if self.is_me(user)? {
                return Err(LocksOut(format!(
                    "loxli connects as {}, and its config holds this name. Rename the user in \
                     the Loxone app, then run `loxli setup set --user <new name>`",
                    user.name
                ))
                .into());
            }
            self.name_is_free(name, &user.uuid)?;
            changes.push(format!("name '{name}'"));
        }

        let old = State::of(user);
        let sets_validity = edit.clear_validity || edit.from.or(edit.until).is_some();
        let new = if edit.disable {
            if sets_validity || edit.enable {
                bail!("a disabled user has no validity: --disable goes with --name only");
            }
            DISABLED
        } else if old.code == 1 && !edit.enable {
            if sets_validity {
                bail!(
                    "{} is disabled, and a validity would enable them. Add --enable if you want \
                     that",
                    user.name
                );
            }
            old
        } else if edit.enable && old.over() && !sets_validity {
            bail!(
                "{} is {}, and that is over. Give a new --until, or --clear-validity",
                user.name,
                old.text()
            );
        } else if sets_validity || old.code == 1 {
            let (from, until) = if edit.clear_validity {
                (None, None)
            } else {
                (old.from, old.until)
            };
            State::valid(edit.from.or(from), edit.until.or(until))?
        } else {
            old
        };
        if new != old {
            if new.code != 0 {
                let what = if edit.disable {
                    "disable"
                } else {
                    "limit the validity of"
                };
                self.keep_access(user, what)?;
            }
            changes.push(new.text());
        }
        if changes.is_empty() {
            bail!(
                "nothing to change: {} has this name and is {} already",
                user.name,
                old.text()
            );
        }

        let mut json = Map::new();
        json.insert("uuid".into(), user.uuid.as_str().into());
        json.insert("name".into(), name.into());
        let deletes = old.until.is_some() && target.raw["expirationAction"].as_i64() == Some(1);
        if new != old {
            new.put(&mut json, i64::from(deletes));
        }
        let json = Value::Object(json);

        let mut change =
            UserChange::planned("edit-user", &user.name, &user.uuid, edit_request(&json));
        change.changes = changes;
        if new != old {
            warn_if_over(&mut change, &new);
            if new.code == 1 && old.from.or(old.until).is_some() {
                change.warnings.push(format!(
                    "{} was {}. Disabling ends this validity",
                    user.name,
                    old.text()
                ));
            }
            if new.until.is_some() && deletes {
                change.warnings.push(format!(
                    "the Miniserver deletes {} when the validity ends, as set before",
                    user.name
                ));
            }
        }
        if let Some(peer) = &user.trust_member {
            change.warnings.push(format!(
                "{} comes from the Miniserver {}, which may change this back",
                user.name, peer
            ));
        }
        change.step = Some(Step::Edit {
            json,
            state: new,
            before: target.raw.clone(),
        });
        Ok(change)
    }

    /// *Delete User*.
    pub fn plan_delete(&self, target: &Target) -> Result<UserChange> {
        let user = &target.user;
        if let Some(peer) = &user.trust_member {
            bail!(
                "{} comes from the Miniserver {}. Remove them from the trust in Loxone Config",
                user.name,
                peer
            );
        }
        self.keep_access(user, "delete")?;
        let mut change = UserChange::planned(
            "delete-user",
            &user.name,
            &user.uuid,
            format!("/jdev/sps/deleteuser/{}", user.uuid),
        );
        if !user.nfc_tags.is_empty() {
            change.changes.push(format!(
                "NFC tags: {}",
                names(user.nfc_tags.iter().map(|t| &t.name))
            ));
        }
        if user.access_codes > 0 {
            change
                .changes
                .push(format!("access codes: {}", user.access_codes));
        }
        if !user.groups.is_empty() {
            change.changes.push(format!(
                "membership in {}",
                names(user.groups.iter().map(|g| &g.name))
            ));
        }
        change.changes.push("their own access rights".into());
        // Seen live on 17.3.12.11, cause unknown: it restarted before it had saved the deletion.
        change.warnings.push(
            "one of ten deletions we tested restarted the Miniserver, and the user was back. \
             Check with `loxli user ls` a minute later"
                .into(),
        );
        change.step = Some(Step::Delete);
        Ok(change)
    }

    /// *Assign user to group* and *Remove user from group*.
    pub fn plan_group(&self, target: &Target, query: &str, add: bool) -> Result<UserChange> {
        let user = &target.user;
        let group = self.joinable_group(query)?;
        let member = user
            .groups
            .iter()
            .any(|g| g.uuid.eq_ignore_ascii_case(&group.uuid));
        if add && member {
            bail!("{} is in the group {} already", user.name, group.name);
        }
        if !add && !member {
            bail!(
                "{} is not in the group {}. The groups: {}",
                user.name,
                group.name,
                names(user.groups.iter().map(|g| &g.name))
            );
        }
        if !add {
            // an error when loxli's user is not in the list
            self.is_me(user)?;
            match self.needed_in(user, group) {
                Some(Needed::Admin) => {
                    return Err(LocksOut(format!(
                        "{0} is the last administrator who is enabled without a time limit, and \
                         no other group of {0} is known to make them one. Make somebody else an \
                         administrator first",
                        user.name
                    ))
                    .into());
                }
                Some(_) => {
                    return Err(LocksOut(format!(
                        "loxli connects as {0}, and no other group of {0} is known to give the \
                         same rights. Connect as another administrator first \
                         (`loxli setup set --user <admin>`)",
                        user.name
                    ))
                    .into());
                }
                None => {}
            }
        }

        let (action, cmd) = if add {
            ("add-to-group", "assignusertogroup")
        } else {
            ("remove-from-group", "removeuserfromgroup")
        };
        let path = format!("/jdev/sps/{cmd}/{}/{}", user.uuid, group.uuid);
        let mut change = UserChange::planned(action, &user.name, &user.uuid, path);
        if add {
            change.join(&user.name, user.is_admin, &[group]);
        } else {
            change.groups = vec![group_ref(group)];
        }
        change.step = Some(Step::Group {
            group: group_ref(group),
            add,
            before: target.raw.clone(),
        });
        Ok(change)
    }

    /// *Update user password* and *Update user Visu-password*.
    pub fn plan_password(&self, target: &Target, kind: PasswordKind) -> Result<UserChange> {
        let user = &target.user;
        // the salt is asked for by name
        validate_user_name(&user.name)?;
        let mine = self.is_me(user)?;
        if mine && kind == PasswordKind::Login {
            return Err(LocksOut(format!(
                "loxli connects as {}, and its config holds this password. Change it in the \
                 Loxone app, then store it with `loxli setup set` (LOX_PASS keeps it out of the \
                 shell history)",
                user.name
            ))
            .into());
        }
        let action = match kind {
            PasswordKind::Login => "set-password",
            PasswordKind::Visu => "set-visu-password",
        };
        let mut change = UserChange::planned(
            action,
            &user.name,
            &user.uuid,
            kind.path(&user.uuid, "****"),
        );
        change
            .requests
            .insert(0, format!("GET {}", kind.salt_cmd(&user.name)));
        if mine {
            change.warnings.push(
                "loxli uses this password for secured controls. Afterwards, update the file that \
                 `visu_password_file` names, or LOX_VISU_PASSWORD"
                    .into(),
            );
        }
        change.step = Some(Step::Password {
            kind,
            before: target.raw.clone(),
        });
        Ok(change)
    }
}

fn names<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let all: Vec<&str> = names.map(String::as_str).collect();
    if all.is_empty() {
        "none".into()
    } else {
        all.join(", ")
    }
}

fn group_ref(g: &Group) -> GroupRef {
    GroupRef {
        name: g.name.clone(),
        uuid: g.uuid.clone(),
    }
}

/// `addoredituser` as shown: the JSON readable instead of percent-encoded.
fn edit_request(json: &Value) -> String {
    format!("/jdev/sps/addoredituser/{json}")
}

fn warn_if_over(change: &mut UserChange, state: &State) {
    if state.over() {
        let w = format!(
            "the validity is over already: {} has no access",
            change.user
        );
        change.warnings.push(w);
    }
}

impl UserChange {
    /// The groups a user joins, and what that makes of them.
    fn join(&mut self, name: &str, is_admin: bool, groups: &[&Group]) {
        self.groups = groups.iter().map(|g| group_ref(g)).collect();
        if is_admin {
            return;
        }
        if groups.iter().any(|g| grants_admin(g)) {
            self.grants_admin = true;
            return;
        }
        if let Some(g) = groups.iter().find(|g| grants_user_management(g)) {
            self.warnings.push(format!(
                "the group {} lets {} add, change and delete other users",
                g.name, name
            ));
        }
        if let Some(g) = groups.iter().find(|g| grants_files(g)) {
            self.warnings.push(format!(
                "the group {} lets {} read the program of the Miniserver, with the hashes of \
                 everyone's passwords",
                g.name, name
            ));
        }
    }
}

// ── Sending ───────────────────────────────────────────────────────────────────

/// A password to set: not empty, one line. The message never repeats it.
pub fn validate_password(password: &str) -> Result<()> {
    if password.is_empty() {
        bail!("the password is empty");
    }
    if password.chars().any(char::is_control) {
        bail!("a password cannot contain control characters");
    }
    Ok(())
}

/// The `value` of an answer whatever its code, or an answer without envelope.
fn answer_value(body: &str) -> Option<Value> {
    let v = loxone_client::system::parse_json(body.trim().as_bytes()).ok()?;
    let value = v.pointer("/LL/value").cloned().unwrap_or(v);
    Some(match value {
        Value::String(s) => {
            loxone_client::system::parse_json(s.as_bytes()).unwrap_or(Value::String(s))
        }
        v => v,
    })
}

fn shown(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.chars().take(200).collect())
}

/// The text of a failure: the document calls the field `errortext`, its
/// examples have `error`.
fn failure_text(body: &str) -> Option<String> {
    let value = answer_value(body)?;
    ["errortext", "error"]
        .iter()
        .find_map(|key| shown(value[key].as_str()?))
}

/// What the Miniserver says about a refused change, if it says something.
fn error_text(body: &str) -> Option<String> {
    failure_text(body).or_else(|| shown(answer_value(body)?.as_str()?))
}

fn refused(cmd: &str, code: u16, body: &str) -> anyhow::Error {
    let e = anyhow::Error::new(LlCodeError {
        code: code.to_string(),
        control: cmd.to_string(),
    });
    let e = match error_text(body) {
        Some(text) => e.context(format!("the Miniserver says: {text}")),
        None => e,
    };
    match code {
        401 | 403 => e.context(
            "the Miniserver refused the change. loxli's user needs the right to manage users, \
             only an administrator may change administrators, and one administrator has to stay",
        ),
        // *Update user password*: "504 if user is from a trust member and
        // member cant be reached"
        504 => e.context(
            "the user comes from another Miniserver, which this one cannot reach. Change it there",
        ),
        _ => e,
    }
}

/// Send one change, once. `secret` is the part of `path` that no log, answer
/// or error may show.
fn send(lox: &LoxClient, cmd: &str, path: &str, secret: Option<&str>) -> Result<String> {
    let (status, body) = match lox.get_once(path, secret.map(|s| (s, "****"))) {
        Ok(answer) => answer,
        // nothing was sent
        Err(loxone_client::Error::Http(e)) if e.is_connect() => return Err(e.into()),
        Err(e) => return Err(anyhow::Error::from(e).context(Interrupted)),
    };
    match answer_code(status, &body) {
        200 | 201 => match failure_text(&body) {
            // the document does not say that the code tells a failure too
            Some(text) => bail!("the Miniserver refused the change and says: {text}"),
            None => Ok(body),
        },
        code => Err(refused(cmd, code, &body)),
    }
}

// ── Reading back ──────────────────────────────────────────────────────────────

/// Waits before each look at the result, for a Miniserver that takes a moment.
const READ_BACK_MS: [u64; 3] = [0, 300, 700];

/// Read until `problem` finds nothing wrong.
fn read_back<T>(read: impl Fn() -> Result<T>, problem: impl Fn(&T) -> Option<String>) -> Result<T> {
    let mut last = String::new();
    for wait in READ_BACK_MS {
        std::thread::sleep(Duration::from_millis(wait));
        let got = read()
            .map_err(|e| e.context(Unverified("reading the result back failed".to_string())))?;
        match problem(&got) {
            None => return Ok(got),
            Some(p) => last = p,
        }
    }
    Err(Unverified(last).into())
}

/// Keys of `getuser` that follow from others.
const DERIVED: &[&str] = &[
    "lastEdit",
    "lastedit",
    "isAdmin",
    "masterAdmin",
    "userRights",
];

/// The keys of a `getuser` answer that differ, but for `expected` ones. The
/// order of a list does not count, nor whether an empty field is there. Only
/// the names of the keys: the values are personal.
fn also_changed(before: &Value, after: &Value, expected: &[&str]) -> Option<String> {
    fn settled(v: &Value) -> Value {
        match v {
            Value::Array(a) if !a.is_empty() => {
                let mut a = a.clone();
                a.sort_by_key(Value::to_string);
                Value::Array(a)
            }
            Value::Number(n) if n.as_f64() == Some(0.0) => Value::Null,
            Value::String(s) if s.is_empty() => Value::Null,
            Value::Array(_) | Value::Bool(false) => Value::Null,
            v => v.clone(),
        }
    }
    let keys = |v: &Value| -> Vec<String> {
        v.as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default()
    };
    let mut all = keys(before);
    all.extend(keys(after));
    all.sort();
    all.dedup();
    all.retain(|k| {
        !DERIVED.contains(&k.as_str())
            && !expected.contains(&k.as_str())
            && settled(&before[k.as_str()]) != settled(&after[k.as_str()])
    });
    (!all.is_empty()).then(|| format!("it also changed: {}", all.join(", ")))
}

fn state_problem(user: &User, want: &State) -> Option<String> {
    let is = State::of(user);
    (is != *want).then(|| format!("{} is {} instead of {}", user.name, is.text(), want.text()))
}

fn in_group(user: &User, uuid: &str) -> bool {
    user.groups
        .iter()
        .any(|g| g.uuid.eq_ignore_ascii_case(uuid))
}

/// The UUID in the answer of `addoredituser`, the "fully serialized user":
/// in an LL envelope like the other answers, or bare as the document shows it.
fn answered_uuid(body: &str) -> Option<String> {
    answer_value(body)?["uuid"]
        .as_str()
        .filter(|u| is_uuid(u))
        .map(str::to_string)
}

/// The created user's UUID: from the answer, else the one user more.
fn created_uuid(lox: &LoxClient, body: &str, known: &[String]) -> Result<String> {
    if let Some(uuid) = answered_uuid(body) {
        return Ok(uuid);
    }
    let one_more = |users: &[UserSummary]| -> Option<String> {
        let mut new = users.iter().filter(|u| !known.contains(&u.uuid));
        match (new.next(), new.next()) {
            (Some(u), None) => Some(u.uuid.clone()),
            _ => None,
        }
    };
    let users = read_back(
        || user_list(lox),
        |users| {
            one_more(users)
                .is_none()
                .then(|| "it lists no new user".to_string())
        },
    )?;
    one_more(&users).context("no new user")
}

/// Carry out a planned change and compare the result with the plan.
/// `password` is for the password changes.
pub(super) fn apply(
    lox: &LoxClient,
    change: &mut UserChange,
    step: Step,
    password: Option<&str>,
) -> Result<()> {
    let uuid = change.user_uuid.clone();
    match step {
        Step::Create { json, state, known } => {
            let path = format!(
                "/jdev/sps/addoredituser/{}",
                uri_component(&json.to_string())
            );
            let body = send(lox, "addoredituser", &path, None)?;
            let uuid = created_uuid(lox, &body, &known)?;
            let groups = change.groups.clone();
            let after = read_back(
                || read_user(lox, &uuid),
                |t| {
                    state_problem(&t.user, &state).or_else(|| {
                        let g = groups.iter().find(|g| !in_group(&t.user, &g.uuid))?;
                        Some(format!("{} is not in the group {}", t.user.name, g.name))
                    })
                },
            )?;
            change.renamed(&json, &after.user);
            change.user_uuid = uuid;
        }
        Step::Edit {
            json,
            state,
            before,
        } => {
            let path = format!(
                "/jdev/sps/addoredituser/{}",
                uri_component(&json.to_string())
            );
            send(lox, "addoredituser", &path, None)?;
            let mut expected = Vec::new();
            if json["name"] != before["name"] {
                expected.push("name");
            }
            if json.get("userState").is_some() {
                expected.extend([
                    "userState",
                    "validFrom",
                    "validUntil",
                    "expirationAction",
                    "disabledBySource",
                ]);
            }
            let after = read_back(
                || read_user(lox, &uuid),
                |t| {
                    let kept_name = expected.contains(&"name") && t.raw["name"] == before["name"];
                    state_problem(&t.user, &state)
                        .or_else(|| kept_name.then(|| format!("{} has the old name", t.user.name)))
                        .or_else(|| also_changed(&before, &t.raw, &expected))
                },
            )?;
            change.renamed(&json, &after.user);
        }
        Step::Delete => {
            send(
                lox,
                "deleteuser",
                &format!("/jdev/sps/deleteuser/{uuid}"),
                None,
            )?;
            read_back(
                || user_list(lox),
                |users| {
                    let there = users.iter().any(|u| u.uuid.eq_ignore_ascii_case(&uuid));
                    there.then(|| format!("{} is still there", change.user))
                },
            )?;
        }
        Step::Group { group, add, before } => {
            let cmd = if add {
                "assignusertogroup"
            } else {
                "removeuserfromgroup"
            };
            let path = format!("/jdev/sps/{cmd}/{uuid}/{}", group.uuid);
            send(lox, cmd, &path, None)?;
            let old = parse_user(&before)?.groups;
            read_back(
                || read_user(lox, &uuid),
                |t| {
                    if in_group(&t.user, &group.uuid) != add {
                        let is = if add { "not" } else { "still" };
                        return Some(format!(
                            "{} is {is} in the group {}",
                            t.user.name, group.name
                        ));
                    }
                    let lost = old.iter().find(|g| {
                        !g.uuid.eq_ignore_ascii_case(&group.uuid) && !in_group(&t.user, &g.uuid)
                    });
                    lost.map(|g| format!("{} left the group {} too", t.user.name, g.name))
                        .or_else(|| also_changed(&before, &t.raw, &["usergroups"]))
                },
            )?;
        }
        Step::Password { kind, before } => {
            let password = password.context("no password given")?;
            validate_password(password)?;
            set_password(lox, change, kind, password, &before)?;
        }
    }
    let mut note = CHANGE_NOTE.to_string();
    if change.action.ends_with("password") {
        note.push_str(". loxli cannot read a password back: log in with it to check it");
    }
    change.note = Some(note);
    Ok(())
}

impl UserChange {
    /// Take over the name the Miniserver stored, and say so when it is not
    /// the one asked for: it replaces characters it does not take by `_`.
    fn renamed(&mut self, json: &Value, after: &User) {
        if let Some(asked) = json["name"].as_str()
            && asked != after.name
        {
            self.warnings.push(format!(
                "the Miniserver stored the name '{}' as '{}'",
                asked, after.name
            ));
        }
        self.user = after.name.clone();
    }
}

/// *hashing*: only a hash goes to the Miniserver, made with the user's salt.
/// It is as good as the password for logging in, so it is masked like one.
fn set_password(
    lox: &LoxClient,
    change: &mut UserChange,
    kind: PasswordKind,
    password: &str,
    before: &Value,
) -> Result<()> {
    let uuid = &change.user_uuid;
    validate_uuid(uuid)?;
    let salt = || -> Result<Value> {
        let body = lox.get_text(&kind.salt_cmd(&change.user))?;
        ll_value(&body)
    };
    let made_with = salt().context("cannot get the salt for the password, nothing was changed")?;
    let hash = loxone_client::token::password_hash(password, &made_with)
        .context("cannot hash the password, nothing was changed")?;
    let shown = kind.path("", "");
    let cmd = shown.trim_start_matches("/jdev/sps/").trim_matches('/');
    send(lox, cmd, &kind.path(uuid, &hash), Some(&hash))?;

    read_back(salt, |now| {
        (now["salt"] != made_with["salt"]).then(|| {
            "the user's salt changed meanwhile, so the new password does not work. Set it again"
                .to_string()
        })
    })?;
    let score = kind.score();
    let after = read_back(
        || read_user(lox, uuid),
        |t| also_changed(before, &t.raw, &[score]),
    )?;
    if after.lacks(kind) {
        change.warnings.push(format!(
            "the Miniserver still reports an empty password for {}. Check that it works",
            after.user.name
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_the_inverse_of_how_they_are_shown() {
        // whatever the time zone of the test machine, summer and winter
        for time in ["2030-01-15 08:30", "2030-07-15 08:30"] {
            let t = parse_valid_from(time).unwrap();
            assert!(lox_timestamp_to_string(t).starts_with(time), "{time}");
            assert_eq!(parse_valid_from(&time.replace(' ', "T")).unwrap(), t);
            assert_eq!(parse_valid_from(&format!("{time}:07")).unwrap(), t + 7);
        }
        let shown = |t: Result<i64>| lox_timestamp_to_string(t.unwrap());
        assert!(shown(parse_valid_from("2030-07-15")).contains("2030-07-15 00:00"));
        assert!(shown(parse_valid_until("2030-07-15")).contains("2030-07-15 23:59"));
        for bad in ["", "tomorrow", "15.7.2030", "2030-13-01", "2008-01-01"] {
            let e = parse_valid_until(bad).unwrap_err().to_string();
            assert!(e.starts_with("--until"), "{e}");
        }
    }

    #[test]
    fn rights_of_a_group_are_those_of_the_program_file() {
        let group = |typ, user_rights| Group {
            name: "Family".into(),
            uuid: "x".into(),
            description: String::new(),
            typ,
            user_rights,
        };
        // web interface, edit user interface, change own passwords
        for rights in [0, 0x1 | 0x80, 0x1 | 0x80 | 0x400] {
            assert!(!grants_user_management(&group(0, rights)), "{rights}");
        }
        // FTP, operating times, scenes, a backup and system messages
        assert!(!grants_user_management(&group(
            0,
            0x8 | 0x20 | 0x40 | 0x800 | 0x1000
        )));
        let users = group(0, 0x1 | 0x100 | 0x400);
        assert!(grants_user_management(&users) && !grants_admin(&users));
        assert!(grants_admin(&group(0, 0x1 | 0x4)));
        assert!(grants_admin(&group(4, -1)));
        // FTP and a backup hand out the program file
        for (rights, files) in [(0x8, true), (0x800, true), (0x1 | 0x80 | 0x400, false)] {
            assert_eq!(grants_files(&group(0, rights)), files, "{rights}");
        }
        #[cfg(feature = "web")]
        for (rights, gives) in [
            (0x1, vec![]),
            (0x100 | 0x800, vec![Gives::Users, Gives::Files]),
            (0x4 | 0x100, vec![Gives::Everything]),
        ] {
            assert_eq!(Gives::of(&group(0, rights)), gives, "{rights}");
        }
    }

    #[test]
    fn a_state_only_carries_the_times_it_uses() {
        let user = parse_user(&json!({
            "name": "alice", "uuid": "x", "userState": 0, "validFrom": 5, "validUntil": 9,
        }))
        .unwrap();
        assert_eq!(State::of(&user), State::valid(None, None).unwrap());
        assert_eq!(State::valid(Some(5), None).unwrap().code, 3);
        assert_eq!(State::valid(None, Some(9)).unwrap().code, 2);
        assert_eq!(State::valid(Some(5), Some(9)).unwrap().code, 4);
        assert!(State::valid(Some(9), Some(9)).is_err());
    }

    #[test]
    fn other_changes_are_found_by_key_and_not_by_order() {
        let before = json!({ "desc": "", "lastEdit": 1, "nfcTags": [1, 2], "phone": "5551234" });
        let after =
            json!({ "lastEdit": 2, "nfcTags": [2, 1], "phone": "5551234", "isAdmin": true });
        assert_eq!(also_changed(&before, &after, &[]), None);
        let after = json!({ "nfcTags": [1], "phone": "" });
        let found = also_changed(&before, &after, &[]).unwrap();
        assert!(found.ends_with("nfcTags, phone"), "{found}");
        assert!(!found.contains("5551234"));
        assert!(
            !also_changed(&before, &after, &["phone"])
                .unwrap()
                .contains("phone")
        );
    }
}
