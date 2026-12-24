//! Append-only per-entry journal stored as newline-delimited JSON. The first
//! line carries immutable metadata; later lines carry ordered state records.
//! A final incomplete or checksum-invalid line is a torn tail and is ignored;
//! damage before the tail fails closed.

use serde_json::{Value, json};

use super::model::{
    CreatedDir, Digest, DirectoryIdentity, PathBytes, RestoreIntentData, RootIdentity,
    SourceIdentity, TRASH_SCHEMA, TempIdentity, TrashMeta, TrashRecord, TrashState, TrashView,
    TrashXattr,
};

const CHECKSUM_SEED: u64 = 0xcbf29ce484222325;
const CHECKSUM_PRIME: u64 = 0x100000001b3;

fn checksum(bytes: &[u8]) -> u64 {
    let mut value = CHECKSUM_SEED;
    for byte in bytes {
        value ^= u64::from(*byte);
        value = value.wrapping_mul(CHECKSUM_PRIME);
    }
    value
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JournalError {
    Empty,
    Corrupt,
    Schema,
    Sequence,
    Transition { from: TrashState, record: String },
}

fn hex_value(value: &Value) -> Result<String, JournalError> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or(JournalError::Corrupt)
}

fn meta_to_value(meta: &TrashMeta) -> Value {
    json!({
        "schema": meta.schema,
        "entry_id": meta.entry_id,
        "data_root": {"dev": meta.data_root.dev, "ino": meta.data_root.ino},
        "euid": meta.euid,
        "original_parent": meta.original_parent.iter().map(|p| p.0.clone()).collect::<Vec<_>>(),
        "original_leaf": meta.original_leaf.0,
        "parent_identity": meta.parent_identity.as_ref().map(|p| json!({"dev": p.dev, "ino": p.ino})),
        "document_id": meta.document_id,
        "display_name": meta.display_name,
        "deleted_at_unix_secs": meta.deleted_at_unix_secs,
        "source": {
            "dev": meta.source.dev, "ino": meta.source.ino, "size": meta.source.size,
            "mtime_nanos": meta.source.mtime_nanos.to_string(), "mode": meta.source.mode,
        },
        "payload_len": meta.payload_len,
        "payload_sha256": meta.payload_sha256.0,
        "xattrs": meta.xattrs.iter().map(|xattr| json!({
            "name": xattr.name.0, "value": xattr.value.0,
        })).collect::<Vec<_>>(),
    })
}

