// Variables that override the sections of a config file, and files that cannot be used.

use gonfig::{Config, ConfigBuilder, ConfigSource, Environment};
use serde_json::json;
use std::fs;

fn sections(prefix: &str) -> Environment {
    Environment::new()
        .with_prefix(prefix)
        .nested(true)
        .parse_values(false)
        .ignore_empty(true)
}

#[test]
fn a_field_with_an_underscore_overrides_the_one_in_the_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("base.yaml");
    fs::write(&file, "database: {url: a, pool_size: 1}").unwrap();
    std::env::set_var("DEPTH__DATABASE__POOL_SIZE", "5");
    let merged = ConfigBuilder::new()
        .with_file(file)
        .unwrap()
        .with_env_custom(sections("DEPTH").separator("__"))
        .build_value()
        .unwrap();
    assert_eq!(merged, json!({"database": {"url": "a", "pool_size": "5"}}));
}

#[test]
fn every_separator_creates_a_nested_level() {
    let env = Environment::new()
        .with_prefix("NODEPTH")
        .nested(true)
        .override_with("NODEPTH_A_B_C", "1");
    assert_eq!(env.collect().unwrap(), json!({"a": {"b": {"c": 1}}}));
}

#[test]
fn a_password_that_looks_like_something_else_stays_text() {
    for password in ["12345678", "007123", "1e5", "nan", "true", "[1]", "{}"] {
        let env = sections("TEXT").override_with("TEXT_MAIL_PASSWORD", password);
        assert_eq!(
            env.collect().unwrap(),
            json!({"mail": {"password": password}})
        );
        assert_eq!(env.get_value("mail_password"), Some(json!(password)));
    }
}

#[test]
fn an_empty_variable_is_missing_only_if_asked_for() {
    let env = sections("EMPTY").override_with("EMPTY_MAIL_HOST", "");
    assert_eq!(env.collect().unwrap(), json!({}));
    assert_eq!(env.get_value("mail_host"), None);
    assert!(!env.has_value("mail_host"));

    let env = env.ignore_empty(false);
    assert_eq!(env.collect().unwrap(), json!({"mail": {"host": ""}}));
    assert!(env.has_value("mail_host"));
}

#[cfg(unix)]
#[test]
fn a_variable_that_is_no_text_does_not_stop_the_program() {
    use std::os::unix::ffi::OsStrExt;
    std::env::set_var("SOMEBODY_ELSE", std::ffi::OsStr::from_bytes(b"\xff"));
    std::env::set_var("BYTES_MAIL_HOST", "a");
    let read = sections("BYTES").collect().unwrap();
    assert_eq!(read, json!({"mail": {"host": "a"}}));

    // One of our own must not be left out without a word.
    std::env::set_var("BROKEN_MAIL_HOST", std::ffi::OsStr::from_bytes(b"\xff"));
    let error = sections("BROKEN").collect().unwrap_err().to_string();
    assert!(error.contains("BROKEN_MAIL_HOST"), "{error}");
    assert!(Environment::new().with_prefix("BROKEN_").collect().is_err());
    let mapped = Environment::new().with_field_mapping("host", "BROKEN_MAIL_HOST");
    assert!(mapped.collect().is_err());
}

#[test]
fn a_broken_optional_file_is_an_error_and_a_missing_one_is_not() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config.yaml");
    assert!(Config::from_file_optional(&file).is_ok());
    let missing = Config::from_file(&file).unwrap_err();
    assert!(matches!(missing, gonfig::Error::Io(_)));
    assert!(missing.to_string().contains("config.yaml"), "{missing}");
    for broken in ["server: {port: [", "- server", "server"] {
        fs::write(&file, broken).unwrap();
        let error = Config::from_file_optional(&file).unwrap_err().to_string();
        assert!(error.contains("config.yaml"), "{broken}: {error}");
        assert!(Config::from_file(&file).is_err(), "{broken}");
    }
}

#[test]
fn a_file_with_only_comments_keeps_what_came_before_it() {
    let folder = tempfile::tempdir().unwrap();
    let (base, later) = (folder.path().join("a.yaml"), folder.path().join("b.yaml"));
    fs::write(&base, "port: 81").unwrap();
    fs::write(&later, "# Later.").unwrap();
    let builder = ConfigBuilder::new().with_file(base).unwrap();
    let merged = builder.with_file(later).unwrap().build_value().unwrap();
    assert_eq!(merged, json!({"port": 81}));
}

#[test]
fn an_error_names_the_value_and_does_not_show_it() {
    #[derive(Debug, serde::Deserialize)]
    #[allow(dead_code)]
    struct Mail {
        password: String,
    }
    #[derive(Debug, serde::Deserialize)]
    #[allow(dead_code)]
    struct App {
        mail: Mail,
    }
    let builder = ConfigBuilder::new().with_defaults(json!({"mail": {"password": 12345678}}));
    let error = builder.unwrap().build::<App>().unwrap_err().to_string();
    assert!(
        error.contains("`mail.password`: a value has to be a string"),
        "{error}"
    );
}

