use crate::utils::protobuf::{
    encode_len_delim_field, encode_string_field, encode_varint_field, read_varint, skip_field,
};
use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use rand::{rngs::OsRng, RngCore};
use sha2::{Digest, Sha256};

const CONTAINER_MAGIC: [u8; 4] = 0xCAFEBA2Eu32.to_le_bytes();
const KEYSTORE_MAGIC: u64 = 0xDEADBEEE;
const KEY_ID_CREDENTIALS: u64 = 1;
const DATA_FORMAT: u64 = 1;

#[derive(Clone, Copy)]
pub(super) struct Field<'a> {
    pub number: u32,
    pub wire: u8,
    pub raw: &'a [u8],
    pub value: &'a [u8],
}

impl<'a> Field<'a> {
    pub fn integer(self) -> Option<u64> {
        (self.wire == 0).then(|| read_varint(self.value, 0).ok().map(|(value, _)| value))?
    }

    pub fn bytes(self) -> Option<&'a [u8]> {
        (self.wire == 2).then_some(self.value)
    }

    pub fn string(self) -> Result<Option<String>, String> {
        self.bytes()
            .map(|value| {
                String::from_utf8(value.to_vec()).map_err(|_| "GEMINI_INVALID_PROTO_STRING".into())
            })
            .transpose()
    }
}

pub(super) fn fields(mut bytes: &[u8]) -> impl Iterator<Item = Result<Field<'_>, String>> {
    std::iter::from_fn(move || {
        if bytes.is_empty() {
            return None;
        }
        let result = next_field(bytes, 0);
        bytes = match &result {
            Ok(field) => &bytes[field.raw.len()..],
            Err(_) => &[],
        };
        Some(result)
    })
}

fn next_field(bytes: &[u8], depth: usize) -> Result<Field<'_>, String> {
    let (tag, offset) = read_varint(bytes, 0)?;
    let number = u32::try_from(tag >> 3).map_err(|_| "GEMINI_INVALID_PROTO_TAG")?;
    if number == 0 || number > 0x1fff_ffff {
        return Err("GEMINI_INVALID_PROTO_TAG".into());
    }
    let wire = (tag & 7) as u8;
    let (start, end) = match wire {
        2 => (
            read_varint(bytes, offset)?.1,
            skip_field(bytes, offset, wire)?,
        ),
        3 if depth < 32 => {
            let mut position = offset;
            loop {
                let nested = next_field(
                    bytes.get(position..).ok_or("GEMINI_TRUNCATED_PROTO")?,
                    depth + 1,
                )?;
                position += nested.raw.len();
                if nested.wire == 4 {
                    if nested.number != number {
                        return Err("GEMINI_INVALID_PROTO_GROUP".into());
                    }
                    break;
                }
            }
            (offset, position)
        }
        4 if depth != 0 => (offset, offset),
        _ => (offset, skip_field(bytes, offset, wire)?),
    };
    Ok(Field {
        number,
        wire,
        raw: bytes.get(..end).ok_or("GEMINI_TRUNCATED_PROTO")?,
        value: bytes.get(start..end).ok_or("GEMINI_TRUNCATED_PROTO")?,
    })
}

#[derive(Default)]
pub(super) struct AccountConfig {
    pub active: Option<String>,
    pub stored: Vec<StoredAccount>,
    unknown: Vec<u8>,
}

pub(super) struct StoredAccount {
    pub alias: Option<String>,
    context: Option<u64>,
    unknown: Vec<u8>,
}

impl AccountConfig {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        let mut config = Self::default();
        for field in fields(data) {
            let field = field?;
            match (field.number, field.wire) {
                (4, 2) => config.active = field.string()?,
                (6, 2) => config.stored.push(StoredAccount::parse(field.value)?),
                _ => config.unknown.extend_from_slice(field.raw),
            }
        }
        Ok(config)
    }

    pub fn select(&mut self, alias: &str) {
        if !self
            .stored
            .iter()
            .any(|entry| entry.alias.as_deref() == Some(alias))
        {
            self.stored.push(StoredAccount {
                alias: Some(alias.to_owned()),
                context: Some(2),
                unknown: Vec::new(),
            });
        }
        self.active = Some(alias.to_owned());
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut data = self.unknown.clone();
        add_string(&mut data, 4, &self.active);
        for entry in &self.stored {
            let mut nested = entry.unknown.clone();
            add_string(&mut nested, 1, &entry.alias);
            if let Some(context) = entry.context {
                nested.extend(encode_varint_field(2, context));
            }
            data.extend(encode_len_delim_field(6, &nested));
        }
        data
    }
}

