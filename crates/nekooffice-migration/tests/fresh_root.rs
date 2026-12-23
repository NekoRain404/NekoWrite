//! NKO-129 fresh empty root protocol: bounded record codec, checked-absent
//! binding and separate created/observed structural receipts. No filesystem
//! access is exercised; every observation is an injected fixture.
#[path = "fresh_root/binding.rs"]
mod binding;
#[path = "fresh_root/codec.rs"]
mod codec;
#[path = "fresh_root/fixture.rs"]
mod fixture;
#[path = "fresh_root/storage.rs"]
mod storage;
#[path = "fresh_root/validation.rs"]
mod validation;
