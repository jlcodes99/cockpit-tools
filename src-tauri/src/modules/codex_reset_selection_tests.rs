use super::*;

#[test]
fn fresh_requests_require_a_selected_card_and_cannot_create_legacy_shapes() {
    for card in [None, Some(""), Some(" "), Some(" card ")] {
        let mut d = Document::default();
        assert!(begin_redemption(&mut d, "a", "owner", card).is_err());
        assert!(d.pending.is_empty());
        assert!(d.usage_updates.is_empty());
    }
    let mut d = Document::default();
    let pending = begin_redemption(&mut d, "a", "owner", Some("earliest")).unwrap();
    assert_eq!(pending.credit_id.as_deref(), Some("earliest"));
    assert_eq!(
        serde_json::to_value(&pending).unwrap()["credit_id"],
        "earliest"
    );
}

#[test]
fn restart_and_ambiguous_or_unauthorized_outcome_keep_the_exact_durable_pair() {
    for error in [
        ResetCreditConsumeError::Ambiguous("response lost".into()),
        ResetCreditConsumeError::Unauthorized("401 unauthorized".into()),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        let first = journal::update_account(&file, "a", |d| {
            begin_redemption(d, "a", "owner", Some("earliest"))
        })
        .unwrap();
        journal::update_account(&file, "a", |d| {
            finish_redemption(d, "a", &first, Err(error), None)
        })
        .unwrap();
        let restored = journal::read(&file, Some("a"), false).unwrap();
        assert_eq!(restored.pending["a"].credit_id, first.credit_id);
        assert_eq!(restored.pending["a"].request_id, first.request_id);
        let retry = journal::update_account(&file, "a", |d| {
            begin_redemption(d, "a", "owner", Some("new-earlier-card-must-not-be-used"))
        })
        .unwrap();
        assert_eq!(retry.request_id, first.request_id);
        assert_eq!(retry.credit_id, first.credit_id);
        let page = journal::usage_history(&file, "a", "owner", None).unwrap();
        assert_eq!(page.records.len(), 1);
        assert!(
            page.records[0].receipt.is_none(),
            "selection is not a server receipt"
        );
    }
}

#[test]
fn definitive_rejection_clears_pending_so_account_is_not_permanently_deadlocked() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(FILE);
    let first = journal::update_account(&file, "a", |d| {
        begin_redemption(d, "a", "owner", Some("expired-card"))
    })
    .unwrap();
    journal::update_account(&file, "a", |d| {
        finish_redemption(
            d,
            "a",
            &first,
            Err(ResetCreditConsumeError::DefinitiveRejection(
                "HTTP 409 selected_credit_unavailable".into(),
            )),
            None,
        )
    })
    .unwrap();
    assert!(journal::read(&file, Some("a"), false)
        .unwrap()
        .pending
        .is_empty());
    let history = journal::usage_history(&file, "a", "owner", None).unwrap();
    assert_eq!(history.records.len(), 1);
    assert_eq!(history.records[0].outcome, "rejected");
    assert_eq!(
        history.records[0].detail.as_deref(),
        Some("HTTP 409 selected_credit_unavailable")
    );

    // Subsequent manual click can start a fresh transaction with the next earliest card.
    let next = journal::update_account(&file, "a", |d| {
        begin_redemption(d, "a", "owner", Some("next-earliest"))
    })
    .unwrap();
    assert_ne!(next.request_id, first.request_id);
    assert_eq!(next.credit_id.as_deref(), Some("next-earliest"));
}

#[test]
fn finish_rejects_same_request_id_with_a_different_identity_or_card() {
    let mut d = Document::default();
    let pending = begin_redemption(&mut d, "a", "owner", Some("earliest")).unwrap();
    for (identity, card) in [
        ("other-owner", Some("earliest")),
        ("owner", Some("other-card")),
        ("owner", None),
    ] {
        let mut wrong = pending.clone();
        wrong.identity = identity.into();
        wrong.credit_id = card.map(str::to_owned);
        assert!(finish_redemption(
            &mut d,
            "a",
            &wrong,
            Ok(ResetCreditConsumeOutcome::Reset),
            None
        )
        .is_err());
        assert_eq!(d.pending["a"].credit_id, pending.credit_id);
    }
}

#[test]
fn legacy_missing_and_null_card_ids_stay_untargeted_but_corrupt_some_is_rejected() {
    for extra in [serde_json::json!({}), serde_json::json!({"credit_id":null})] {
        let mut value = serde_json::json!({
            "identity":"owner", "request_id":"legacy", "reason":"expiry", "evidence":null
        });
        for (key, value_extra) in extra.as_object().unwrap() {
            value[key] = value_extra.clone();
        }
        let legacy: Pending = serde_json::from_value(value).unwrap();
        let mut d = Document::default();
        d.pending.insert("a".into(), legacy);
        let retry = begin_redemption(&mut d, "a", "owner", Some("must-not-attach")).unwrap();
        assert_eq!(retry.request_id, "legacy");
        assert_eq!(retry.credit_id, None);
        assert!(serde_json::to_value(retry)
            .unwrap()
            .get("credit_id")
            .is_none());
    }
    let mut d = Document::default();
    let pending = begin_redemption(&mut d, "a", "owner", Some("earliest")).unwrap();
    d.pending.get_mut("a").unwrap().credit_id = Some("".into());
    assert!(begin_redemption(&mut d, "a", "owner", Some("replacement")).is_err());
    assert_eq!(d.pending["a"].request_id, pending.request_id);
    assert_eq!(d.pending["a"].credit_id.as_deref(), Some(""));
}

#[test]
fn confirmed_noop_closes_current_pair_without_spending_another_card() {
    for outcome in [
        ResetCreditConsumeOutcome::NothingToReset,
        ResetCreditConsumeOutcome::NoCredit,
    ] {
        let mut d = Document::default();
        let first = begin_redemption(&mut d, "a", "owner", Some("earliest")).unwrap();
        finish_redemption(&mut d, "a", &first, Ok(outcome), None).unwrap();
        assert!(d.pending.is_empty());
        let next = begin_redemption(&mut d, "a", "owner", Some("next-confirmed-click")).unwrap();
        assert_ne!(next.request_id, first.request_id);
        assert_eq!(next.credit_id.as_deref(), Some("next-confirmed-click"));
    }
}
