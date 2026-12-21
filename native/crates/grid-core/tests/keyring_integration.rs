//! Real OS-keyring round trip. Ignored by default so `cargo test` never
//! touches the user's credential store; run explicitly with:
//!
//! ```text
//! cargo test -p grid-core --test keyring_integration -- --ignored
//! ```

use grid_core::{KeyringStore, SecretStore};

#[test]
#[ignore = "writes and removes a temporary entry in the OS keyring"]
fn keyring_store_roundtrips_and_deletes_secret() {
    let service = format!("GridTest-{}", std::process::id());
    let store = KeyringStore::with_service(service);
    let profile_id = "keyring-integration-test";

    // Clean up leftovers from an aborted run.
    let _ = store.delete_password(profile_id);

    store.set_password(profile_id, "s3cret-value").unwrap();
    assert_eq!(
        store.get_password(profile_id).unwrap().as_deref(),
        Some("s3cret-value")
    );

    store.delete_password(profile_id).unwrap();
    assert_eq!(store.get_password(profile_id).unwrap(), None);
    // Deleting a missing entry is a no-op.
    store.delete_password(profile_id).unwrap();
}
