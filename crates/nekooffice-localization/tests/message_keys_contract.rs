use std::collections::BTreeSet;

use nekooffice_localization::MessageId;

#[test]
fn every_message_id_has_a_nonempty_unique_wire_key() {
    let mut keys = BTreeSet::new();
    for id in MessageId::ALL {
        let key = id.key();
        assert!(!key.is_empty(), "{id:?} has an empty key");
        assert!(keys.insert(key), "{id:?} duplicates wire key {key:?}");
    }
    assert_eq!(keys.len(), MessageId::ALL.len());
}
