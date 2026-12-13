//! Process-isolated imports using only synthetic credentials and a temporary data directory.
use cockpit_core::modules::{codebuddy_account, codebuddy_cn_account, workbuddy_account};

#[test]
fn provider_import_preserves_export_ids_and_distinct_unidentified_accounts() {
    let temp = tempfile::tempdir().unwrap();
    std::env::set_var("COCKPIT_TOOLS_DATA_DIR", temp.path());
    assert_eq!(
        cockpit_core::modules::account::get_data_dir().unwrap(),
        temp.path()
    );
    macro_rules! check_provider {
        ($provider:ident) => {{
            let saved = $provider::import_from_json(r#"[
                {"id":"a","email":"same@example.test","uid":"one","access_token":"first","created_at":1,"last_used":1},
                {"id":"b","email":"same@example.test","access_token":"second","created_at":2,"last_used":2},
                {"id":"c","email":"same@example.test","uid":"two","access_token":"third","created_at":3,"last_used":3},
                {"id":"d","email":"same@example.test","uid":"one","access_token":"fourth","created_at":4,"last_used":4}
            ]"#).unwrap();
            assert_eq!(saved.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), ["a","b","c","d"]);
            let mut update = saved[3].clone();
            update.access_token = "updated".into();
            $provider::import_from_json(&serde_json::to_string(&update).unwrap()).unwrap();
            for (id, token) in [("a","first"), ("b","second"), ("c","third"), ("d","updated")] {
                assert_eq!($provider::load_account(id).unwrap().access_token, token);
            }
            // Wrapping a backup or encountering a malformed sibling must not
            // turn a restore of D into an update of A (same UID and email).
            for key in ["items","accounts"] {
                update.access_token = format!("restored-{key}");
                let bundle = serde_json::json!({(key): [&update]});
                let result = $provider::import_from_json(&bundle.to_string()).unwrap();
                assert_eq!(result[0].id, "d");
                assert_eq!($provider::load_account("a").unwrap().access_token, "first");
            }
            update.access_token = "before-error".into();
            let mixed = serde_json::json!([&update, {"token":"opaque-mixed"}, {}]);
            let error = $provider::import_from_json(&mixed.to_string()).unwrap_err();
            assert!(error.contains("第 3 条"));
            assert_eq!($provider::load_account("d").unwrap().access_token, "before-error");
            assert_eq!($provider::load_account("a").unwrap().access_token, "first");
            let wrapped = $provider::import_from_json(r#"{"accounts":[
                {"uid":"unique","email":"unique@example.test","token":"x"},
                {"uid":"unique","email":"unique@example.test","token":"y"}
            ]}"#).unwrap();
            assert_eq!(wrapped[0].id, wrapped[1].id);
            assert_eq!($provider::load_account(&wrapped[0].id).unwrap().access_token, "y");
            let raw = r#"[{"token":"opaque-A"},{"token":"opaque-a"},{"token":"opaque-A","enterprise_id":"org"}]"#;
            let rows = $provider::import_from_json(raw).unwrap();
            assert_ne!(rows[0].id, rows[1].id);
            assert_ne!(rows[0].id, rows[2].id);
            let again = $provider::import_from_json(raw).unwrap();
            for (a, b) in rows.iter().zip(again) {
                assert_eq!(a.id, b.id);
                assert_eq!($provider::load_account(&a.id).unwrap().access_token, a.access_token);
            }
        }};
    }
    check_provider!(workbuddy_account);
    check_provider!(codebuddy_account);
    check_provider!(codebuddy_cn_account);
}
