//! Format 6 and 7 root paging. Occurrences are zero based and bind slots one based.
//! These descriptors never carry client SQL, parameter values or table aliases.
use crate::{BindValue, MAX_ROWS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageBounds {
    Top { take: usize },
    OffsetFetch { skip: usize, take: usize },
}

impl PageBounds {
    /// One named parameter can play both roles. Check each use independently.
    pub fn valid(self, params: &[BindValue]) -> bool {
        let valid = |slot: usize, min: i32, max: i32| {
            matches!(slot.checked_sub(1).and_then(|i|params.get(i)),
                Some(BindValue::Int(Some(n))) if (min..=max).contains(n))
        };
        match self {
            Self::Top { take } => valid(take, 0, MAX_ROWS as i32),
            Self::OffsetFetch { skip, take } => {
                valid(skip, 0, i32::MAX) && valid(take, 1, MAX_ROWS as i32)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageOrder {
    pub field: (u8, u32),
    pub descending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PageDomain {
    Join,
    Group {
        keys: Vec<(u8, u32)>,
    },
    Distinct {
        wrapper: bool,
    },
    Exists,
    /// Format 7 only. All grouping keys live in ReadProof.groups.
    JoinedGroup,
    /// Format 7 only. PK coverage must be independently established under lock.
    UniqueLookup,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PageSpec {
    pub bounds: PageBounds,
    pub order: Vec<PageOrder>,
    pub domain: PageDomain,
}

impl PageSpec {
    /// Only the local checks. Both adapters must still establish key coverage
    /// using the resolved occurrences, output origins and verified catalog.
    pub fn valid_shape(&self, params: &[BindValue]) -> bool {
        if self.domain == PageDomain::UniqueLookup {
            return self.order.is_empty()
                && self.bounds == (PageBounds::Top { take: 1 })
                && matches!(params.first(), Some(BindValue::Int(Some(2))));
        }
        (1..=8).contains(&self.order.len())
            && self
                .order
                .iter()
                .enumerate()
                .all(|(i, term)| !self.order[..i].iter().any(|t| t.field == term.field))
            && self.bounds.valid(params)
            && match &self.domain {
                PageDomain::Group { keys } => {
                    (1..=8).contains(&keys.len())
                        && keys.iter().enumerate().all(|(i, k)| !keys[..i].contains(k))
                }
                _ => true,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unique_lookup_only_relaxes_order_for_the_bound_two() {
        let mut spec = PageSpec {
            bounds: PageBounds::Top { take: 1 },
            domain: PageDomain::UniqueLookup,
            order: Vec::new(),
        };
        let params = [BindValue::Int(Some(2))];
        assert!(spec.valid_shape(&params));
        for n in [None, Some(0), Some(1), Some(3)] {
            assert!(!spec.valid_shape(&[BindValue::Int(n)]));
        }
        spec.bounds = PageBounds::Top { take: 2 };
        assert!(!spec.valid_shape(&[BindValue::Int(Some(0)), BindValue::Int(Some(2))]));
        spec.bounds = PageBounds::Top { take: 1 };
        spec.order.push(PageOrder {
            field: (0, 1),
            descending: false,
        });
        assert!(!spec.valid_shape(&params));
        spec.domain = PageDomain::JoinedGroup;
        assert!(spec.valid_shape(&params));
        spec.order.clear();
        assert!(!spec.valid_shape(&params));
    }

    #[test]
    fn shared_offset_and_fetch_must_satisfy_both_roles() {
        let shared = PageBounds::OffsetFetch { skip: 1, take: 1 };
        let zero = BindValue::Int(Some(0));
        let max = BindValue::Int(Some(1000));
        assert!(!shared.valid(std::slice::from_ref(&zero)));
        assert!(PageBounds::Top { take: 1 }.valid(&[zero]));
        assert!(shared.valid(std::slice::from_ref(&max)));
        assert!(
            PageBounds::OffsetFetch { skip: 2, take: 1 }
                .valid(&[max, BindValue::Int(Some(i32::MAX))])
        );
        for bad in [Some(-1), None, Some(1001)] {
            assert!(!shared.valid(&[BindValue::Int(bad)]));
        }
        assert!(!PageBounds::Top { take: 0 }.valid(&[BindValue::Int(Some(1))]));
    }
}
