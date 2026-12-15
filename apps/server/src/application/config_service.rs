use crate::domain::config::{ConfigDataType, ConfigDefinition};
use crate::shared::AppError;

pub fn validate_config_value(
    def: &ConfigDefinition,
    value: &serde_json::Value,
) -> Result<(), AppError> {
    if def.is_sensitive {
        if crate::application::secret_crypto::is_encrypted(value)
            || value
                .as_str()
                .is_some_and(|s| s.starts_with("[PROTECTED_CREDENTIAL_REF:"))
        {
            return Ok(());
        }
        return Err(AppError::Validation(format!(
            "Key '{}' must be encrypted or use a protected reference; set its value through an assignment or deployment.",
            def.key
        )));
    }

    match def.data_type {
        ConfigDataType::Boolean => {
            if !value.is_boolean() {
                return Err(AppError::Validation(format!(
                    "Key '{}' expects a Boolean value",
                    def.key
                )));
            }
        }
        ConfigDataType::Integer => {
            let num = value.as_i64().ok_or_else(|| {
                AppError::Validation(format!("Key '{}' expects an Integer value", def.key))
            })?;
            if let Some(min) = def.validation_rules.get("min").and_then(|v| v.as_i64()) {
                if num < min {
                    return Err(AppError::Validation(format!(
                        "Key '{}' value {} is below minimum {}",
                        def.key, num, min
                    )));
                }
            }
            if let Some(max) = def.validation_rules.get("max").and_then(|v| v.as_i64()) {
                if num > max {
                    return Err(AppError::Validation(format!(
                        "Key '{}' value {} exceeds maximum {}",
                        def.key, num, max
                    )));
                }
            }
        }
        ConfigDataType::Decimal => {
            if !value.is_number() {
                return Err(AppError::Validation(format!(
                    "Key '{}' expects a Decimal number",
                    def.key
                )));
            }
        }
        ConfigDataType::String => {
            if !value.is_string() {
                return Err(AppError::Validation(format!(
                    "Key '{}' expects a String value",
                    def.key
                )));
            }
        }
        ConfigDataType::Url => {
            let s = value.as_str().ok_or_else(|| {
                AppError::Validation(format!("Key '{}' expects a URL string", def.key))
            })?;
            if !(s.starts_with("https://")
                || s.starts_with("http://")
                || s.starts_with("wss://")
                || s.starts_with("ws://"))
            {
                return Err(AppError::Validation(format!(
                    "Key '{}' must be a valid http(s) or ws(s) URL",
                    def.key
                )));
            }
        }
        ConfigDataType::JsonObject => {
            let obj = value.as_object().ok_or_else(|| {
                AppError::Validation(format!("Key '{}' expects a JSON Object", def.key))
            })?;
            if let Some(req_keys) = def
                .validation_rules
                .get("requiredKeys")
                .and_then(|v| v.as_array())
            {
                for rk in req_keys {
                    if let Some(k) = rk.as_str() {
                        if !obj.contains_key(k) {
                            return Err(AppError::Validation(format!(
                                "Key '{}' JSON object is missing required field '{}'",
                                def.key, k
                            )));
                        }
                    }
                }
            }
        }
        ConfigDataType::JsonArray => {
            if !value.is_array() {
                return Err(AppError::Validation(format!(
                    "Key '{}' expects a JSON Array",
                    def.key
                )));
            }
        }
        ConfigDataType::Enum => {
            let s = value.as_str().ok_or_else(|| {
                AppError::Validation(format!("Key '{}' expects an Enum string", def.key))
            })?;
            if let Some(allowed) = def
                .validation_rules
                .get("allowed")
                .and_then(|v| v.as_array())
            {
                if !allowed.iter().any(|a| a.as_str() == Some(s)) {
                    return Err(AppError::Validation(format!(
                        "Key '{}' value '{}' is not in allowed enum options",
                        def.key, s
                    )));
                }
            }
        }
    }
    Ok(())
}
