//! Bounded history record and binding codecs. Header fields are line-oriented
//! and bounded; payload is the exact UTF-8 bytes captured before replacement.

use nekooffice_storage::Fingerprint;
use nekooffice_storage::save_history::{
    HistoryBindingId, HistoryDocumentKey, HistoryPathKey, HistoryVersionId,
    MAX_HISTORY_HEADER_BYTES, MAX_HISTORY_VERSION_BYTES, hex,
};
use sha2::{Digest, Sha256};

const MAGIC: &str = "NKO-HISTORY";
const BINDING_MAGIC: &str = "NKO-HISTORY-BINDING";
const SEPARATOR: &[u8] = b"\n---\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecordMeta {
    pub(crate) document_key: HistoryDocumentKey,
    pub(crate) version_id: HistoryVersionId,
    pub(crate) path_key: HistoryPathKey,
    pub(crate) binding_id: HistoryBindingId,
    pub(crate) sequence: u64,
    pub(crate) captured_at_ms: u64,
    pub(crate) old_fp: String,
    pub(crate) candidate_fp: String,
    pub(crate) bytes_len: u64,
    pub(crate) content_fp: String,
    pub(crate) attempt: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BindingMeta {
    pub(crate) binding_id: HistoryBindingId,
    pub(crate) document_key: HistoryDocumentKey,
    pub(crate) path_key: HistoryPathKey,
    pub(crate) lineage_fp: String,
    pub(crate) next_fp: Option<String>,
    pub(crate) created_at_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodecError {
    TooLarge,
    HeaderTooLarge,
    Malformed,
    Integrity,
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes).as_slice())
}

pub(crate) fn content_fingerprint(bytes: &[u8]) -> Fingerprint {
    Fingerprint(sha256_hex(bytes))
}

pub(crate) fn encode_record(meta: &RecordMeta, payload: &[u8]) -> Result<Vec<u8>, CodecError> {
    if payload.len() as u64 != meta.bytes_len {
        return Err(CodecError::Malformed);
    }
    if meta.content_fp != sha256_hex(payload) {
        return Err(CodecError::Integrity);
    }
    let header = format!(
        "{MAGIC} 1\ndoc={}\nversion={}\npath={}\nbinding={}\nsequence={}\ncaptured_at_ms={}\nold_fp={}\ncandidate_fp={}\nbytes_len={}\ncontent_fp={}\nattempt={}\n",
        meta.document_key.as_str(),
        meta.version_id.as_str(),
        meta.path_key.as_str(),
        meta.binding_id.as_str(),
        meta.sequence,
        meta.captured_at_ms,
        meta.old_fp,
        meta.candidate_fp,
        meta.bytes_len,
        meta.content_fp,
        meta.attempt,
    );
    if header.len() > MAX_HISTORY_HEADER_BYTES {
        return Err(CodecError::HeaderTooLarge);
    }
    let total = header
        .len()
        .checked_add(SEPARATOR.len())
        .and_then(|value| value.checked_add(payload.len()))
        .ok_or(CodecError::TooLarge)?;
    if total > MAX_HISTORY_VERSION_BYTES {
        return Err(CodecError::TooLarge);
    }
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(SEPARATOR);
    out.extend_from_slice(payload);
    Ok(out)
}

fn split_header(raw: &[u8]) -> Result<(&str, &[u8]), CodecError> {
    let position = raw
        .windows(SEPARATOR.len())
        .position(|window| window == SEPARATOR)
        .ok_or(CodecError::Malformed)?;
    if position > MAX_HISTORY_HEADER_BYTES {
        return Err(CodecError::HeaderTooLarge);
    }
    let header = std::str::from_utf8(&raw[..position]).map_err(|_| CodecError::Malformed)?;
    Ok((header, &raw[position + SEPARATOR.len()..]))
}

fn fields(header: &str) -> std::collections::BTreeMap<&str, &str> {
    header
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once('='))
        .collect()
}

pub(crate) fn decode_record(raw: &[u8]) -> Result<(RecordMeta, Vec<u8>), CodecError> {
    if raw.len() > MAX_HISTORY_VERSION_BYTES {
        return Err(CodecError::TooLarge);
    }
    let (header, payload) = split_header(raw)?;
    if !header.starts_with(&format!("{MAGIC} 1\n")) {
        return Err(CodecError::Malformed);
    }
    let fields = fields(header);
    let get = |key: &str| fields.get(key).copied().ok_or(CodecError::Malformed);
    let parse_u64 = |key: &str| -> Result<u64, CodecError> {
        get(key)?.parse().map_err(|_| CodecError::Malformed)
    };
    let meta = RecordMeta {
        document_key: HistoryDocumentKey::new(get("doc")?).ok_or(CodecError::Malformed)?,
        version_id: HistoryVersionId::new(get("version")?).ok_or(CodecError::Malformed)?,
        path_key: HistoryPathKey::new(get("path")?).ok_or(CodecError::Malformed)?,
        binding_id: HistoryBindingId::new(get("binding")?).ok_or(CodecError::Malformed)?,
        sequence: parse_u64("sequence")?,
        captured_at_ms: parse_u64("captured_at_ms")?,
        old_fp: get("old_fp")?.to_owned(),
        candidate_fp: get("candidate_fp")?.to_owned(),
        bytes_len: parse_u64("bytes_len")?,
        content_fp: get("content_fp")?.to_owned(),
        attempt: parse_u64("attempt")?,
    };
    if meta.bytes_len != payload.len() as u64 || meta.content_fp != sha256_hex(payload) {
        return Err(CodecError::Integrity);
    }
    Ok((meta, payload.to_vec()))
}

