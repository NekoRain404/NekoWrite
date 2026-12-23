//! NKO-118/129 legacy inventory protocol: checked legacy-only binding,
//! summary validation and presentation. All checks use real `Preflight`
//! fixtures; no filesystem access or port call is exercised.

#[path = "legacy_inventory/binding.rs"]
mod legacy_inventory_binding;
#[path = "legacy_inventory/fixture.rs"]
mod legacy_inventory_fixture;
#[path = "legacy_inventory/summary.rs"]
mod legacy_inventory_summary;
