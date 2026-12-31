use crate::{
    error::{Error, Result},
    source::{ConfigSource, Source},
    Prefix,
};
use serde_json::{json, Map, Value};
use std::any::Any;
use std::collections::HashMap;
use std::env;

/// Environment variable configuration source.
///
/// The `Environment` struct provides a flexible way to read configuration values
/// from environment variables. It supports prefixes, custom separators, case sensitivity
/// control, and field-specific mappings.
///
/// # Examples
///
/// ## Basic Usage
///
/// ```rust
/// use gonfig::{Environment, ConfigBuilder};
/// use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Config {
///     database_url: String,
///     port: u16,
/// }
///
/// std::env::set_var("APP_DATABASE_URL", "postgres://localhost/db");
/// std::env::set_var("APP_PORT", "5432");
///
/// let config: Config = ConfigBuilder::new()
///     .add_source(Box::new(Environment::new().with_prefix("APP")))
///     .build()
///     .unwrap();
/// ```
///
/// ## Advanced Configuration
///
/// ```rust
/// use gonfig::Environment;
///
/// let env = Environment::new()
///     .with_prefix("MYAPP")
///     .separator("__")  // Use double underscore
///     .case_sensitive(true)
///     .override_with("database_url", "postgres://override/db")
///     .with_field_mapping("db_url", "CUSTOM_DB_CONNECTION");
/// ```
#[derive(Debug, Clone)]
pub struct Environment {
    prefix: Option<Prefix>,
    separator: String,
    case_sensitive: bool,
    overrides: HashMap<String, String>,
    field_mappings: HashMap<String, String>,
    nested: bool,
    max_depth: Option<usize>,
    parse_values: bool,
    ignore_empty: bool,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            prefix: None,
            separator: "_".to_string(),
            case_sensitive: false,
            overrides: HashMap::new(),
            field_mappings: HashMap::new(),
            nested: false,
            max_depth: None,
            parse_values: true,
            ignore_empty: false,
        }
    }
}