impl StoredAccount {
    fn parse(data: &[u8]) -> Result<Self, String> {
        let mut account = Self {
            alias: None,
            context: None,
            unknown: Vec::new(),
        };
        for field in fields(data) {
            let field = field?;
            match (field.number, field.wire) {
                (1, 2) => account.alias = field.string()?,
                (2, 0) => account.context = field.integer(),
                _ => account.unknown.extend_from_slice(field.raw),
            }
        }
        Ok(account)
    }
}

#[derive(Default, PartialEq)]
pub(super) struct StoredCredentialData {
    pub gaia_id: Option<String>,
    pub email: Option<String>,
    pub scopes: Vec<String>,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub profile_name: Option<String>,
    pub profile_photo_url: Option<String>,
    pub hosted_domain: Option<String>,
    pub is_fst: Option<bool>,
    pub device_bind_mode: Option<u32>,
}

fn add_string(data: &mut Vec<u8>, number: u32, value: &Option<String>) {
    if let Some(value) = value {
        data.extend(encode_string_field(number, value));
    }
}

impl StoredCredentialData {
    pub fn token_fingerprint(&self) -> String {
        token_fingerprint(
            self.refresh_token.as_deref(),
            self.id_token.as_deref(),
            &self.scopes,
        )
    }

    pub fn parse(data: &[u8]) -> Result<Self, String> {
        Self::parse_with_format(data).map(|(record, _)| record)
    }

    pub fn parse_with_format(data: &[u8]) -> Result<(Self, bool), String> {
        let mut record = Self::default();
        let mut scope_field_count = 0usize;
        for field in fields(data) {
            let field = field?;
            match (field.number, field.wire) {
                (1, 2) => record.gaia_id = field.string()?,
                (2, 2) => record.email = field.string()?,
                (3, 2) => {
                    scope_field_count += 1;
                    if let Some(value) = field.string()? {
                        record
                            .scopes
                            .extend(value.split_whitespace().map(str::to_owned));
                    }
                }
                (4, 2) => record.refresh_token = field.string()?,
                (8, 2) => record.id_token = field.string()?,
                (10, 2) => record.profile_name = field.string()?,
                (11, 2) => record.profile_photo_url = field.string()?,
                (13, 2) => record.hosted_domain = field.string()?,
                (14, 0) => record.is_fst = field.integer().map(|n| n != 0),
                (15, 0) => {
                    record.device_bind_mode = field.integer().and_then(|n| u32::try_from(n).ok())
                }
                _ => {}
            }
        }
        Ok((record, scope_field_count <= 1))
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut data = Vec::new();
        for (number, value) in [
            (1, &self.gaia_id),
            (2, &self.email),
            (4, &self.refresh_token),
            (8, &self.id_token),
            (10, &self.profile_name),
            (11, &self.profile_photo_url),
            (13, &self.hosted_domain),
        ] {
            add_string(&mut data, number, value);
        }
        let joined_scopes = normalize_scopes(&self.scopes).join(" ");
        if !joined_scopes.is_empty() {
            data.extend(encode_string_field(3, &joined_scopes));
        }
        if let Some(value) = self.is_fst {
            data.extend(encode_varint_field(14, u64::from(value)));
        }
        if let Some(value) = self.device_bind_mode {
            data.extend(encode_varint_field(15, u64::from(value)));
        }
        data
    }
}

pub(super) fn normalize_scopes(scopes: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for entry in scopes {
        for scope in entry.split_whitespace() {
            if !scope.is_empty() && !out.iter().any(|existing| existing == scope) {
                out.push(scope.to_owned());
            }
        }
    }
    out
}

pub(super) fn token_fingerprint(
    refresh_token: Option<&str>,
    _id_token: Option<&str>,
    scopes: &[String],
) -> String {
    let mut encoded = Vec::new();
    if let Some(refresh_token) = refresh_token {
        encoded.extend(encode_string_field(4, refresh_token));
    }
    let mut normalized = normalize_scopes(scopes);
    normalized.sort();
    let joined = normalized.join(" ");
    if !joined.is_empty() {
        encoded.extend(encode_string_field(3, &joined));
    }
    encoded.extend(encode_varint_field(14, 1));
    format!("{:x}", Sha256::digest(encoded))
}

pub(super) struct Keystore(Vec<KeyData>);

struct KeyData {
    id: u64,
    version: u64,
    payload: [u8; 32],
}

