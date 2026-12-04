fn build_gemini_desktop_cards(lang: &str) -> (Vec<AccountCard>, Option<String>, Option<String>) {
    use modules::tray_gemini_desktop as gemini;

    let (accounts, current_id) = gemini::accounts();
    let cards = accounts
        .into_iter()
        .map(|account| {
            let rows: Vec<_> = gemini::usage_rows(&account, lang)
                .into_iter()
                .map(|row| match row.remaining_percent {
                    Some(remaining) => make_progress_row(
                        row.label,
                        row.value,
                        remaining,
                        row.reset,
                        remaining_balance_tone(remaining),
                    ),
                    None => make_text_row(row.label, row.value, row.reset),
                })
                .collect();
            let title = gemini::account_name(&account).to_owned();
            let plan = gemini::plan(&account).map(str::to_owned);
            AccountCard {
                id: account.id,
                title,
                plan,
                updated_at: account.usage.map(|usage| usage.fetched_at),
                remaining_percent: min_quota_progress(&rows, true),
                quota_rows: rows,
            }
        })
        .collect();
    (cards, current_id, None)
}