impl Environment {
    /// Create a new environment variable source with default settings.
    ///
    /// Default configuration:
    /// - No prefix
    /// - Separator: `"_"`
    /// - Case sensitive: `false` (environment variables are converted to uppercase)
    /// - No overrides or field mappings
    ///
    /// # Examples
    ///
    /// ```rust
    /// use gonfig::Environment;
    ///
    /// let env = Environment::new();
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the environment variable prefix.
    ///
    /// When a prefix is set, environment variables will be expected in the format
    /// `{PREFIX}{SEPARATOR}{FIELD_NAME}`. For example, with prefix "APP" and
    /// separator "_", a field named `database_url` would map to `APP_DATABASE_URL`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use gonfig::Environment;
    ///
    /// let env = Environment::new().with_prefix("MYAPP");
    /// // Will look for MYAPP_* environment variables
    /// ```
    pub fn with_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(Prefix::new(prefix));
        self
    }

    /// Set the separator used between prefix and field names.
    ///
    /// The default separator is `"_"`. This affects how environment variable
    /// names are constructed from the prefix and field names.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use gonfig::Environment;
    ///
    /// let env = Environment::new()
    ///     .with_prefix("APP")
    ///     .separator("__");  // Results in APP__FIELD_NAME
    /// ```
    pub fn separator(mut self, sep: impl Into<String>) -> Self {
        self.separator = sep.into();
        self
    }

    /// Control case sensitivity for environment variable names.
    ///
    /// When `false` (default), all environment variable names are converted
    /// to uppercase. When `true`, the exact case is preserved.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use gonfig::Environment;
    ///
    /// let env = Environment::new()
    ///     .with_prefix("app")
    ///     .case_sensitive(true);
    /// // Will look for app_field_name instead of APP_FIELD_NAME
    /// ```
    pub fn case_sensitive(mut self, sensitive: bool) -> Self {
        self.case_sensitive = sensitive;
        self
    }

    /// Override a specific field with a hardcoded value.
    ///
    /// This is useful for providing default values or overriding environment
    /// variables programmatically. Overrides take precedence over actual
    /// environment variables.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use gonfig::Environment;
    ///
    /// let env = Environment::new()
    ///     .override_with("debug", "true")
    ///     .override_with("timeout", "30");
    /// ```
    pub fn override_with(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.overrides.insert(key.into(), value.into());
        self
    }

    /// Map a specific field to a custom environment variable name.
    ///
    /// This allows you to override the default environment variable naming
    /// for specific fields. The mapping takes precedence over the standard
    /// prefix and separator rules.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use gonfig::Environment;
    ///
    /// let env = Environment::new()
    ///     .with_prefix("APP")
    ///     .with_field_mapping("database_url", "DATABASE_CONNECTION_STRING");
    /// // database_url will read from DATABASE_CONNECTION_STRING instead of APP_DATABASE_URL
    /// ```
    pub fn with_field_mapping(
        mut self,
        field_name: impl Into<String>,
        env_key: impl Into<String>,
    ) -> Self {
        self.field_mappings
            .insert(field_name.into(), env_key.into());
        self
    }

    /// Enable nested mode to convert flat environment variable keys into nested structures.
    ///
    /// When enabled, environment variables with the configured separator (default: `_`) will be split
    /// into nested paths. For example, `APP_HTTP_PORT=9000` becomes `{"http": {"port": 9000}}`.
    ///
    /// This is essential for properly overriding nested configuration file values with
    /// environment variables when using the Deep merge strategy.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use gonfig::{Environment, ConfigBuilder, MergeStrategy};
    ///
    /// // With nested=true, APP_HTTP_PORT will override http.port in config file
    /// let env = Environment::new()
    ///     .with_prefix("APP")
    ///     .nested(true);
    /// ```
    pub fn nested(mut self, nested: bool) -> Self {
        self.nested = nested;
        self
    }

    /// Limit how deep [`nested`](Environment::nested) splits a name. The rest of the name keeps its separators.
    ///
    /// With a depth of 2, `APP_DATABASE_POOL_SIZE` becomes `{"database": {"pool_size": ...}}`. Without a
    /// limit (default), it becomes `{"database": {"pool": {"size": ...}}}`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use gonfig::Environment;
    ///
    /// let env = Environment::new()
    ///     .with_prefix("APP")
    ///     .nested(true)
    ///     .max_depth(2);
    /// ```
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.max_depth = Some(depth.max(1));
        self
    }

    /// Whether values are turned into booleans, numbers, arrays and objects where they look like one.
    ///
    /// When `true` (default), the password `007123` becomes the number 7123. When `false`, every value
    /// stays the text that it is. This is for all variables of this source, so a field that is a number or a
    /// `bool` has to read text itself, with `#[serde(deserialize_with = "...")]`.
    pub fn parse_values(mut self, parse: bool) -> Self {
        self.parse_values = parse;
        self
    }

    /// Whether an empty variable counts as missing, so that it does not replace a value of a file.
    ///
    /// The default is `false`.
    pub fn ignore_empty(mut self, ignore: bool) -> Self {
        self.ignore_empty = ignore;
        self
    }

    /// The variables of the process. `env::vars` would panic on one that is not valid Unicode. Here only one that
    /// this source reads is an error.
    fn variables(&self) -> Result<Vec<(String, String)>> {
        let mut variables = Vec::new();
        for (key, value) in env::vars_os() {
            let Ok(key) = key.into_string() else { continue };
            match value.into_string() {
                Ok(value) => variables.push((key, value)),
                Err(_) if self.reads(&key) => {
                    return Err(Error::Environment(format!("{key} is not valid Unicode")))
                }
                Err(_) => {}
            }
        }
        Ok(variables)
    }

    /// Whether the variable belongs to this source, by its prefix or by a mapping. Without a prefix, nothing says which
    /// variables of the machine are meant, so one that is not valid Unicode is skipped.
    fn reads(&self, key: &str) -> bool {
        let has_prefix = |prefix: &Prefix| {
            if self.case_sensitive {
                key.starts_with(prefix.as_str())
            } else {
                key.to_uppercase()
                    .starts_with(&prefix.as_str().to_uppercase())
            }
        };
        self.prefix.as_ref().is_some_and(has_prefix)
            || self.field_mappings.values().any(|mapped| mapped == key)
    }

    /// The value as this source returns it, or `None` if it counts as missing.
    fn read_value(&self, value: &str) -> Option<Value> {
        if value.is_empty() && self.ignore_empty {
            return None;
        }
        Some(if self.parse_values {
            Self::parse_env_value(value)
        } else {
            json!(value)
        })
    }

    /// The value of an override, or else of the variable itself.
    fn lookup(&self, env_key: &str) -> Option<Value> {
        let from_override = self.overrides.get(env_key);
        from_override
            .and_then(|value| self.read_value(value))
            .or_else(|| self.read_value(&env::var(env_key).ok()?))
    }

    fn build_env_key(&self, path: &[&str]) -> String {
        let mut parts = Vec::new();

        if let Some(prefix) = &self.prefix {
            parts.push(prefix.as_str().to_string());
        }

        for part in path {
            parts.push(part.to_string());
        }

        let key = parts.join(&self.separator);

        if self.case_sensitive {
            key
        } else {
            key.to_uppercase()
        }
    }

    /// Normalize a key for storage in the flat map based on nested mode setting.
    ///
    /// In nested mode, preserves the original case for proper splitting.
    /// In flat mode, converts to lowercase for backward compatibility.
    fn normalize_key(&self, key: &str) -> String {
        if self.nested {
            key.to_string()
        } else {
            key.to_lowercase()
        }
    }

    fn parse_env_value(value: &str) -> Value {
        if let Ok(b) = value.parse::<bool>() {
            return json!(b);
        }

        if let Ok(n) = value.parse::<i64>() {
            return json!(n);
        }

        if let Ok(n) = value.parse::<f64>() {
            return json!(n);
        }

        if value.starts_with('[') && value.ends_with(']') {
            if let Ok(arr) = serde_json::from_str::<Vec<Value>>(value) {
                return json!(arr);
            }
        }

        if value.starts_with('{') && value.ends_with('}') {
            if let Ok(obj) = serde_json::from_str::<Value>(value) {
                return obj;
            }
        }

        json!(value)
    }

    /// Recursively insert a value into a nested map structure based on a path of keys.
    ///
    /// This helper function takes a flat key path (e.g., ["http", "server", "port"])
    /// and creates the necessary nested structure in the map, inserting the value
    /// at the deepest level.
    fn insert_nested(map: &mut Map<String, Value>, parts: &[String], value: Value) {
        if parts.is_empty() {
            return;
        }

        if parts.len() == 1 {
            // Base case: insert the value at this key
            map.insert(parts[0].clone(), value);
            return;
        }

        // Recursive case: get or create the nested object
        let key = parts[0].clone();
        match map.entry(key) {
            serde_json::map::Entry::Occupied(mut occ) => {
                if let Value::Object(ref mut nested) = occ.get_mut() {
                    Self::insert_nested(nested, &parts[1..], value);
                } else {
                    // Replace non-object with a new object containing the nested value
                    let mut new_map = Map::new();
                    Self::insert_nested(&mut new_map, &parts[1..], value);
                    *occ.get_mut() = Value::Object(new_map);
                }
            }
            serde_json::map::Entry::Vacant(vac) => {
                let mut new_map = Map::new();
                Self::insert_nested(&mut new_map, &parts[1..], value);
                vac.insert(Value::Object(new_map));
            }
        }
    }

    pub fn collect_for_struct(
        &self,
        struct_name: &str,
        fields: &[(&str, Option<&str>)],
    ) -> HashMap<String, Value> {
        let mut result = HashMap::new();

        for (field_name, field_override) in fields {
            let env_key = if let Some(override_name) = field_override {
                override_name.to_string()
            } else if let Some(prefix) = &self.prefix {
                format!(
                    "{}_{}_{}_{}",
                    prefix.as_str().to_uppercase(),
                    struct_name.to_uppercase(),
                    field_name.to_uppercase(),
                    ""
                )
                .trim_end_matches('_')
                .to_string()
            } else {
                format!(
                    "{}_{}",
                    struct_name.to_uppercase(),
                    field_name.to_uppercase()
                )
            };

            if let Some(value) = self.lookup(&env_key) {
                result.insert(field_name.to_string(), value);
            }
        }

        result
    }

    pub fn collect_with_flat_keys(&self) -> Result<Value> {
        let mut flat_map = HashMap::new();

        // First collect from environment variables
        for (key, value) in self.variables()? {
            if let Some(prefix) = &self.prefix {
                let prefix_str = if self.case_sensitive {
                    prefix.as_str().to_string()
                } else {
                    prefix.as_str().to_uppercase()
                };

                let key_check = if self.case_sensitive {
                    key.clone()
                } else {
                    key.to_uppercase()
                };

                if key_check.starts_with(&prefix_str) {
                    let trimmed = key_check[prefix_str.len()..].trim_start_matches(&self.separator);
                    let key_for_map = self.normalize_key(trimmed);
                    flat_map.extend(self.read_value(&value).map(|value| (key_for_map, value)));
                }
            } else {
                let value = self.read_value(&value);
                flat_map.extend(value.map(|value| (key.to_lowercase(), value)));
            }
        }

        // Then apply overrides (overrides take precedence)
        for (override_key, override_value) in &self.overrides {
            if let Some(prefix) = &self.prefix {
                let prefix_str = if self.case_sensitive {
                    prefix.as_str().to_string()
                } else {
                    prefix.as_str().to_uppercase()
                };

                let key_check = if self.case_sensitive {
                    override_key.clone()
                } else {
                    override_key.to_uppercase()
                };

                if key_check.starts_with(&prefix_str) {
                    let trimmed = key_check[prefix_str.len()..].trim_start_matches(&self.separator);
                    let key_for_map = self.normalize_key(trimmed);
                    let value = self.read_value(override_value);
                    flat_map.extend(value.map(|value| (key_for_map, value)));
                }
            } else {
                let value = self.read_value(override_value);
                flat_map.extend(value.map(|value| (override_key.to_lowercase(), value)));
            }
        }

        // Convert flat keys into nested structures if enabled
        let mut result = Map::new();
        for (key, value) in flat_map {
            if self.nested {
                // Split on separator to create nested structure
                let parts: Vec<&str> = key
                    .splitn(self.max_depth.unwrap_or(usize::MAX), &self.separator)
                    .collect();
                if parts.len() == 1 {
                    // Single part, insert directly (lowercase it)
                    result.insert(key.to_lowercase(), value);
                } else {
                    // Multiple parts, create nested structure
                    // Lowercase each part individually
                    let lowercase_parts: Vec<String> =
                        parts.iter().map(|p| p.to_lowercase()).collect();
                    Self::insert_nested(&mut result, &lowercase_parts, value);
                }
            } else {
                // Keep keys flat (backward compatible behavior)
                result.insert(key.to_lowercase(), value);
            }
        }

        Ok(Value::Object(result))
    }
}

