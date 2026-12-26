use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(EngineStatusTitle, "エンジンの状態"),
        RawMessage::plain(EngineStatusOffice, "Office エンジン"),
        RawMessage::plain(EngineStatusTex, "TeX エンジン"),
        RawMessage::plain(
            EngineStatusWaitingRoot,
            "データフォルダーの準備ができてからエンジンの確認を開始します。それまでエンジン機能は無効のままです。",
        ),
        RawMessage::plain(
            EngineStatusChecking,
            "同梱エンジンファイルを確認しています…",
        ),
        RawMessage::plain(
            EngineStatusPackMatched,
            "エンジンファイルは同梱マニフェストと一致します。このビルドでは worker の起動ハンドシェイクを提供していないため、エンジン機能は無効のままです。",
        ),
        RawMessage::plain(
            EngineStatusMissing,
            "同梱エンジンファイルがありません。完全な NekoOffice パッケージを再インストールしてください。ソース編集は引き続き利用できます。",
        ),
        RawMessage::plain(
            EngineStatusRootUnavailable,
            "同梱エンジンフォルダーを開けませんでした。完全な NekoOffice パッケージを再インストールしてから再試行してください。",
        ),
        RawMessage::plain(
            EngineStatusRootUnsafe,
            "同梱エンジンフォルダーは安全でないパスのため開けませんでした。完全な NekoOffice パッケージを再インストールしてから再試行してください。",
        ),
        RawMessage::plain(
            EngineStatusRootPermission,
            "同梱エンジンフォルダーを読み取れませんでした。権限が拒否されています。インストールの権限を確認してから再試行してください。",
        ),
        RawMessage::plain(
            EngineStatusRootUnsupported,
            "このシステムでは同梱エンジンフォルダーを安全に開けません。システムとファイルシステムの対応を確認してください。代替手段は試行されていません。",
        ),
        RawMessage::plain(
            EngineStatusUnreadable,
            "同梱エンジンファイルを読み取れませんでした。完全な NekoOffice パッケージを再インストールしてから再試行してください。",
        ),
        RawMessage::plain(
            EngineStatusTooLarge,
            "同梱エンジンマニフェストが対応するサイズ上限を超えています。完全な NekoOffice パッケージを再インストールしてください。",
        ),
        RawMessage::plain(
            EngineStatusCorrupt,
            "同梱エンジンマニフェストが破損しています。完全な NekoOffice パッケージを再インストールしてください。",
        ),
        RawMessage::plain(
            EngineStatusIncompatible,
            "同梱エンジンはこのアプリのビルドと一致しません。完全な NekoOffice パッケージを再インストールしてください。エンジン機能は無効のままです。",
        ),
        RawMessage::plain(
            EngineStatusResourceInvalid,
            "同梱エンジンファイルが整合性チェックに失敗しました。完全な NekoOffice パッケージを再インストールしてください。エンジン機能は無効のままです。",
        ),
        RawMessage::plain(
            EngineStatusCancelled,
            "エンジンの確認はキャンセルされました。エンジン機能は無効のままです。準備ができたら確認を再試行してください。",
        ),
        RawMessage::plain(
            EngineStatusStopped,
            "エンジンの確認が完了する前に停止しました。エンジン機能は無効のままです。確認を再試行してください。",
        ),
    ]
}
