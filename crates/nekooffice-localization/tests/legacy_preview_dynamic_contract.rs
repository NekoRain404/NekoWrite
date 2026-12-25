use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, Message, MessageId, RawMessage};

const EXACT_COPY: &str = r#"legacy_preview.count|Top-level entries listed: {count}|列出的顶层条目：{count}|列出的頂層項目：{count}|一覧表示された最上位エントリ：{count}|나열된 최상위 항목: {count}|Entradas de nivel superior listadas: {count}
legacy_preview.count_truncated|Top-level entries listed: {count} (truncated; more entries may exist)|列出的顶层条目：{count}（已截断；可能存在更多条目）|列出的頂層項目：{count}（已截斷；可能有更多項目）|一覧表示された最上位エントリ：{count}（切り詰め済み。さらにエントリが存在する可能性があります）|나열된 최상위 항목: {count}(잘림, 항목이 더 있을 수 있음)|Entradas de nivel superior listadas: {count} (truncado; pueden existir más entradas)
legacy_preview.types|Listed types: directories {directories}, regular files {regular_files}, symlinks {symlinks}, FIFOs {fifos}, sockets {sockets}, block devices {block_devices}, character devices {character_devices}, unknown {unknown}|列出的类型：目录 {directories}、普通文件 {regular_files}、符号链接 {symlinks}、FIFO {fifos}、套接字 {sockets}、块设备 {block_devices}、字符设备 {character_devices}、未知 {unknown}|列出的類型：目錄 {directories}、一般檔案 {regular_files}、符號連結 {symlinks}、FIFO {fifos}、通訊端 {sockets}、區塊裝置 {block_devices}、字元裝置 {character_devices}、未知 {unknown}|一覧表示された種類：ディレクトリ {directories}、通常ファイル {regular_files}、シンボリックリンク {symlinks}、FIFO {fifos}、ソケット {sockets}、ブロックデバイス {block_devices}、キャラクターデバイス {character_devices}、不明 {unknown}|나열된 유형: 디렉터리 {directories}, 일반 파일 {regular_files}, 심볼릭 링크 {symlinks}, FIFO {fifos}, 소켓 {sockets}, 블록 장치 {block_devices}, 문자 장치 {character_devices}, 알 수 없음 {unknown}|Tipos listados: directorios {directories}, archivos regulares {regular_files}, enlaces simbólicos {symlinks}, FIFO {fifos}, sockets {sockets}, dispositivos de bloque {block_devices}, dispositivos de carácter {character_devices}, desconocidos {unknown}
legacy_preview.size|Listed regular-file sizes (metadata only; contents not read): {bytes} bytes|列出的普通文件大小（仅元数据；不读取内容）：{bytes} 字节|列出的一般檔案大小（僅中繼資料；不讀取內容）：{bytes} 位元組|一覧表示された通常ファイルのサイズ（メタデータのみ。内容は読み取りません）：{bytes} バイト|나열된 일반 파일 크기(메타데이터만, 내용 읽지 않음): {bytes} 바이트|Tamaños de archivos regulares listados (solo metadatos; no se leen contenidos): {bytes} bytes
legacy_preview.size_partial|Listed regular-file sizes (metadata only; contents not read; partial): {bytes} bytes|列出的普通文件大小（仅元数据；不读取内容；部分）：{bytes} 字节|列出的一般檔案大小（僅中繼資料；不讀取內容；部分）：{bytes} 位元組|一覧表示された通常ファイルのサイズ（メタデータのみ。内容は読み取りません。一部）：{bytes} バイト|나열된 일반 파일 크기(메타데이터만, 내용 읽지 않음, 부분): {bytes} 바이트|Tamaños de archivos regulares listados (solo metadatos; no se leen contenidos; parcial): {bytes} bytes
legacy_preview.entry_kind.directory|directory|目录|目錄|ディレクトリ|디렉터리|directorio
legacy_preview.entry_kind.regular_file|regular file|普通文件|一般檔案|通常ファイル|일반 파일|archivo regular
legacy_preview.entry_kind.symlink|symlink (not followed)|符号链接（未跟随）|符號連結（未跟隨）|シンボリックリンク（追跡しない）|심볼릭 링크(따르지 않음)|enlace simbólico (no seguido)
legacy_preview.entry_kind.fifo|FIFO (not opened)|FIFO（未打开）|FIFO（未開啟）|FIFO（開かない）|FIFO(열지 않음)|FIFO (no abierto)
legacy_preview.entry_kind.socket|socket (not opened)|套接字（未打开）|通訊端（未開啟）|ソケット（開かない）|소켓(열지 않음)|socket (no abierto)
legacy_preview.entry_kind.block_device|block device (not opened)|块设备（未打开）|區塊裝置（未開啟）|ブロックデバイス（開かない）|블록 장치(열지 않음)|dispositivo de bloque (no abierto)
legacy_preview.entry_kind.character_device|character device (not opened)|字符设备（未打开）|字元裝置（未開啟）|キャラクターデバイス（開かない）|문자 장치(열지 않음)|dispositivo de carácter (no abierto)
legacy_preview.entry_kind.unknown|unknown type (not opened)|未知类型（未打开）|未知類型（未開啟）|不明な種類（開かない）|알 수 없는 유형(열지 않음)|tipo desconocido (no abierto)
legacy_preview.entry_size|Size: {bytes} bytes (metadata only; contents not read)|大小：{bytes} 字节（仅元数据；不读取内容）|大小：{bytes} 位元組（僅中繼資料；不讀取內容）|サイズ：{bytes} バイト（メタデータのみ。内容は読み取りません）|크기: {bytes} 바이트(메타데이터만, 내용 읽지 않음)|Tamaño: {bytes} bytes (solo metadatos; no se leen contenidos)
legacy_preview.entry_size_not_shown|Size: not shown|大小：未显示|大小：未顯示|サイズ：表示なし|크기: 표시 안 함|Tamaño: no mostrado"#;

