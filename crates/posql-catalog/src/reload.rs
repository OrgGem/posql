//! Reload is a pure comparison. Only the server can publish a snapshot,
//! after PostgreSQL has verified the candidate and committed the probe.
use super::{CatalogSnapshot, INVALID, Result};

#[derive(Debug, Eq, PartialEq, Hash, Clone)]
pub(super) enum Name {
    Table([String; 2]),
    Column(u32, String),
}

impl Name {
    fn table(pair: &[String; 2]) -> Self {
        Self::Table(pair.each_ref().map(|s| s.to_ascii_lowercase()))
    }

    fn column(table_id: u32, name: &str) -> Self {
        Self::Column(table_id, name.to_ascii_lowercase())
    }
}

impl CatalogSnapshot {
    // A restart may read a file that still carries the last rename markers.
    // Retire the old names before checking new ones, disallowing swaps.
    pub(super) fn remember_renames(&mut self) -> Result<()> {
        for t in &self.tables {
            if let Some(old) = &t.rename_from
                && !self.retired.insert(Name::table(old))
            {
                return Err(INVALID);
            }
            for c in &t.columns {
                if let Some(old) = &c.rename_from
                    && !self.retired.insert(Name::column(t.id, old))
                {
                    return Err(INVALID);
                }
            }
        }
        self.check_names()
    }

    fn check_names(&self) -> Result<()> {
        // Keep history bounded even across a long sequence of valid reloads.
        if self.retired.len() > 16_384
            || self.tables.iter().any(|t| {
                self.retired.contains(&Name::table(&t.logical))
                    || t.columns
                        .iter()
                        .any(|c| self.retired.contains(&Name::column(t.id, &c.name)))
            })
        {
            return Err(INVALID);
        }
        Ok(())
    }

    /// Stage an additive same-version update. A semantically unchanged file
    /// retains the current epoch. The live snapshot remains immutable.
    pub fn reload(&self, input: &str) -> Result<Self> {
        let mut next = Self::parse(input)?;
        if self.format < 2
            || next.format != self.format
            || next.role != self.role
            || next.role_id != self.role_id
            || next.database_id != self.database_id
            || next.joins != self.joins
        {
            return Err(INVALID);
        }
        for table in &self.tables {
            let updated = next.by_id(table.id).ok_or(INVALID)?;
            if updated.physical != table.physical || updated.primary_key != table.primary_key {
                return Err(INVALID);
            }
            check_rename(
                &table.logical,
                &updated.logical,
                &table.rename_from,
                &updated.rename_from,
            )?;
            for col in &table.columns {
                let new = updated
                    .columns
                    .iter()
                    .find(|c| c.id == col.id)
                    .ok_or(INVALID)?;
                if col.column != new.column
                    || col.kind != new.kind
                    || col.nullable != new.nullable
                    || col.text_equality != new.text_equality
                    || col.ordinal_prefix != new.ordinal_prefix
                {
                    return Err(INVALID);
                }
                check_rename(&col.name, &new.name, &col.rename_from, &new.rename_from)?;
            }
        }
        // New objects have no previous name. Retaining all old IDs above
        // also prevents reassigning an old column ID to another table.
        for table in &next.tables {
            let old = self.by_id(table.id);
            if (table.rename_from.is_some() && old.is_none())
                || table.columns.iter().any(|c| {
                    c.rename_from.is_some()
                        && !old.is_some_and(|t| t.columns.iter().any(|prev| prev.id == c.id))
                })
            {
                return Err(INVALID);
            }
        }
        next.retired.extend(self.retired.iter().cloned());
        next.check_names()?;
        next.epoch = self
            .epoch
            .checked_add(u64::from(self.digest != next.digest))
            .ok_or(INVALID)?;
        Ok(next)
    }
}

fn check_rename<T: Eq>(
    old: &T,
    new: &T,
    prior_marker: &Option<T>,
    marker: &Option<T>,
) -> Result<()> {
    if old != new && marker.as_ref() != Some(old)
        || old == new && marker.is_some() && marker != prior_marker
    {
        return Err(INVALID);
    }
    Ok(())
}
