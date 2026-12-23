//! NKO-101/103 selected-file protocol: raw absolute path validation, bounded
//! write requests and the create-only port. No filesystem IO is exercised.

#[path = "selected_file/contract.rs"]
mod selected_file_contract;
#[path = "selected_file/path.rs"]
mod selected_file_path;
#[path = "selected_file/request.rs"]
mod selected_file_request;