const IDS: [(&str, MessageId, &[&str]); 15] = [
    (
        "legacy_preview.count",
        MessageId::LegacyPreviewCount,
        &["count"],
    ),
    (
        "legacy_preview.count_truncated",
        MessageId::LegacyPreviewCountTruncated,
        &["count"],
    ),
    (
        "legacy_preview.types",
        MessageId::LegacyPreviewTypes,
        &[
            "directories",
            "regular_files",
            "symlinks",
            "fifos",
            "sockets",
            "block_devices",
            "character_devices",
            "unknown",
        ],
    ),
    (
        "legacy_preview.size",
        MessageId::LegacyPreviewSize,
        &["bytes"],
    ),
    (
        "legacy_preview.size_partial",
        MessageId::LegacyPreviewSizePartial,
        &["bytes"],
    ),
    (
        "legacy_preview.entry_kind.directory",
        MessageId::LegacyPreviewEntryKindDirectory,
        &[],
    ),
    (
        "legacy_preview.entry_kind.regular_file",
        MessageId::LegacyPreviewEntryKindRegularFile,
        &[],
    ),
    (
        "legacy_preview.entry_kind.symlink",
        MessageId::LegacyPreviewEntryKindSymlink,
        &[],
    ),
    (
        "legacy_preview.entry_kind.fifo",
        MessageId::LegacyPreviewEntryKindFifo,
        &[],
    ),
    (
        "legacy_preview.entry_kind.socket",
        MessageId::LegacyPreviewEntryKindSocket,
        &[],
    ),
    (
        "legacy_preview.entry_kind.block_device",
        MessageId::LegacyPreviewEntryKindBlockDevice,
        &[],
    ),
    (
        "legacy_preview.entry_kind.character_device",
        MessageId::LegacyPreviewEntryKindCharacterDevice,
        &[],
    ),
    (
        "legacy_preview.entry_kind.unknown",
        MessageId::LegacyPreviewEntryKindUnknown,
        &[],
    ),
    (
        "legacy_preview.entry_size",
        MessageId::LegacyPreviewEntrySize,
        &["bytes"],
    ),
    (
        "legacy_preview.entry_size_not_shown",
        MessageId::LegacyPreviewEntrySizeNotShown,
        &[],
    ),
];

fn sample_message(id: MessageId, value: &str) -> Message {
    Message {
        id,
        args: id
            .argument_names()
            .iter()
            .map(|name| {
                (
                    *name,
                    nekooffice_localization::MessageArg::Text(value.to_owned()),
                )
            })
            .collect(),
    }
}

fn expected_with_value(template: &str, value: &str) -> String {
    [
        "count",
        "directories",
        "regular_files",
        "symlinks",
        "fifos",
        "sockets",
        "block_devices",
        "character_devices",
        "unknown",
        "bytes",
    ]
    .into_iter()
    .fold(template.to_owned(), |text, name| {
        text.replace(&format!("{{{name}}}"), value)
    })
}

#[test]
fn legacy_preview_dynamic_ids_keys_args_plural_and_critical_are_frozen() {
    let set = builtin_catalogs().expect("builtins validate");
    for (key, id, args) in IDS {
        assert_eq!(id.key(), key);
        assert!(MessageId::ALL.contains(&id));
        assert_eq!(id.argument_names(), args, "{key}");
        assert!(!id.plural(), "{key}");
        assert!(!id.critical(), "{key}");
        for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
            let resolved = set
                .resolve(&LanguageTag::parse(locale).expect("tag"))
                .expect("locale");
            let rendered = resolved.render(&sample_message(id, "7")).expect("render");
            assert!(
                !rendered.is_empty() && !rendered.contains('{'),
                "{locale} {key}: {rendered:?}"
            );
        }
    }
}

