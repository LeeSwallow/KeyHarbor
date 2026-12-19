//! Vault storage. Only ciphertext, wrapped keys and non-secret metadata cross this port.

use super::StoreError;

type Result<T> = std::result::Result<T, StoreError>;
use std::any::Any;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultRow {
    pub vault_id: [u8; 16],
    pub kek_id: [u8; 16],
    pub version: i64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DomainKeyRow {
    pub domain: u8,
    pub dk_id: [u8; 16],
    pub wrapped: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRow {
    pub id: [u8; 16],
    pub name: String,
    pub domain: u8,
    pub kind: String,
    pub origin_binding: bool,
    /// The byte that once allowed `keyharbor run` to inject the values. It decides nothing
    /// any more (R-52); it is stored because metadata MACs v2–v5 sign it.
    pub legacy_run_allowed: bool,
    /// The last day of use, `YYYY-MM-DD` (signed in the metadata MAC); `None` never expires.
    pub expires_at: Option<String>,
    /// What the item is for (plaintext, signed).
    pub description: Option<String>,
    /// Per-field overrides of the kind's field descriptions, `(field, text)` sorted by field.
    pub field_descriptions: Vec<(String, String)>,
    /// Tags (plaintext, signed), sorted.
    pub tags: Vec<String>,
    /// Fields that are not secret (signed), sorted: shown in listings, not masked.
    pub plain_fields: Vec<String>,
    /// Agents may type the item's one-time codes when `agent_otp` is on (signed, #206).
    pub otp_allowed: bool,
    pub status: String,
    pub source: String,
    pub meta_mac: Vec<u8>,
    pub updated_at: String,
    /// Sorted ascending.
    pub origins: Vec<String>,
}
/// `sealed` is a vault record; the field value itself never reaches storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldRow {
    pub field: String,
    pub sealed: Vec<u8>,
    /// The record of the value before the last change (same key and AD), for `vault revert`.
    pub previous: Option<Vec<u8>>,
}

/// The key generation a writer sealed and signed with. Writes are refused if it is stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyGuard {
    pub kek_id: [u8; 16],
    pub domain: u8,
    pub dk_id: [u8; 16],
}

/// Held while it lives (an OS file lock in the adapter).
pub type RotationGuard = Box<dyn Any + Send>;

/// The lock that keeps key rotations (and the clean-up of a parked rotation key) to one
/// process at a time. The SQLite adapter keeps it next to the database.
pub trait RotationLock {
    /// Blocks until no other process is rotating keys.
    fn lock_rotation(&self) -> Result<RotationGuard>;
    /// `None` while another process holds the lock.
    fn try_lock_rotation(&self) -> Result<Option<RotationGuard>>;
}

/// Writes bump the vault version; key rotations commit only from an expected version.
pub trait VaultStore: Send {
    fn vault_get(&self) -> Result<Option<VaultRow>>;
    /// `AlreadyExists` if a vault exists.
    fn vault_create(&self, vault: &VaultRow, dks: &[DomainKeyRow]) -> Result<()>;
    fn domain_keys(&self) -> Result<Vec<DomainKeyRow>>;
    /// `AlreadyExists` on a name clash, `Stale(KeysRotated)` on a stale guard,
    /// `NotInitialized` without a vault.
    fn item_insert(&self, guard: &KeyGuard, item: &ItemRow, fields: &[FieldRow]) -> Result<()>;
    /// Replaces the item's metadata, fields and origins. `NotFound` if the item is gone,
    /// `Stale(KeysRotated)` on a stale guard.
    fn item_update(&self, guard: &KeyGuard, item: &ItemRow, fields: &[FieldRow]) -> Result<()>;
    /// Deletes the item named `replaced` (if any) and updates `item` in one transaction:
    /// confirming a draft renames it over the item it was made for (08 §8.3).
    fn item_replace(
        &self,
        guard: &KeyGuard,
        replaced: &str,
        item: &ItemRow,
        fields: &[FieldRow],
    ) -> Result<()>;
    fn item_delete(&self, name: &str) -> Result<bool>;
    fn item_get(&self, name: &str) -> Result<Option<(ItemRow, Vec<FieldRow>)>>;
    /// Every item, ordered by name, with its origins.
    fn item_list(&self) -> Result<Vec<ItemRow>>;
    /// Re-wraps all domain keys under a new KEK and replaces every item's metadata MAC atomically.
    /// `Stale(VersionMoved)`, changing nothing, if the version moved.
    fn rekey_domain_keys(
        &self,
        expected_version: i64,
        new_kek_id: [u8; 16],
        dks: &[DomainKeyRow],
        metas: &[([u8; 16], Vec<u8>)],
    ) -> Result<()>;
    /// Replaces one domain key and the given re-encrypted fields atomically.
    /// `Stale(VersionMoved)`, changing nothing, if the version moved.
    fn replace_domain(
        &self,
        expected_version: i64,
        dk: &DomainKeyRow,
        fields: &[([u8; 16], FieldRow)],
    ) -> Result<()>;
    fn vault_version(&self) -> Result<i64>;
    /// Adds a domain key and moves items into it — each item's metadata row and its
    /// re-sealed fields replaced — atomically, from an expected version. Changes nothing and
    /// fails with `Stale(VersionMoved)` if the version moved, `AlreadyExists` if the domain
    /// already has a key.
    fn add_domain(
        &self,
        expected_version: i64,
        dk: &DomainKeyRow,
        items: &[(ItemRow, Vec<FieldRow>)],
    ) -> Result<()>;
}
