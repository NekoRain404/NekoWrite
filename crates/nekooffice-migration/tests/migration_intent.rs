//! NKO-118/129 pending migration intent marker protocol: record codec, checked
//! legacy-only binding and create-only service mapping. All OS effects are
//! faked; the real Linux adapter is exercised by the platform probe.

#[path = "migration_intent/fixture.rs"]
mod fixture;
#[path = "migration_intent/binding.rs"]
mod migration_intent_binding;
#[path = "migration_intent/codec.rs"]
mod migration_intent_codec;
#[path = "migration_intent/service.rs"]
mod migration_intent_service;
