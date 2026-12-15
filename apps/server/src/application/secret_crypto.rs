use aes_gcm::{
    aead::{Aead, Generate, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine as _};
use serde_json::Value;

use crate::domain::config::ConfigDefinition;
use crate::shared::AppError;

const PREFIX: &str = "[NODARA_ENC_V1:";

pub fn is_encrypted(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|s| s.starts_with(PREFIX) && s.ends_with(']'))
}

fn cipher() -> Result<Aes256Gcm, AppError> {
    let key_hex = std::env::var("CONFIG_SECRET_KEY_HEX").map_err(|_| {
        AppError::ServiceUnavailable(
            "CONFIG_SECRET_KEY_HEX is required for sensitive values".into(),
        )
    })?;
    let key = hex::decode(key_hex).map_err(|_| {
        AppError::ServiceUnavailable(
            "CONFIG_SECRET_KEY_HEX must be 64 hexadecimal characters".into(),
        )
    })?;
    if key.len() != 32 {
        return Err(AppError::ServiceUnavailable(
            "CONFIG_SECRET_KEY_HEX must be 64 hexadecimal characters".into(),
        ));
    }
    Aes256Gcm::new_from_slice(&key)
        .map_err(|_| AppError::Internal("Invalid secret encryption key".into()))
}

pub fn encrypt(value: &Value) -> Result<Value, AppError> {
    let cipher = cipher()?;
    let nonce = Nonce::generate();
    let plaintext = serde_json::to_vec(value)
        .map_err(|_| AppError::Internal("Could not serialize sensitive value".into()))?;
    let encrypted = cipher
        .encrypt(&nonce, plaintext.as_ref())
        .map_err(|_| AppError::Internal("Could not encrypt sensitive value".into()))?;
    Ok(Value::String(format!(
        "{PREFIX}{}:{}]",
        STANDARD_NO_PAD.encode(nonce),
        STANDARD_NO_PAD.encode(encrypted)
    )))
}

pub fn decrypt(value: &Value) -> Result<Value, AppError> {
    let text = value
        .as_str()
        .ok_or_else(|| AppError::Validation("Sensitive value is not encrypted".into()))?;
    let body = text
        .strip_prefix(PREFIX)
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| AppError::Validation("Sensitive value is not encrypted".into()))?;
    let (nonce_text, ciphertext_text) = body
        .split_once(':')
        .ok_or_else(|| AppError::Validation("Invalid encrypted sensitive value".into()))?;
    let nonce_bytes = STANDARD_NO_PAD
        .decode(nonce_text)
        .map_err(|_| AppError::Validation("Invalid encrypted sensitive value".into()))?;
    let nonce = Nonce::try_from(nonce_bytes.as_slice())
        .map_err(|_| AppError::Validation("Invalid encrypted sensitive value".into()))?;
    let ciphertext = STANDARD_NO_PAD
        .decode(ciphertext_text)
        .map_err(|_| AppError::Validation("Invalid encrypted sensitive value".into()))?;
    let plaintext = cipher()?
        .decrypt(&nonce, ciphertext.as_ref())
        .map_err(|_| {
            AppError::ServiceUnavailable(
                "Cannot decrypt sensitive value; check CONFIG_SECRET_KEY_HEX".into(),
            )
        })?;
    serde_json::from_slice(&plaintext)
        .map_err(|_| AppError::Internal("Decrypted sensitive value is invalid JSON".into()))
}

pub fn prepare_input(
    values: &mut serde_json::Map<String, Value>,
    definitions: &[ConfigDefinition],
) -> Result<(), AppError> {
    for (key, value) in values.iter_mut() {
        let def = definitions
            .iter()
            .find(|d| d.key == *key)
            .ok_or_else(|| AppError::Validation(format!("Unknown configuration key '{key}'")))?;
        if def.is_sensitive && is_encrypted(value) {
            let plain = decrypt(value)?;
            let mut type_check = def.clone();
            type_check.is_sensitive = false;
            crate::application::config_service::validate_config_value(&type_check, &plain)?;
            continue;
        }
        if def.is_sensitive {
            if value
                .as_str()
                .is_some_and(|s| s.starts_with("[PROTECTED_CREDENTIAL_REF:"))
            {
                continue;
            }
            let mut type_check = def.clone();
            type_check.is_sensitive = false;
            crate::application::config_service::validate_config_value(&type_check, value)?;
            *value = encrypt(value)?;
        } else {
            crate::application::config_service::validate_config_value(def, value)?;
        }
    }
    Ok(())
}

pub fn reveal_snapshot(
    snapshot: &Value,
    definitions: &[ConfigDefinition],
) -> Result<Value, AppError> {
    let mut result = snapshot.as_object().cloned().ok_or_else(|| {
        AppError::Validation("Configuration snapshot must be a JSON object".into())
    })?;
    let mut remove = Vec::new();
    for (key, value) in result.iter_mut() {
        if is_encrypted(value) {
            *value = decrypt(value)?;
        } else if definitions.iter().any(|d| d.key == *key && d.is_sensitive) {
            if value
                .as_str()
                .is_some_and(|s| s.starts_with("[PROTECTED_CREDENTIAL_REF:"))
            {
                remove.push(key.clone());
            } else {
                return Err(AppError::Validation(format!(
                    "Sensitive key '{key}' is not encrypted"
                )));
            }
        }
    }
    for key in remove {
        result.remove(&key);
    }
    Ok(Value::Object(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_value_round_trips_and_rejects_tampering() {
        std::env::set_var("CONFIG_SECRET_KEY_HEX", "11".repeat(32));
        let plain = serde_json::json!({"token": "secret-value", "enabled": true});
        let encrypted = encrypt(&plain).unwrap();
        assert_ne!(encrypted, plain);
        assert_eq!(decrypt(&encrypted).unwrap(), plain);
        let mut tampered = encrypted.as_str().unwrap().to_string();
        tampered.replace_range(20..21, "Z");
        assert!(decrypt(&Value::String(tampered)).is_err());
        std::env::remove_var("CONFIG_SECRET_KEY_HEX");
    }
}
