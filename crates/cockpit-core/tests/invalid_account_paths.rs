//! This test process only sees synthetic account files.
use cockpit_core::modules::account;
use std::fs;

#[test]
fn invalid_member_aborts_the_whole_deletion_before_the_first_write() {
    let temp = tempfile::tempdir().unwrap();
    std::env::set_var("COCKPIT_TOOLS_DATA_DIR", temp.path());
    assert_eq!(account::get_data_dir().unwrap(), temp.path());
    let dir = account::get_accounts_dir().unwrap();
    let good = dir.join("good.json");
    fs::write(&good, "{}").unwrap();
    let bad = "invalid/name";
    let invalid = cockpit_core::models::Account::new(
        bad.into(),
        "fixture@example.invalid".into(),
        cockpit_core::models::TokenData::new(String::new(), String::new(), 60, None, None, None),
    );
    assert_eq!(account::save_account(&invalid).unwrap_err(), "INVALID_ACCOUNT_ID");
    assert!(!dir.join("invalid").exists());
    assert!(account::delete_accounts(&["good".into(), bad.into()]).is_err());
    assert!(good.is_file(), "validation must precede deleting a valid sibling");
    assert_eq!(fs::read_to_string(&good).unwrap(), "{}");
    assert_eq!(account::delete_account(bad).unwrap_err(), "INVALID_ACCOUNT_ID");
    assert!(account::load_account(bad).is_err());
    assert!(account::delete_accounts(&["good".into()]).is_ok());
    assert!(!good.exists());
}
