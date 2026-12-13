use aes_gcm::aead::{Aead, KeyInit, OsRng, Payload};
use aes_gcm::{AeadCore, Aes256Gcm};
use proptest::prelude::*;
use rachi_agent::AgentError;

use super::*;

fn ccswitch_blob(key: &Key, plaintext: &[u8], aad: &str) -> Vec<u8> {
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let payload = Payload {
        msg: plaintext,
        aad: aad.as_bytes(),
    };
    let sealed = Aes256Gcm::new(key.expose().into())
        .encrypt(&nonce, payload)
        .unwrap();
    [b"CCS1".as_slice(), &nonce, &sealed].concat()
}

#[test]
fn roundtrip_and_blob_layout() {
    let key = Key::generate();
    let blob = seal(&key, b"secret", "claude/a").unwrap();
    assert_eq!(&blob[..4], b"AGC1");
    assert_eq!(blob.len(), 4 + NONCE_LEN + b"secret".len() + 16);
    assert_eq!(unseal(&key, &blob, "claude/a").unwrap(), b"secret");
}

#[test]
fn each_seal_uses_a_new_nonce() {
    let key = Key::generate();
    assert_ne!(
        seal(&key, b"secret", "x").unwrap(),
        seal(&key, b"secret", "x").unwrap()
    );
}

#[test]
fn wrong_aad_or_key_is_bad_key() {
    let key = Key::generate();
    let blob = seal(&key, b"secret", "account:a").unwrap();
    assert_eq!(unseal(&key, &blob, "account:b"), Err(CryptoError::BadKey));
    assert_eq!(
        unseal(&Key::generate(), &blob, "account:a"),
        Err(CryptoError::BadKey)
    );
}

#[test]
fn every_flipped_byte_after_the_magic_is_bad_key() {
    let key = Key::generate();
    let blob = seal(&key, b"secret", "x").unwrap();
    for position in 4..blob.len() {
        let mut tampered = blob.clone();
        tampered[position] ^= 1;
        assert_eq!(unseal(&key, &tampered, "x"), Err(CryptoError::BadKey));
    }
}

#[test]
fn short_or_garbage_is_corrupt() {
    let key = Key::generate();
    assert_eq!(unseal(&key, b"nope", "x"), Err(CryptoError::Corrupt));
    assert_eq!(unseal(&key, b"", "x"), Err(CryptoError::Corrupt));
    assert_eq!(unseal(&key, &[0; 64], "x"), Err(CryptoError::Corrupt));
    let blob = seal(&key, b"secret", "x").unwrap();
    assert_eq!(unseal(&key, &blob[..31], "x"), Err(CryptoError::Corrupt));
    let mut unknown = blob.clone();
    unknown[..4].copy_from_slice(b"ZZZ9");
    assert_eq!(unseal(&key, &unknown, "x"), Err(CryptoError::Corrupt));
}

#[test]
fn ccswitch_blob_opens_and_is_rewritten_as_agentctl() {
    let key = Key::generate();
    let old = ccswitch_blob(&key, b"token", "account:work");
    let plaintext = unseal(&key, &old, "account:work").unwrap();
    assert_eq!(plaintext, b"token");
    let new = seal(&key, &plaintext, "claude/work").unwrap();
    assert_eq!(&new[..4], b"AGC1");
}

#[test]
fn check_blob_verifies_only_its_own_key() {
    let key = Key::generate();
    let check = make_check(&key).unwrap();
    assert_eq!(verify_key(&key, &check), Ok(()));
    assert_eq!(
        verify_key(&Key::generate(), &check),
        Err(CryptoError::BadKey)
    );
    assert_eq!(verify_key(&key, b"nope"), Err(CryptoError::Corrupt));
}

#[test]
fn ccswitch_check_blob_verifies_the_ccswitch_key() {
    let key = Key::generate();
    let check = ccswitch_blob(&key, b"ccswitch key check v1", "check");
    assert_eq!(verify_key(&key, &check), Ok(()));
    assert_eq!(
        verify_key(&Key::generate(), &check),
        Err(CryptoError::BadKey)
    );
}

#[test]
fn a_blob_sealed_under_check_with_other_text_is_not_a_check() {
    let key = Key::generate();
    let other = seal(&key, b"something else", "check").unwrap();
    assert_eq!(verify_key(&key, &other), Err(CryptoError::BadKey));
    let crossed = ccswitch_blob(&key, b"agentctl key check v1", "check");
    assert_eq!(verify_key(&key, &crossed), Err(CryptoError::BadKey));
}

#[test]
fn key_needs_exact_length_and_does_not_print() {
    assert!(Key::from_bytes(&[1; 31]).is_err());
    let key = Key::from_bytes(&[7; KEY_LEN]).unwrap();
    assert_eq!(key.expose(), &[7; KEY_LEN]);
    let printed = format!("{key:?}");
    assert_eq!(printed, "Key(..)");
    assert_ne!(Key::generate(), Key::generate());
}

#[test]
fn errors_map_to_declared_ids() {
    let bad: AgentError = CryptoError::BadKey.into();
    let corrupt: AgentError = CryptoError::Corrupt.into();
    assert_eq!(bad.id(), "store.bad_key");
    assert_eq!(corrupt.id(), "store.corrupt");
    assert!(
        rachi_agent::ErrorCatalog::core()
            .with(errors::ALL)
            .get("store.bad_key")
            .is_some()
    );
}

proptest! {
    #[test]
    fn any_plaintext_and_aad_roundtrip(
        plaintext in proptest::collection::vec(any::<u8>(), 0..512),
        aad in ".{0,40}",
    ) {
        let key = Key::generate();
        let blob = seal(&key, &plaintext, &aad).unwrap();
        prop_assert_eq!(unseal(&key, &blob, &aad).unwrap(), plaintext);
    }

    #[test]
    fn any_other_aad_fails(
        plaintext in proptest::collection::vec(any::<u8>(), 0..128),
        aad in ".{0,40}",
        other in ".{0,40}",
    ) {
        prop_assume!(aad != other);
        let key = Key::generate();
        let blob = seal(&key, &plaintext, &aad).unwrap();
        prop_assert_eq!(unseal(&key, &blob, &other), Err(CryptoError::BadKey));
    }
}