impl ConfigSource for Environment {
    fn source_type(&self) -> Source {
        Source::Environment
    }

    fn collect(&self) -> Result<Value> {
        if !self.field_mappings.is_empty() {
            // Use field mappings when available
            let variables = self.variables()?;
            let mut result = Map::new();

            // First collect using field mappings
            for (field_name, env_key) in &self.field_mappings {
                // Check overrides first, then environment
                if let Some(value) = self.lookup(env_key) {
                    result.insert(field_name.clone(), value);
                }
            }

            // Then collect any prefixed variables not in mappings
            if let Some(prefix) = &self.prefix {
                for (key, value) in variables {
                    let prefix_str = if self.case_sensitive {
                        prefix.as_str().to_string()
                    } else {
                        prefix.as_str().to_uppercase()
                    };

                    let key_check = if self.case_sensitive {
                        key.clone()
                    } else {
                        key.to_uppercase()
                    };

                    if key_check.starts_with(&prefix_str)
                        && !self.field_mappings.values().any(|v| v == &key)
                    {
                        let trimmed =
                            key_check[prefix_str.len()..].trim_start_matches(&self.separator);
                        let field_name = trimmed.to_lowercase();
                        if !result.contains_key(&field_name) {
                            result.extend(self.read_value(&value).map(|value| (field_name, value)));
                        }
                    }
                }
            }

            Ok(Value::Object(result))
        } else {
            self.collect_with_flat_keys()
        }
    }

    fn has_value(&self, key: &str) -> bool {
        self.get_value(key).is_some()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        self.lookup(&self.build_env_key(&[key]))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
