use super::gemini_desktop_account::Store;
use crate::models::gemini_desktop::{
    GeminiAccountNote, GeminiDesktopAccount, GeminiDesktopAccountRecord as Record,
};

fn trimmed(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn clean(fields: GeminiAccountNote) -> GeminiAccountNote {
    GeminiAccountNote {
        note: trimmed(fields.note),
        account_password: trimmed(fields.account_password),
        two_factor_secret: trimmed(fields.two_factor_secret),
        phone_number: trimmed(fields.phone_number),
        mail_url: trimmed(fields.mail_url),
        aux_email: trimmed(fields.aux_email),
    }
}

fn note(record: &Record) -> GeminiAccountNote {
    GeminiAccountNote {
        note: record.account.note.clone(),
        ..record.note_details.clone()
    }
}

fn set_note(record: &mut Record, mut fields: GeminiAccountNote) {
    record.account.note = fields.note.take();
    record.note_details = fields;
}

pub(crate) fn read(store: &Store, id: &str) -> Result<GeminiAccountNote, String> {
    store.read(id).map(|record| note(&record))
}

pub(crate) fn save(
    store: &Store,
    id: &str,
    fields: GeminiAccountNote,
) -> Result<GeminiDesktopAccount, String> {
    let _lock = store.lock()?;
    let mut index = store.index()?;
    let mut record = store.read_from(&index, id)?;
    set_note(&mut record, clean(fields));
    store.save(&mut index, record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reads_encrypted_notes_without_leaking_sensitive_fields_to_index() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store {
            root: folder.path().to_owned(),
        };
        let original = store
            .upsert(
                Record {
                    account: GeminiDesktopAccount {
                        email: Some("first@example.test".into()),
                        note: Some("legacy note".into()),
                        ..Default::default()
                    },
                    refresh_token: Some("fixture-token".into()),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(
            read(&store, &original.id).unwrap().note.as_deref(),
            Some("legacy note")
        );
        let fields = GeminiAccountNote {
            note: Some("first note".into()),
            account_password: Some("fixture-private-password".into()),
            two_factor_secret: Some("fixture-private-secret".into()),
            phone_number: Some("123".into()),
            mail_url: Some("https://example.test/mail".into()),
            aux_email: Some("backup@example.test".into()),
        };
        let summary = save(&store, &original.id, fields.clone()).unwrap();
        assert!(summary.has_sensitive_note);
        let index =
            std::fs::read_to_string(folder.path().join("gemini_desktop_accounts.json")).unwrap();
        let detail = std::fs::read_to_string(
            folder
                .path()
                .join("gemini_desktop_accounts")
                .join(format!("{}.json", original.id)),
        )
        .unwrap();
        assert!(!index.contains("fixture-private-password"));
        assert!(!detail.contains("fixture-private-password"));
        assert!(read(&store, &original.id).unwrap() == fields);
        assert!(
            !save(&store, &original.id, GeminiAccountNote::default())
                .unwrap()
                .has_sensitive_note
        );
    }
}
