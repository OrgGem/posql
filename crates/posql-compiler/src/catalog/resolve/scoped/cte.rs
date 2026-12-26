//! Linear, nonrecursive WITH chains. No catalog entry or physical table
//! identity is ever synthesized for the intermediate outputs.
use super::*;
use sqlparser::ast::{Cte, ObjectNamePart, TableAlias, TableFactor, With};

impl Resolver<'_, '_> {
    pub(super) fn definitions<'q>(&mut self, with: &'q With) -> Result<&'q str> {
        if with.recursive || !(1..=ScopedPlan::MAX_CTES).contains(&with.cte_tables.len()) {
            return Err(UNSUPPORTED);
        }
        let mut names: Vec<&str> = Vec::new();
        for def in &with.cte_tables {
            let Cte {
                alias:
                    TableAlias {
                        name,
                        columns,
                        at: None,
                        explicit: _,
                    },
                query,
                from: None,
                materialized: None,
                closing_paren_token: _,
            } = def
            else {
                return Err(UNSUPPORTED);
            };
            let name = identifier(name)?;
            if !columns.is_empty()
                || names.iter().any(|s| s.eq_ignore_ascii_case(name))
                || self
                    .catalog
                    .tables()
                    .iter()
                    .any(|t| t.logical[1].eq_ignore_ascii_case(name))
            {
                return Err(UNSUPPORTED);
            }
            self.select(query, Entry::Cte(names.last().copied()))?;
            names.push(name);
        }
        names.pop().ok_or(UNSUPPORTED)
    }

    pub(super) fn group(&mut self, local: Local<'_>, groups: &[Expr]) -> Result<()> {
        let group = match groups {
            [] => None,
            [expr] => {
                self.binds.budget.charge(1)?;
                Some(self.field(local, expr)?.0.key)
            }
            _ => return Err(UNSUPPORTED),
        };
        let scope = self.scope_mut(local.id);
        let mut aggregate = false;
        for o in &scope.outputs {
            match o.value {
                ScopeValue::CountStar | ScopeValue::Max(_) => aggregate = true,
                ScopeValue::Field(k) if group.is_none_or(|key| key == k) => (),
                _ => return Err(UNSUPPORTED),
            }
        }
        if aggregate != group.is_some() {
            return Err(UNSUPPORTED);
        }
        scope.group = group;
        Ok(())
    }
}

pub(super) fn reference<'q>(relation: &'q TableFactor, previous: &str) -> Result<&'q str> {
    let (name, alias) = Relation::parts(relation)?;
    let [ObjectNamePart::Identifier(id)] = name.0.as_slice() else {
        return Err(UNSUPPORTED);
    };
    if !identifier(id)?.eq_ignore_ascii_case(previous) {
        return Err(UNSUPPORTED);
    }
    alias.ok_or(UNSUPPORTED)
}