#[test]
fn a_password_in_the_place_of_a_choice_is_not_shown() {
    #[derive(Debug, serde::Deserialize)]
    #[serde(rename_all = "lowercase")]
    enum Provider {
        Smtp,
        Ses,
    }
    #[derive(Debug, serde::Deserialize)]
    #[allow(dead_code)]
    struct App {
        provider: Provider,
    }
    for secret in ["hunter2", "hunter2`, expected hunter2"] {
        let builder = ConfigBuilder::new().with_defaults(json!({ "provider": secret }));
        let error = builder.unwrap().build::<App>().unwrap_err().to_string();
        assert!(!error.contains("hunter2"), "{error}");
        assert!(
            error.contains("`provider`: a value has to be `smtp` or `ses`"),
            "{error}"
        );
    }
}

#[test]
fn an_optional_file_that_cannot_be_read_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("config.yaml");
    fs::create_dir(&path).unwrap();
    let error = Config::from_file_optional(&path).unwrap_err().to_string();
    assert!(error.contains("config.yaml"), "{error}");
}

#[test]
fn a_mapping_keeps_other_prefixed_variables_nested() {
    std::env::set_var("MIXED__DATABASE__POOL_SIZE", "5");
    std::env::set_var("MIXED__DATABASE__URL", "original");
    let env = sections("MIXED")
        .separator("__")
        .with_field_mapping("api_key", "MIXED__SECRET_TOKEN")
        .override_with("MIXED__SECRET_TOKEN", "007")
        .override_with("MIXED__DATABASE__URL", "override");
    assert_eq!(
        env.collect().unwrap(),
        json!({"api_key": "007", "database": {"pool_size": "5", "url": "override"}})
    );
}

#[test]
fn an_explicit_mapping_wins_over_the_inferred_field() {
    std::env::set_var("PRIORITY_DATABASE_URL", "inferred");
    let env = Environment::new()
        .with_prefix("PRIORITY")
        .ignore_empty(true)
        .with_field_mapping("database_url", "PRIORITY_TEST_CUSTOM_CONNECTION")
        .override_with("PRIORITY_TEST_CUSTOM_CONNECTION", "explicit");
    assert_eq!(env.collect().unwrap(), json!({"database_url": "explicit"}));

    let empty = env.override_with("PRIORITY_TEST_CUSTOM_CONNECTION", "");
    assert_eq!(
        empty.collect().unwrap(),
        json!({"database_url": "inferred"})
    );
}

#[test]
fn a_mapping_without_a_prefix_collects_only_explicit_fields() {
    let env = Environment::new()
        .nested(true)
        .with_field_mapping("db_host", "EXPLICIT_HOST")
        .override_with("EXPLICIT_HOST", "localhost")
        .override_with("UNRELATED_KEY", "ignored");
    assert_eq!(env.collect().unwrap(), json!({"db_host": "localhost"}));
}

#[test]
fn a_mapped_variable_follows_the_same_options() {
    let env = sections("MAPPED")
        .with_field_mapping("password", "MAPPED_SECRET")
        .with_field_mapping("host", "MAPPED_HOST")
        .override_with("MAPPED_SECRET", "007123")
        .override_with("MAPPED_HOST", "");
    assert_eq!(env.collect().unwrap(), json!({"password": "007123"}));
    // An empty override counts as missing too, so the variable itself is read.
    std::env::set_var("MAPPED_HOST", "a");
    assert_eq!(env.get_value("host"), Some(json!("a")));
}

/// A variable can only write a number as text, and the field reads it. This is the example of the README.
#[test]
fn a_number_can_be_read_from_text() {
    fn number<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Written {
            Number(u32),
            Text(String),
        }
        match serde::Deserialize::deserialize(deserializer)? {
            Written::Number(number) => Ok(number),
            Written::Text(text) => text.parse().map_err(serde::de::Error::custom),
        }
    }
    #[derive(serde::Deserialize)]
    struct Database {
        #[serde(deserialize_with = "number")]
        pool_size: u32,
    }
    #[derive(serde::Deserialize)]
    struct App {
        database: Database,
    }
    let env = sections("NUMBER")
        .separator("__")
        .override_with("NUMBER__DATABASE__POOL_SIZE", "5");
    let app: App = ConfigBuilder::new().with_env_custom(env).build().unwrap();
    assert_eq!(app.database.pool_size, 5);
}

#[test]
fn a_struct_with_nested_fields_does_not_show_a_password_either() {
    #[derive(Debug, Default, serde::Deserialize, gonfig::Gonfig)]
    #[serde(default)]
    #[gonfig(env_prefix = "LEAK_INNER_TEST")]
    struct Inner {
        #[gonfig(default = "a")]
        host: String,
    }
    #[derive(Debug, serde::Deserialize, gonfig::Gonfig)]
    #[gonfig(env_prefix = "LEAK")]
    #[allow(dead_code)]
    struct Outer {
        #[gonfig(nested)]
        #[serde(default)]
        inner: Inner,
        password: String,
    }
    std::env::set_var("LEAK_PASSWORD", "12345678");
    let error = Outer::from_gonfig().unwrap_err().to_string();
    assert!(!error.contains("12345678"), "{error}");
    assert!(
        error.contains("`password`: a value has to be a string"),
        "{error}"
    );
    assert_eq!(Inner::from_gonfig().unwrap().host, "a");
}

#[test]
fn a_mistake_in_toml_names_the_line_and_does_not_show_it() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config.toml");
    fs::write(&file, "user = \"a\"\npassword = hunter2\n").unwrap();
    let error = Config::from_file(&file).unwrap_err().to_string();
    assert!(!error.contains("hunter2"), "{error}");
    assert!(
        error.contains("config.toml") && error.contains("line 2"),
        "{error}"
    );
}
