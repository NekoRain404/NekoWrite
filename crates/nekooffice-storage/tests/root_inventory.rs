//! NKO-118/129 storage root-inventory protocol: raw names, entry shapes,
//! listing bounds, checked size sums, truncation consistency and the shared
//! presentation escaper. No filesystem IO is exercised.

#[path = "root_inventory/escape.rs"]
mod root_inventory_escape;
#[path = "root_inventory/listing.rs"]
mod root_inventory_listing;
#[path = "root_inventory/names.rs"]
mod root_inventory_names;
