use super::{Op, Rel, TypeResolver};
use crate::{
    ast::Value,
    compiler::lowering::values::{err, path},
    i18n::tr,
    model::{Backoff, ContainerRole, Delivery, Ordering, Runtime},
};

pub(super) const KEYS: &[&str] = &[
    "timeout",
    "retry",
    "backoff",
    "idempotent",
    "delivery",
    "ordering",
    "retention",
    "deadLetter",
    "consumerGroup",
];

pub(super) fn read(types: &mut TypeResolver<'_>, rel: &Rel, op: Op) -> Option<Runtime> {
    let mut result = Runtime::default();
    let mut used = false;
    let messaging = matches!(op, Op::Publish | Op::Subscribe);
    for p in &rel.props {
        let key = p.key.name.as_str();
        if !KEYS.contains(&key) {
            continue;
        }
        used = true;
        let valid = !op.is_structural()
            && p.block.is_none()
            && match (key, p.values.as_slice()) {
                ("timeout", [Value::Duration(n, _)]) if *n > 0 => {
                    result.timeout_ms = Some(*n);
                    true
                }
                ("retry", [Value::Int(n, _)]) => {
                    result.retry = Some(*n);
                    true
                }
                ("backoff", [v]) => {
                    result.backoff = v.word().and_then(Backoff::parse);
                    result.backoff.is_some()
                }
                ("idempotent", []) => {
                    result.idempotent = true;
                    true
                }
                ("delivery", [v]) if messaging => {
                    result.delivery = v.word().and_then(Delivery::parse);
                    result.delivery.is_some()
                }
                ("ordering", [v]) if messaging => {
                    result.ordering = v.word().and_then(Ordering::parse);
                    result.ordering.is_some()
                }
                ("retention", [Value::Duration(n, _)]) if messaging && *n > 0 => {
                    result.retention_ms = Some(*n);
                    true
                }
                ("consumerGroup", [Value::Text(t)]) if op == Op::Subscribe && !t.value.trim().is_empty() => {
                    result.consumer_group = Some(t.value.clone());
                    true
                }
                ("deadLetter", [v]) if messaging => {
                    if let Some(target) = path(v)
                        && let Some(i) = types.resolve(rel.scope, target)
                        && types.tree.info[i].container_role == Some(ContainerRole::Queue)
                    {
                        result.dead_letter = Some(types.tree.symbols.nodes[i].path.clone());
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            };
        if !valid {
            err(
                types.diags,
                "E408",
                p.span,
                tr(
                    format!("invalid `{key}` for `{}`", op.as_str()),
                    format!("`{key}` tidak valid untuk `{}`", op.as_str()),
                ),
            );
        }
    }
    if result.backoff.is_some() && result.retry.unwrap_or(0) == 0 {
        err(
            types.diags,
            "E408",
            rel.span,
            tr(
                "backoff needs a positive retry count",
                "backoff memerlukan retry positif",
            ),
        );
    }
    used.then_some(result)
}