fn meta_from_value(value: &Value) -> Result<TrashMeta, JournalError> {
    let root = value.get("data_root").ok_or(JournalError::Corrupt)?;
    let source = value.get("source").ok_or(JournalError::Corrupt)?;
    let parent = value
        .get("original_parent")
        .and_then(Value::as_array)
        .ok_or(JournalError::Corrupt)?;
    let parent_identity = match value.get("parent_identity") {
        Some(Value::Object(_)) => {
            let p = value.get("parent_identity").ok_or(JournalError::Corrupt)?;
            Some(DirectoryIdentity {
                dev: p
                    .get("dev")
                    .and_then(Value::as_u64)
                    .ok_or(JournalError::Corrupt)?,
                ino: p
                    .get("ino")
                    .and_then(Value::as_u64)
                    .ok_or(JournalError::Corrupt)?,
            })
        }
        Some(Value::Null) | None => None,
        _ => return Err(JournalError::Corrupt),
    };
    let mtime = source
        .get("mtime_nanos")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<i128>().ok())
        .ok_or(JournalError::Corrupt)?;
    Ok(TrashMeta {
        schema: value
            .get("schema")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or(JournalError::Corrupt)?,
        entry_id: value
            .get("entry_id")
            .and_then(Value::as_str)
            .ok_or(JournalError::Corrupt)?
            .to_owned(),
        data_root: RootIdentity {
            dev: root
                .get("dev")
                .and_then(Value::as_u64)
                .ok_or(JournalError::Corrupt)?,
            ino: root
                .get("ino")
                .and_then(Value::as_u64)
                .ok_or(JournalError::Corrupt)?,
        },
        euid: value
            .get("euid")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or(JournalError::Corrupt)?,
        original_parent: parent
            .iter()
            .map(|p| hex_value(p).map(PathBytes))
            .collect::<Result<Vec<_>, _>>()?,
        original_leaf: PathBytes(hex_value(
            value.get("original_leaf").ok_or(JournalError::Corrupt)?,
        )?),
        parent_identity,
        document_id: value
            .get("document_id")
            .and_then(Value::as_str)
            .map(str::to_owned),
        display_name: value
            .get("display_name")
            .and_then(Value::as_str)
            .ok_or(JournalError::Corrupt)?
            .to_owned(),
        deleted_at_unix_secs: value
            .get("deleted_at_unix_secs")
            .and_then(Value::as_u64)
            .ok_or(JournalError::Corrupt)?,
        source: SourceIdentity {
            dev: source
                .get("dev")
                .and_then(Value::as_u64)
                .ok_or(JournalError::Corrupt)?,
            ino: source
                .get("ino")
                .and_then(Value::as_u64)
                .ok_or(JournalError::Corrupt)?,
            size: source
                .get("size")
                .and_then(Value::as_u64)
                .ok_or(JournalError::Corrupt)?,
            mtime_nanos: mtime,
            mode: source
                .get("mode")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or(JournalError::Corrupt)?,
        },
        payload_len: value
            .get("payload_len")
            .and_then(Value::as_u64)
            .ok_or(JournalError::Corrupt)?,
        payload_sha256: Digest(
            value
                .get("payload_sha256")
                .and_then(Value::as_str)
                .ok_or(JournalError::Corrupt)?
                .to_owned(),
        ),
        xattrs: match value.get("xattrs") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| {
                    Ok(TrashXattr {
                        name: PathBytes(hex_value(item.get("name").ok_or(JournalError::Corrupt)?)?),
                        value: PathBytes(hex_value(
                            item.get("value").ok_or(JournalError::Corrupt)?,
                        )?),
                    })
                })
                .collect::<Result<Vec<_>, JournalError>>()?,
            _ => return Err(JournalError::Corrupt),
        },
    })
}

