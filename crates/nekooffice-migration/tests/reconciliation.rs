//! NKO-118/129 pending migration intent read-only review: checked binding,
//! read-only service mapping and path derivation parity. All port effects are
//! faked; no filesystem access happens in these tests.

#[path = "reconciliation/fixture.rs"]
mod fixture;
#[path = "reconciliation/binding.rs"]
mod reconciliation_binding;
#[path = "reconciliation/derive.rs"]
mod reconciliation_derive;
#[path = "reconciliation/record.rs"]
mod reconciliation_record;
#[path = "reconciliation/service.rs"]
mod reconciliation_service;