pub(crate) fn encode_binding(meta: &BindingMeta) -> Result<Vec<u8>, CodecError> {
    let header = format!(
        "{BINDING_MAGIC} 1\nbinding={}\ndoc={}\npath={}\nlineage_fp={}\nnext_fp={}\ncreated_at_ms={}\n",
        meta.binding_id.as_str(),
        meta.document_key.as_str(),
        meta.path_key.as_str(),
        meta.lineage_fp,
        meta.next_fp.as_deref().unwrap_or(""),
        meta.created_at_ms,
    );
    if header.len() > MAX_HISTORY_HEADER_BYTES {
        return Err(CodecError::HeaderTooLarge);
    }
    Ok(header.into_bytes())
}

pub(crate) fn decode_binding(raw: &[u8]) -> Result<BindingMeta, CodecError> {
    if raw.len() > MAX_HISTORY_HEADER_BYTES {
        return Err(CodecError::HeaderTooLarge);
    }
    let header = std::str::from_utf8(raw).map_err(|_| CodecError::Malformed)?;
    if !header.starts_with(&format!("{BINDING_MAGIC} 1\n")) {
        return Err(CodecError::Malformed);
    }
    let fields = fields(header);
    let get = |key: &str| fields.get(key).copied().ok_or(CodecError::Malformed);
    let next = get("next_fp")?;
    Ok(BindingMeta {
        binding_id: HistoryBindingId::new(get("binding")?).ok_or(CodecError::Malformed)?,
        document_key: HistoryDocumentKey::new(get("doc")?).ok_or(CodecError::Malformed)?,
        path_key: HistoryPathKey::new(get("path")?).ok_or(CodecError::Malformed)?,
        lineage_fp: get("lineage_fp")?.to_owned(),
        next_fp: (!next.is_empty()).then(|| next.to_owned()),
        created_at_ms: get("created_at_ms")?
            .parse()
            .map_err(|_| CodecError::Malformed)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(payload: &[u8]) -> RecordMeta {
        RecordMeta {
            document_key: HistoryDocumentKey::new("doc").expect("doc"),
            version_id: HistoryVersionId::new("00000000000000000001-00").expect("version"),
            path_key: HistoryPathKey::new("path").expect("path"),
            binding_id: HistoryBindingId::new("binding").expect("binding"),
            sequence: 1,
            captured_at_ms: 9,
            old_fp: "old".to_owned(),
            candidate_fp: "new".to_owned(),
            bytes_len: payload.len() as u64,
            content_fp: sha256_hex(payload),
            attempt: 2,
        }
    }

    #[test]
    fn record_round_trip_and_integrity() {
        let payload = b"old body";
        let meta = meta(payload);
        let encoded = encode_record(&meta, payload).expect("encode");
        let (decoded, bytes) = decode_record(&encoded).expect("decode");
        assert_eq!(decoded, meta);
        assert_eq!(bytes, payload);
        let mut corrupt = encoded;
        let last = corrupt.len() - 1;
        corrupt[last] ^= 1;
        assert_eq!(decode_record(&corrupt), Err(CodecError::Integrity));
    }

    #[test]
    fn record_total_includes_header_and_is_bounded() {
        let payload = vec![b'a'; MAX_HISTORY_VERSION_BYTES];
        assert_eq!(
            encode_record(&meta(&payload), &payload),
            Err(CodecError::TooLarge)
        );
    }

    #[test]
    fn exact_header_inclusive_twenty_mib_boundary_round_trips_and_over_fails() {
        let mut len = MAX_HISTORY_VERSION_BYTES - 300;
        let (payload, encoded) = loop {
            let payload = vec![b'a'; len];
            let meta = meta(&payload);
            match encode_record(&meta, &payload) {
                Ok(encoded) if encoded.len() == MAX_HISTORY_VERSION_BYTES => {
                    break (payload, encoded);
                }
                Ok(encoded) if encoded.len() < MAX_HISTORY_VERSION_BYTES => {
                    len += MAX_HISTORY_VERSION_BYTES - encoded.len();
                }
                _ => len -= 1,
            }
        };
        assert_eq!(encoded.len(), MAX_HISTORY_VERSION_BYTES);
        let (decoded, bytes) = decode_record(&encoded).expect("decode exact");
        assert_eq!(decoded.bytes_len, payload.len() as u64);
        assert_eq!(bytes, payload);
        let over = vec![b'a'; payload.len() + 1];
        assert_eq!(
            encode_record(&meta(&over), &over),
            Err(CodecError::TooLarge)
        );
    }

    #[test]
    fn binding_round_trip() {
        let meta = BindingMeta {
            binding_id: HistoryBindingId::new("b-one").expect("binding"),
            document_key: HistoryDocumentKey::new("doc-one").expect("doc"),
            path_key: HistoryPathKey::new("path-one").expect("path"),
            lineage_fp: "lineage".to_owned(),
            next_fp: Some("next".to_owned()),
            created_at_ms: 5,
        };
        let raw = encode_binding(&meta).expect("encode");
        assert_eq!(decode_binding(&raw).expect("decode"), meta);
    }
}