fn record_to_value(record: &TrashRecord) -> Value {
    match record {
        TrashRecord::Captured => json!({"kind": "Captured"}),
        TrashRecord::RetireIntent {
            quarantine_name,
            source,
            content_sha256,
        } => json!({
            "kind": "RetireIntent", "quarantine_name": quarantine_name.0,
            "source": {"dev": source.dev, "ino": source.ino, "size": source.size,
                       "mtime_nanos": source.mtime_nanos.to_string(), "mode": source.mode},
            "content_sha256": content_sha256.0,
        }),
        TrashRecord::RetireMismatch => json!({"kind": "RetireMismatch"}),
        TrashRecord::RetireAborted => json!({"kind": "RetireAborted"}),
        TrashRecord::Retired => json!({"kind": "Retired"}),
        TrashRecord::RestoreIntent {
            parent_components,
            created_dirs,
            temp_name,
        } => json!({
            "kind": "RestoreIntent",
            "parent_components": parent_components.iter().map(|p| p.0.clone()).collect::<Vec<_>>(),
            "created_dirs": created_dirs.iter().map(|dir| dir.iter().map(|p| p.0.clone()).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "temp_name": temp_name.0,
        }),
        TrashRecord::RestorePublishing { temp } => json!({
            "kind": "RestorePublishing", "temp": {"dev": temp.dev, "ino": temp.ino, "size": temp.size, "sha256": temp.sha256.0},
        }),
        TrashRecord::RestoreDirsCreated { dirs } => json!({
            "kind": "RestoreDirsCreated",
            "dirs": dirs.iter().map(|d| json!({
                "components": d.components.iter().map(|p| p.0.clone()).collect::<Vec<_>>(),
                "dev": d.dev, "ino": d.ino,
            })).collect::<Vec<_>>(),
        }),
        TrashRecord::RestorePublished => json!({"kind": "RestorePublished"}),
        TrashRecord::RestoreAborted => json!({"kind": "RestoreAborted"}),
        TrashRecord::Restored => json!({"kind": "Restored"}),
        TrashRecord::DeleteIntent => json!({"kind": "DeleteIntent"}),
        TrashRecord::Deleted => json!({"kind": "Deleted"}),
        TrashRecord::NeedsAttention { reason } => {
            json!({"kind": "NeedsAttention", "reason": reason})
        }
    }
}

fn source_from(v: &Value) -> Result<SourceIdentity, JournalError> {
    Ok(SourceIdentity {
        dev: v
            .get("dev")
            .and_then(Value::as_u64)
            .ok_or(JournalError::Corrupt)?,
        ino: v
            .get("ino")
            .and_then(Value::as_u64)
            .ok_or(JournalError::Corrupt)?,
        size: v
            .get("size")
            .and_then(Value::as_u64)
            .ok_or(JournalError::Corrupt)?,
        mtime_nanos: v
            .get("mtime_nanos")
            .and_then(Value::as_str)
            .and_then(|s| s.parse().ok())
            .ok_or(JournalError::Corrupt)?,
        mode: v
            .get("mode")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or(JournalError::Corrupt)?,
    })
}

fn path_list(v: &Value) -> Result<Vec<PathBytes>, JournalError> {
    v.as_array()
        .ok_or(JournalError::Corrupt)?
        .iter()
        .map(|p| hex_value(p).map(PathBytes))
        .collect()
}

fn record_from_value(v: &Value) -> Result<TrashRecord, JournalError> {
    let kind = v
        .get("kind")
        .and_then(Value::as_str)
        .ok_or(JournalError::Corrupt)?;
    Ok(match kind {
        "Captured" => TrashRecord::Captured,
        "RetireIntent" => TrashRecord::RetireIntent {
            quarantine_name: PathBytes(hex_value(
                v.get("quarantine_name").ok_or(JournalError::Corrupt)?,
            )?),
            source: source_from(v.get("source").ok_or(JournalError::Corrupt)?)?,
            content_sha256: Digest(hex_value(
                v.get("content_sha256").ok_or(JournalError::Corrupt)?,
            )?),
        },
        "RetireMismatch" => TrashRecord::RetireMismatch,
        "RetireAborted" => TrashRecord::RetireAborted,
        "Retired" => TrashRecord::Retired,
        "RestoreIntent" => TrashRecord::RestoreIntent {
            parent_components: path_list(v.get("parent_components").ok_or(JournalError::Corrupt)?)?,
            created_dirs: v
                .get("created_dirs")
                .and_then(Value::as_array)
                .ok_or(JournalError::Corrupt)?
                .iter()
                .map(path_list)
                .collect::<Result<Vec<_>, _>>()?,
            temp_name: PathBytes(hex_value(v.get("temp_name").ok_or(JournalError::Corrupt)?)?),
        },
        "RestorePublishing" => {
            let t = v.get("temp").ok_or(JournalError::Corrupt)?;
            TrashRecord::RestorePublishing {
                temp: TempIdentity {
                    dev: t
                        .get("dev")
                        .and_then(Value::as_u64)
                        .ok_or(JournalError::Corrupt)?,
                    ino: t
                        .get("ino")
                        .and_then(Value::as_u64)
                        .ok_or(JournalError::Corrupt)?,
                    size: t
                        .get("size")
                        .and_then(Value::as_u64)
                        .ok_or(JournalError::Corrupt)?,
                    sha256: Digest(hex_value(t.get("sha256").ok_or(JournalError::Corrupt)?)?),
                },
            }
        }
        "RestoreDirsCreated" => {
            let dirs = v
                .get("dirs")
                .and_then(Value::as_array)
                .ok_or(JournalError::Corrupt)?
                .iter()
                .map(|d| {
                    Ok(CreatedDir {
                        components: path_list(d.get("components").ok_or(JournalError::Corrupt)?)?,
                        dev: d
                            .get("dev")
                            .and_then(Value::as_u64)
                            .ok_or(JournalError::Corrupt)?,
                        ino: d
                            .get("ino")
                            .and_then(Value::as_u64)
                            .ok_or(JournalError::Corrupt)?,
                    })
                })
                .collect::<Result<Vec<_>, JournalError>>()?;
            TrashRecord::RestoreDirsCreated { dirs }
        }
        "RestorePublished" => TrashRecord::RestorePublished,
        "RestoreAborted" => TrashRecord::RestoreAborted,
        "Restored" => TrashRecord::Restored,
        "DeleteIntent" => TrashRecord::DeleteIntent,
        "Deleted" => TrashRecord::Deleted,
        "NeedsAttention" => TrashRecord::NeedsAttention {
            reason: v
                .get("reason")
                .and_then(Value::as_str)
                .ok_or(JournalError::Corrupt)?
                .to_owned(),
        },
        _ => return Err(JournalError::Corrupt),
    })
}

fn next_state(current: TrashState, record: &TrashRecord) -> Option<TrashState> {
    use TrashRecord::*;
    Some(match (current, record) {
        (TrashState::Captured, RetireIntent { .. }) => TrashState::RetireIntent,
        (TrashState::Captured, RetireAborted) => TrashState::RetireAborted,
        (TrashState::RetireIntent, RetireMismatch) => TrashState::RetireMismatch,
        (TrashState::RetireIntent, Retired) => TrashState::Retired,
        (TrashState::RetireIntent, RetireAborted) => TrashState::RetireAborted,
        (TrashState::RetireMismatch, RetireAborted) => TrashState::RetireAborted,
        (TrashState::Retired, RestoreIntent { .. }) => TrashState::RestoreIntent,
        (TrashState::RestoreIntent, RestoreDirsCreated { .. }) => TrashState::RestoreDirs,
        (TrashState::RestoreIntent, RestorePublishing { .. }) => TrashState::RestorePublishing,
        (TrashState::RestoreIntent, RestoreAborted) => TrashState::RestoreAborted,
        (TrashState::RestoreDirs, RestorePublishing { .. }) => TrashState::RestorePublishing,
        (TrashState::RestoreDirs, RestoreAborted) => TrashState::RestoreAborted,
        (TrashState::RestorePublishing, RestorePublished) => TrashState::RestorePublished,
        (TrashState::RestorePublishing, RestoreAborted) => TrashState::RestoreAborted,
        (TrashState::RestorePublished, Restored) => TrashState::Restored,
        (TrashState::RestoreAborted, Retired) => TrashState::Retired,
        (TrashState::Retired, DeleteIntent) => TrashState::DeleteIntent,
        (TrashState::DeleteIntent, Deleted) => TrashState::Deleted,
        (_, NeedsAttention { .. }) => TrashState::NeedsAttention,
        _ => return None,
    })
}

fn canonical_value(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn line_with_checksum(mut object: Value, payload: &Value) -> Option<String> {
    let digest = format!("{:016x}", checksum(canonical_value(payload).as_bytes()));
    object
        .as_object_mut()?
        .insert("checksum".to_owned(), Value::String(digest));
    let mut text = serde_json::to_string(&object).ok()?;
    text.push('\n');
    Some(text)
}

fn verify_line(value: &Value, payload: Value) -> Result<(), JournalError> {
    let expected = format!("{:016x}", checksum(canonical_value(&payload).as_bytes()));
    if value.get("checksum").and_then(Value::as_str) != Some(expected.as_str()) {
        return Err(JournalError::Corrupt);
    }
    Ok(())
}

fn validate_meta(meta: &TrashMeta) -> Result<(), JournalError> {
    if meta.schema != TRASH_SCHEMA
        || meta.entry_id.is_empty()
        || meta.original_leaf.to_bytes().is_none()
        || meta
            .original_leaf
            .to_bytes()
            .is_some_and(|b| b.is_empty() || b.contains(&b'/'))
        || meta.original_parent.iter().any(|part| {
            part.to_bytes()
                .is_none_or(|b| b.is_empty() || b == b"." || b == b".." || b.contains(&b'/'))
        })
        || meta.payload_sha256.to_bytes().is_none()
        || meta.xattrs.len() > 64
        || meta.xattrs.iter().any(|xattr| {
            xattr
                .name
                .to_bytes()
                .is_none_or(|name| name.is_empty() || name.contains(&0) || name.contains(&b'/'))
                || xattr.value.to_bytes().is_none()
        })
        || meta
            .xattrs
            .iter()
            .map(|xattr| {
                xattr.name.to_bytes().map(|n| n.len()).unwrap_or(0)
                    + xattr.value.to_bytes().map(|v| v.len()).unwrap_or(0)
            })
            .sum::<usize>()
            > 64 * 1024
    {
        return Err(JournalError::Schema);
    }
    Ok(())
}

/// Encode the immutable first line. `Captured` is appended separately only
/// after the payload is complete, hashed and fsynced.
pub fn encode_initial(meta: &TrashMeta) -> Option<String> {
    validate_meta(meta).ok()?;
    let value = meta_to_value(meta);
    line_with_checksum(json!({"seq": 0, "meta": value}), &value)
}

pub fn encode_record(seq: u64, record: &TrashRecord) -> Option<String> {
    let value = record_to_value(record);
    line_with_checksum(json!({"seq": seq, "record": value}), &value)
}

pub fn encode_next(view: &TrashView, seq: u64, record: &TrashRecord) -> Option<String> {
    next_state(view.state, record)?;
    encode_record(seq, record)
}

/// Decode a journal. A checksum failure on the last complete-looking line is
/// accepted as a torn tail; any earlier failure is corruption.
pub fn decode_journal(bytes: &[u8]) -> Result<TrashView, JournalError> {
    let text = std::str::from_utf8(bytes).map_err(|_| JournalError::Corrupt)?;
    if text.is_empty() {
        return Err(JournalError::Empty);
    }
    let mut parts = text.split_inclusive('\n').peekable();
    let first = parts.next().ok_or(JournalError::Empty)?;
    let first_value: Value =
        serde_json::from_str(first.trim_end_matches('\n')).map_err(|_| JournalError::Corrupt)?;
    if first_value.get("seq").and_then(Value::as_u64) != Some(0) {
        return Err(JournalError::Sequence);
    }
    let meta_value = first_value
        .get("meta")
        .cloned()
        .ok_or(JournalError::Corrupt)?;
    verify_line(&first_value, meta_value.clone())?;
    let meta = meta_from_value(&meta_value)?;
    validate_meta(&meta)?;
    let mut state = TrashState::Captured;
    let mut attention = None;
    let mut quarantine = None;
    let mut published = None;
    let mut restore_intent = None;
    let mut created_dirs = Vec::new();
    let mut seq = 1u64;
    while let Some(part) = parts.next() {
        let is_last = parts.peek().is_none();
        if !part.ends_with('\n') && is_last {
            break;
        }
        let value: Value = match serde_json::from_str(part.trim_end_matches('\n')) {
            Ok(value) => value,
            Err(_) if is_last => break,
            Err(_) => return Err(JournalError::Corrupt),
        };
        let record_value = value.get("record").cloned().ok_or(JournalError::Corrupt)?;
        if verify_line(&value, record_value.clone()).is_err() {
            if is_last {
                break;
            } else {
                return Err(JournalError::Corrupt);
            }
        }
        if value.get("seq").and_then(Value::as_u64) != Some(seq) {
            return Err(JournalError::Sequence);
        }
        let record = record_from_value(&record_value)?;
        let next = next_state(state, &record).ok_or_else(|| JournalError::Transition {
            from: state,
            record: format!("{record:?}"),
        })?;
        match &record {
            TrashRecord::RetireIntent {
                quarantine_name, ..
            } => quarantine = quarantine_name.to_bytes(),
            TrashRecord::RestorePublishing { temp } => published = Some(temp.clone()),
            TrashRecord::RestoreDirsCreated { dirs } => created_dirs = dirs.clone(),
            TrashRecord::RestoreIntent {
                parent_components,
                created_dirs,
                temp_name,
            } => {
                restore_intent = Some(RestoreIntentData {
                    parent_components: parent_components.clone(),
                    created_dirs: created_dirs.clone(),
                    temp_name: temp_name.clone(),
                });
            }
            TrashRecord::NeedsAttention { reason } => attention = Some(reason.clone()),
            _ => {}
        }
        state = next;
        seq += 1;
    }
    Ok(TrashView {
        meta,
        state,
        attention,
        quarantine,
        published_target_identity: published,
        restore_intent,
        created_dirs,
    })
}
