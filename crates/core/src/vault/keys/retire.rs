//! R-52: the `env` kind went away with `keyharbor run`. A vault that still holds `env` items
//! turns them into `secret` items when it is opened: the variables stay as fields the person
//! named, sealed as they were (a field's AD does not name the kind), and only the metadata is
//! re-signed. As a `secret` item they reach a browser only in frames of the origins the item
//! lists, so the conversion opens no new way out.

use crate::vault::Vault;
use anyhow::{Context, Result};
use keyharbor_domain::{
    ports::ItemRow,
    vault::{Domain, ItemKind, ItemName, Origin},
};
use keyharbor_vault::meta::verify_meta_mac;

impl Vault {
    /// Runs on every open and finds nothing after the first. Each item is one write, so an
    /// interrupted run leaves the rest for the next open.
    pub(super) fn retire_env_items(&self) -> Result<()> {
        let retired: Vec<ItemRow> = self
            .store
            .item_list()?
            .into_iter()
            .filter(|row| row.kind == ItemKind::RETIRED_ENV)
            .collect();
        if retired.is_empty() {
            return Ok(());
        }
        // Not while keys rotate: the guard below names the keys the row was signed under.
        let _lock = self.store.lock_rotation()?;
        for row in retired {
            self.retire_env_item(row)?;
        }
        Ok(())
    }

    fn retire_env_item(&self, row: ItemRow) -> Result<()> {
        let Some((_, fields)) = self.store.item_get(&row.name)? else {
            return Ok(());
        };
        let domain = Domain::from_byte(row.domain).context("unknown domain in database")?;
        let verified = self.verified_env(&row, domain);
        let mut converted = row;
        converted.kind = ItemKind::Secret.as_str().to_owned();
        // Only an item whose metadata verified as it was stored is re-signed. A tampered one
        // keeps its MAC, which now fails for the new kind too: it shows as tampered and can
        // be removed, and nothing an attacker wrote is vouched for.
        if let Ok((name, origins)) = verified {
            converted.meta_mac = self.mac_for(&converted, ItemKind::Secret, &name, &origins);
        }
        self.store
            .item_update(&self.guard(domain)?, &converted, &fields)?;
        Ok(())
    }

    /// Checks the MAC of a stored `env` row, in the domain it is stored in.
    fn verified_env(&self, row: &ItemRow, domain: Domain) -> Result<(ItemName, Vec<Origin>)> {
        let name = ItemName::parse(&row.name)?;
        let origins = row
            .origins
            .iter()
            .map(|o| Origin::parse(o).map_err(anyhow::Error::from))
            .collect::<Result<Vec<_>>>()?;
        verify_meta_mac(
            self.keys.mac(),
            &self.meta(row, domain, ItemKind::RETIRED_ENV, &name, &origins),
            &row.meta_mac,
        )
        .map_err(crate::vault::vault_err)?;
        Ok((name, origins))
    }

    /// Rewrites the stored `secret` item `name` as an `env` item signed by an earlier release.
    #[cfg(test)]
    pub(crate) fn store_as_env_for_tests(&self, name: &str) {
        use keyharbor_vault::meta::meta_mac;
        let (mut row, fields) = self.store.item_get(name).unwrap().unwrap();
        let domain = Domain::from_byte(row.domain).unwrap();
        let (_, item, origins) = self.verified_as_stored(&self.keys, &row).unwrap();
        row.kind = ItemKind::RETIRED_ENV.to_owned();
        let meta = self.meta(&row, domain, ItemKind::RETIRED_ENV, &item, &origins);
        row.meta_mac = meta_mac(self.keys.mac(), &meta).to_vec();
        self.store
            .item_update(&self.guard(domain).unwrap(), &row, &fields)
            .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::{env, field, init, open_store, pref, reopen};
    use crate::{ItemSource, ItemStatus, NewItem};
    use keyharbor_domain::{
        ports::VaultStore,
        vault::{Domain, ItemKind, ItemName, Origin},
    };

    fn variables(name: &str) -> NewItem {
        NewItem {
            name: ItemName::parse(name).unwrap(),
            kind: ItemKind::Secret,
            fields: vec![field("API_KEY", "KH-SYNTH-env"), field("DB", "KH-SYNTH-db")],
            origins: vec![Origin::parse("https://console.example").unwrap()],
            origin_binding: None,
            status: ItemStatus::Active,
            source: ItemSource::User,
            details: Default::default(),
        }
    }

    #[test]
    fn opening_a_vault_turns_env_items_into_secret_items_once() {
        let e = env();
        let v = init(&e);
        v.add(variables("app")).unwrap();
        v.store_as_env_for_tests("app");
        let sealed = open_store(&e.data).sealed_fields_for_tests("app");
        drop(v);
        let v = reopen(&e).unwrap();
        let list = v.list().unwrap();
        let app = list.iter().find(|i| i.name == "app").unwrap();
        assert_eq!(app.kind, ItemKind::Secret);
        assert_eq!(app.domain, Domain::Developer);
        assert!(!app.tampered);
        assert_eq!(app.fields, ["API_KEY", "DB"]);
        assert_eq!(app.origins, ["https://console.example"]);
        assert_eq!(&*v.resolve(&pref("app", "DB")).unwrap(), "KH-SYNTH-db");
        // The values were not sealed again, and a second open writes nothing.
        assert_eq!(open_store(&e.data).sealed_fields_for_tests("app"), sealed);
        let version = v.version().unwrap();
        drop(v);
        assert_eq!(reopen(&e).unwrap().version().unwrap(), version);
    }

    #[test]
    fn a_tampered_env_item_is_converted_but_not_vouched_for() {
        let e = env();
        let v = init(&e);
        v.add(variables("app")).unwrap();
        v.store_as_env_for_tests("app");
        drop(v);
        // Someone with the database but not the root key lists their own origin.
        open_store(&e.data).execute_for_tests(
            "INSERT INTO item_origins SELECT id, 'https://evil.example' FROM vault_items",
        );
        let v = reopen(&e).unwrap();
        let list = v.list().unwrap();
        let app = list.iter().find(|i| i.name == "app").unwrap();
        assert_eq!(app.kind, ItemKind::Secret);
        assert!(app.tampered);
        assert!(v.resolve(&pref("app", "DB")).is_err());
        assert_eq!(
            open_store(&e.data).item_list().unwrap()[0].kind,
            ItemKind::Secret.as_str()
        );
    }
}