impl Keystore {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        let mut magic = None;
        let mut keys = Vec::new();
        for field in fields(data) {
            let field = field?;
            match (field.number, field.wire) {
                (1, 0) => magic = field.integer(),
                (1, 5) => magic = Some(u32::from_le_bytes(field.value.try_into().unwrap()) as u64),
                (2, 2) => {
                    let (mut id, mut version, mut payload) = (None, None, None);
                    for key_field in fields(field.value) {
                        let key_field = key_field?;
                        match key_field.number {
                            1 => id = key_field.integer(),
                            2 => version = key_field.integer(),
                            4 => {
                                payload = key_field.bytes().and_then(|bytes| bytes.try_into().ok())
                            }
                            _ => {}
                        }
                    }
                    if id == Some(KEY_ID_CREDENTIALS) {
                        let version = version.ok_or("GEMINI_INVALID_KEYSTORE")?;
                        let payload = payload.ok_or("GEMINI_INVALID_KEYSTORE")?;
                        if keys.iter().any(|key: &KeyData| key.version == version) {
                            return Err("GEMINI_DUPLICATE_KEY_VERSION".into());
                        }
                        keys.push(KeyData {
                            id: KEY_ID_CREDENTIALS,
                            version,
                            payload,
                        });
                    }
                }
                _ => {}
            }
        }
        if magic != Some(KEYSTORE_MAGIC) || keys.is_empty() {
            return Err("GEMINI_INVALID_KEYSTORE".into());
        }
        Ok(Self(keys))
    }
}

struct Preamble<'a> {
    id: u64,
    version: u64,
    nonce: [u8; 12],
    ciphertext: &'a [u8],
}

fn parse_container(data: &[u8]) -> Result<Preamble<'_>, String> {
    if data.get(..4) != Some(CONTAINER_MAGIC.as_slice())
        || data.get(4..8) != Some(CONTAINER_MAGIC.as_slice())
    {
        return Err("GEMINI_INVALID_AUTH_CONTAINER".into());
    }
    let len = u32::from_le_bytes(
        data.get(8..12)
            .ok_or("GEMINI_INVALID_AUTH_CONTAINER")?
            .try_into()
            .unwrap(),
    ) as usize;
    let end = 12usize
        .checked_add(len)
        .ok_or("GEMINI_INVALID_AUTH_CONTAINER")?;
    let mut integers = [None; 6];
    let mut nonce = None;
    for field in fields(data.get(12..end).ok_or("GEMINI_INVALID_AUTH_CONTAINER")?) {
        let field = field?;
        match (field.number, field.wire) {
            (1 | 2 | 3 | 5, 0) => integers[field.number as usize] = field.integer(),
            (4, 2) => nonce = field.value.try_into().ok(),
            _ => {}
        }
    }
    let ciphertext = &data[end..];
    if integers[1] != Some(KEY_ID_CREDENTIALS)
        || integers[3] != Some(DATA_FORMAT)
        || integers[5] != Some(ciphertext.len() as u64)
        || ciphertext.len() < 16
    {
        return Err("GEMINI_INVALID_AUTH_PREAMBLE".into());
    }
    Ok(Preamble {
        id: KEY_ID_CREDENTIALS,
        version: integers[2].ok_or("GEMINI_INVALID_AUTH_PREAMBLE")?,
        nonce: nonce.ok_or("GEMINI_INVALID_AUTH_PREAMBLE")?,
        ciphertext,
    })
}

pub(super) fn validate_container(data: &[u8]) -> Result<(), String> {
    parse_container(data).map(|_| ())
}

pub(super) fn decrypt(data: &[u8], keys: &Keystore) -> Result<StoredCredentialData, String> {
    decrypt_with_format(data, keys).map(|(credential, _)| credential)
}

pub(super) fn decrypt_with_format(
    data: &[u8],
    keys: &Keystore,
) -> Result<(StoredCredentialData, bool), String> {
    let preamble = parse_container(data)?;
    let key = keys
        .0
        .iter()
        .find(|key| key.id == preamble.id && key.version == preamble.version)
        .ok_or("GEMINI_CREDENTIAL_KEY_VERSION_MISSING")?;
    let plaintext = Aes256Gcm::new((&key.payload).into())
        .decrypt(Nonce::from_slice(&preamble.nonce), preamble.ciphertext)
        .map_err(|_| "GEMINI_AUTH_DECRYPT_FAILED")?;
    StoredCredentialData::parse_with_format(&plaintext)
}

