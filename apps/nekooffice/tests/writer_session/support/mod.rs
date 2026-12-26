//! Shared fixtures and real-app component hosts for the Writer tests.

mod app;
mod fixtures;
mod scripted;

pub(crate) use app::{
    WriterApp, enabled, present, run_in_engine, set_probe_action, start_writer_app,
    start_writer_app_sized, text, wait_present, wait_text,
};
pub(crate) use fixtures::{
    TempDir, default_ports, docx_bytes, docx_with_text, locale_snapshot, make_note,
    make_note_locale, odt_with_text, picked, picked_too_large, ports_with_codec,
    ports_with_selected,
};
pub(crate) use scripted::{
    CodecStep, Gate, ScriptedCodec, ScriptedFilePort, WriteStep, not_created, real_created,
};
