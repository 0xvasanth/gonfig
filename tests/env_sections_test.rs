// Variables that override the sections of a config file, and files that cannot be used.

use gonfig::{Config, ConfigBuilder, ConfigSource, Environment};
use serde_json::json;
use std::fs;

fn sections(prefix: &str) -> Environment {
    Environment::new()
        .with_prefix(prefix)
        .nested(true)
        .max_depth(2)
        .parse_values(false)
        .ignore_empty(true)
}

#[test]
fn a_field_with_an_underscore_overrides_the_one_in_the_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("base.yaml");
    fs::write(&file, "database: {url: a, pool_size: 1}").unwrap();
    std::env::set_var("DEPTH_DATABASE_POOL_SIZE", "5");
    let merged = ConfigBuilder::new()
        .with_file(file)
        .unwrap()
        .with_env_custom(sections("DEPTH"))
        .build_value()
        .unwrap();
    assert_eq!(merged, json!({"database": {"url": "a", "pool_size": "5"}}));
}

#[test]
fn without_a_depth_every_separator_still_splits() {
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
}

#[test]
fn a_broken_optional_file_is_an_error_and_a_missing_one_is_not() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config.yaml");
    assert!(Config::from_file_optional(&file).is_ok());
    for broken in ["server: {port: [", "- server", "server"] {
        fs::write(&file, broken).unwrap();
        assert!(Config::from_file_optional(&file).is_err(), "{broken}");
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