pub(super) fn encrypt(record: &StoredCredentialData, keys: &Keystore) -> Result<Vec<u8>, String> {
    let key = keys
        .0
        .iter()
        .max_by_key(|key| key.version)
        .ok_or("GEMINI_CREDENTIAL_KEY_MISSING")?;
    let mut nonce = [0u8; 12];
    OsRng
        .try_fill_bytes(&mut nonce)
        .map_err(|_| "GEMINI_NONCE_GENERATION_FAILED")?;
    let ciphertext = Aes256Gcm::new((&key.payload).into())
        .encrypt(Nonce::from_slice(&nonce), record.encode().as_slice())
        .map_err(|_| "GEMINI_AUTH_ENCRYPT_FAILED")?;
    let preamble = [
        encode_varint_field(1, key.id),
        encode_varint_field(2, key.version),
        encode_varint_field(3, DATA_FORMAT),
        encode_len_delim_field(4, &nonce),
        encode_varint_field(5, ciphertext.len() as u64),
    ]
    .concat();
    Ok([
        CONTAINER_MAGIC.as_slice(),
        CONTAINER_MAGIC.as_slice(),
        &(preamble.len() as u32).to_le_bytes(),
        &preamble,
        &ciphertext,
    ]
    .concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(version: u64, byte: u8) -> Vec<u8> {
        encode_len_delim_field(
            2,
            &[
                encode_varint_field(1, 1),
                encode_varint_field(2, version),
                encode_varint_field(3, 1234),
                encode_len_delim_field(4, &[byte; 32]),
            ]
            .concat(),
        )
    }

    #[test]
    fn auth_roundtrip_uses_latest_key_and_checks_tag() {
        let data = [encode_varint_field(1, KEYSTORE_MAGIC), key(2, 8), key(1, 7)].concat();
        let keys = Keystore::parse(&data).unwrap();
        let credential = StoredCredentialData {
            gaia_id: Some("123".into()),
            email: Some("a@example.com".into()),
            scopes: vec!["openid".into(), "gemini".into()],
            refresh_token: Some("fixture".into()),
            id_token: Some("id".into()),
            profile_name: Some("Example".into()),
            profile_photo_url: Some("https://example.com/a".into()),
            hosted_domain: Some("example.com".into()),
            is_fst: Some(false),
            device_bind_mode: Some(1),
        };
        let mut encrypted = encrypt(&credential, &keys).unwrap();
        assert_eq!(parse_container(&encrypted).unwrap().version, 2);
        let (decrypted, canonical) = decrypt_with_format(&encrypted, &keys).unwrap();
        assert!(canonical);
        assert!(decrypted == credential);
        // Official StoredCredentialData.scopes is a singular space-separated string (field 3).
        let encoded_plain = credential.encode();
        let scope_fields: Vec<_> = fields(&encoded_plain)
            .map(Result::unwrap)
            .filter(|f| f.number == 3)
            .collect();
        assert_eq!(scope_fields.len(), 1);
        assert_eq!(scope_fields[0].string().unwrap().as_deref(), Some("openid gemini"));
        // Legacy repeated field 3 tags are detected as non-canonical so switch self-heals them.
        let legacy_plain = [
            encode_string_field(1, "123"),
            encode_string_field(3, "openid"),
            encode_string_field(3, "gemini"),
        ]
        .concat();
        let (legacy_parsed, legacy_canonical) =
            StoredCredentialData::parse_with_format(&legacy_plain).unwrap();
        assert!(!legacy_canonical);
        assert_eq!(legacy_parsed.scopes, vec!["openid", "gemini"]);
        *encrypted.last_mut().unwrap() ^= 1;
        assert!(decrypt(&encrypted, &keys).is_err());
        assert!(Keystore::parse(&data[6..]).is_err());
    }

    #[test]
    fn selects_multiple_aliases_and_keeps_nested_and_top_level_unknown_fields() {
        let top = vec![0x53, 0x08, 0x81, 0x00, 0x54];
        let nested = encode_varint_field(7, 99);
        let mut input = top.clone();
        input.extend(encode_len_delim_field(
            6,
            &[
                encode_string_field(1, "user0"),
                encode_varint_field(2, 2),
                nested.clone(),
            ]
            .concat(),
        ));
        let mut config = AccountConfig::parse(&input).unwrap();
        config.select("user2");
        config.select("user0");
        let reread = AccountConfig::parse(&config.encode()).unwrap();
        assert_eq!(reread.active.as_deref(), Some("user0"));
        assert_eq!(reread.stored.len(), 2);
        assert_eq!(reread.stored[0].unknown, nested);
        assert_eq!(reread.stored[1].context, Some(2));
        assert_eq!(reread.unknown, top);
        assert!(AccountConfig::parse(&[0x32, 0x05]).is_err());
    }
}
