//! NKO-106/112/115 settings persistence app slice: UI, root-linked service and
//! color-scheme application. Storage owns codecs/queue/DTOs; platform owns the
//! settings file port; this module only orchestrates exact states and copy.

mod font_panel;
mod panel;
mod panel_status;
mod root_link;
mod service;
pub(crate) mod status;

pub(crate) use panel::settings_panel;
pub(crate) use service::SettingsUi;