#[test]
fn legacy_preview_dynamic_ids_keep_frozen_insertion_window() {
    let all = MessageId::ALL;
    let anchor_before = all
        .iter()
        .position(|id| *id == MessageId::DataLocationCopyErrorNoReport)
        .expect("before anchor");
    let anchor_after = all
        .iter()
        .position(|id| *id == MessageId::NoteSearchLabel)
        .expect("after anchor");
    let mut previous = anchor_before;
    for (_, id, _) in IDS {
        let position = all
            .iter()
            .position(|candidate| *candidate == id)
            .expect("id in ALL");
        assert!(position > previous, "{id:?} out of frozen order");
        previous = position;
    }
    assert!(previous < anchor_after);
}

#[test]
fn legacy_preview_dynamic_exact_six_language_copy_and_english_bytes() {
    let set = builtin_catalogs().expect("builtins validate");
    let locales = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
    let rows: Vec<(&str, Vec<&str>)> = EXACT_COPY
        .lines()
        .map(|line| {
            let mut parts = line.split('|');
            (parts.next().expect("key"), parts.collect())
        })
        .collect();
    assert_eq!(rows.len(), 15);
    for (key, id, _) in IDS {
        let (_, copies) = rows.iter().find(|(row, _)| *row == key).expect(key);
        for (locale, expected) in locales.iter().zip(copies) {
            let resolved = set
                .resolve(&LanguageTag::parse(locale).expect("tag"))
                .expect("locale");
            assert_eq!(
                resolved.render(&sample_message(id, "7")).expect("render"),
                expected_with_value(expected, "7"),
                "{locale} {key}"
            );
        }
    }
    let en = set
        .resolve(&LanguageTag::parse("en").expect("tag"))
        .expect("en");
    assert_eq!(
        en.render(&sample_message(MessageId::LegacyPreviewCount, "0"))
            .expect("render"),
        "Top-level entries listed: 0"
    );
    assert_eq!(
        en.render(&sample_message(
            MessageId::LegacyPreviewCountTruncated,
            "32"
        ))
        .expect("render"),
        "Top-level entries listed: 32 (truncated; more entries may exist)"
    );
    assert_eq!(
        en.render(&sample_message(MessageId::LegacyPreviewSize, "15"))
            .expect("render"),
        "Listed regular-file sizes (metadata only; contents not read): 15 bytes"
    );
    assert_eq!(
        en.render(&sample_message(MessageId::LegacyPreviewEntrySize, "1"))
            .expect("render"),
        "Size: 1 bytes (metadata only; contents not read)"
    );
}

#[test]
fn legacy_preview_dynamic_arguments_are_single_pass_text() {
    let en = builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse("en").expect("tag"))
        .expect("en");
    let value = "{count} \u{202e}";
    let message = Message::with_text(MessageId::LegacyPreviewCount, "count", value);
    assert_eq!(
        en.render(&message).expect("render"),
        format!("Top-level entries listed: {value}")
    );
    let message = Message::with_text(MessageId::LegacyPreviewSize, "bytes", value);
    assert_eq!(
        en.render(&message).expect("render"),
        format!("Listed regular-file sizes (metadata only; contents not read): {value} bytes")
    );
    let mut args = Vec::new();
    for name in MessageId::LegacyPreviewTypes.argument_names() {
        args.push((*name, "{directories} \u{202e}"));
    }
    let rendered = en
        .render(&Message::with_texts(MessageId::LegacyPreviewTypes, &args))
        .expect("render");
    assert_eq!(rendered.matches("{directories} \u{202e}").count(), 8);
}

#[test]
fn missing_legacy_preview_dynamic_ids_show_unavailable_without_becoming_critical() {
    let locale = LanguageTag::parse("en").expect("tag");
    let entries: Vec<RawMessage> = MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical())
        .map(|id| {
            let text = if id.argument_names().is_empty() {
                "x".to_owned()
            } else {
                id.argument_names()
                    .iter()
                    .map(|name| format!("{{{name}}}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            RawMessage::plain(id, Box::leak(text.into_boxed_str()))
        })
        .collect();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).expect("catalog")])
        .expect("set");
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").expect("tag")])
        .expect("resolved");
    for (key, id, _) in IDS {
        assert_eq!(
            resolved.render(&sample_message(id, "7")),
            Ok("[unavailable]".to_owned()),
            "{key}"
        );
    }
}

#[test]
fn reused_legacy_preview_ids_and_close_keep_their_contract() {
    let en = builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse("en").expect("tag"))
        .expect("en");
    assert_eq!(
        en.render(&Message::new(MessageId::LegacyPreviewSizeOverflow))
            .expect("render"),
        "Listed regular-file size total is too large to display safely."
    );
    assert_eq!(
        en.render(&Message::new(MessageId::LegacyPreviewEmpty))
            .expect("render"),
        "No top-level entries were found."
    );
    assert!(MessageId::Close.critical());
    assert!(!MessageId::LegacyPreviewSizeOverflow.critical());
    assert!(!MessageId::LegacyPreviewEmpty.critical());
}
