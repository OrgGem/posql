use super::*;
use sqlparser::ast::{BinaryOperator, InTarget};

impl Resolver<'_, '_> {
    pub(super) fn foreign_key(&self, from: Field, to: Field) -> Result<ScopeEdge> {
        let (ScopeField::Base(fk), ScopeField::Base(pk)) = (from.key, to.key) else {
            return Err(UNSUPPORTED);
        };
        let tables = &self.plan.graph.tables;
        let pair = (
            [tables[from.scope as usize], fk],
            [tables[to.scope as usize], pk],
        );
        if !self.catalog.joins().contains(&pair) {
            return Err(UNSUPPORTED);
        }
        Ok(ScopeEdge {
            from: (from.scope, fk),
            to: (to.scope, pk),
        })
    }

    pub(super) fn condition<'q>(
        &mut self,
        block: &mut Block<'q>,
        expr: &'q Expr,
        depth: usize,
    ) -> Result<Condition> {
        self.binds.budget.charge(depth)?;
        let depth = depth + 1;
        let source = block.local;
        match expr {
            Expr::Nested(expr) => self.condition(block, expr, depth),
            Expr::BinaryOp {
                left,
                op: BinaryOperator::And,
                right,
            } => Ok(Condition::And(
                Box::new(self.condition(block, left, depth)?),
                Box::new(self.condition(block, right, depth)?),
            )),
            Expr::BinaryOp { left, op, right } => {
                let comparison = Comparison::parse(op)?;
                let a = self.operand(block, left, depth)?;
                let b = self.operand(block, right, depth)?;
                if (matches!(a, Term::Scalar(_)) && !matches!(b, Term::Bind(_)))
                    || (matches!(b, Term::Scalar(_)) && !matches!(a, Term::Bind(_)))
                {
                    return Err(UNSUPPORTED);
                }
                // Only a direct equality can authorize a reference to the
                // parent. The grammar admits AND but never OR or unary NOT.
                let outer = |v: &Term| matches!(v, Term::Field(f) if f.scope != source.id);
                if outer(&a) || outer(&b) {
                    let (Term::Field(x), Term::Field(y)) = (&a, &b) else {
                        return Err(UNSUPPORTED);
                    };
                    if block.edge.is_some()
                        || x.scope == y.scope
                        || !matches!(comparison, Comparison::Eq)
                    {
                        return Err(UNSUPPORTED);
                    }
                    block.edge = Some(
                        self.foreign_key(*x, *y)
                            .or_else(|_| self.foreign_key(*y, *x))?,
                    );
                }
                Ok(Condition::Compare(a, comparison, b))
            }
            Expr::IsNull(inner) | Expr::IsNotNull(inner) => {
                self.binds.budget.charge(depth)?;
                let (field, _) = self.field(source, inner)?;
                Ok(Condition::Null(field, matches!(expr, Expr::IsNotNull(_))))
            }
            Expr::Exists { subquery, negated }
                if block
                    .parent
                    .is_none_or(|p| matches!(p.op, SubqueryOp::Exists | SubqueryOp::NotExists)) =>
            {
                let op = if *negated {
                    SubqueryOp::NotExists
                } else {
                    SubqueryOp::Exists
                };
                let child = self.select(
                    subquery,
                    Entry::Child(Parent {
                        source,
                        op,
                        key: None,
                    }),
                )?;
                Ok(Condition::Exists(child, *negated))
            }
            Expr::In {
                expr,
                target: InTarget::Subquery(query),
                negated,
                global: false,
            } if block.parent.is_none() => {
                self.binds.budget.charge(depth)?;
                let (field, _) = self.field(source, expr)?;
                let op = if *negated {
                    SubqueryOp::NotIn
                } else {
                    SubqueryOp::In
                };
                let child = self.select(
                    query,
                    Entry::Child(Parent {
                        source,
                        op,
                        key: Some(field.key),
                    }),
                )?;
                Ok(Condition::In(field, child, *negated))
            }
            _ => Err(UNSUPPORTED),
        }
    }

    fn operand<'q>(&mut self, block: &Block<'q>, expr: &'q Expr, depth: usize) -> Result<Term> {
        self.binds.budget.charge(depth)?;
        match expr {
            Expr::Subquery(query) if block.parent.is_none() => {
                let parent = Parent {
                    source: block.local,
                    op: SubqueryOp::ScalarWhere,
                    key: None,
                };
                return Ok(Term::Scalar(self.select(query, Entry::Child(parent))?));
            }
            Expr::Identifier(id) if id.value.starts_with('@') => (),
            Expr::Identifier(_) | Expr::CompoundIdentifier(_) => {
                let mut visible = block.local;
                // Qualifier shadowing is decisive even when the local source
                // has no column by this name. Never retry a failed lookup.
                if let Expr::CompoundIdentifier(parts) = expr
                    && let [owner, _] = parts.as_slice()
                    && !identifier(owner)?.eq_ignore_ascii_case(visible.alias)
                {
                    let parent = block.parent.ok_or(UNSUPPORTED)?;
                    if parent.key.is_some() {
                        return Err(UNSUPPORTED);
                    }
                    visible = parent.source;
                }
                return Ok(Term::Field(self.field(visible, expr)?.0));
            }
            _ => (),
        }
        Ok(Term::Bind(self.slot(block.local.id, expr)?))
    }
}
