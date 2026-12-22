//! Account-scoped passkey records. The browser never supplies an account or a
//! credential record as proof of authentication.
use crate::identity::AccountId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Methods {
    Passwords,
    Passkeys,
    Both,
}
impl Methods {
    pub fn passwords(self) -> bool {
        self != Self::Passkeys
    }
    pub fn passkeys(self) -> bool {
        self != Self::Passwords
    }
    pub fn permits(self, password: bool, passkeys: usize) -> bool {
        (self.passwords() && password) || (self.passkeys() && passkeys > 0)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Rejected,
    Unavailable,
    Capacity,
    Label,
    Duplicate,
    LastMethod,
    Origin,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Label(String);
impl Label {
    pub fn new(text: &str) -> Result<Self, Error> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > 80 || text.chars().any(char::is_control) {
            return Err(Error::Label);
        }
        Ok(Self(text.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn suggest(keys: &[Metadata]) -> Self {
        for index in 1.. {
            let label = Self(format!("Passkey {index}"));
            if !keys.iter().any(|k| k.label == label) {
                return label;
            }
        }
        unreachable!()
    }
}

pub struct Metadata {
    pub id: Vec<u8>,
    pub label: Label,
    pub created: i64,
    pub last_used: Option<i64>,
}
pub struct Credential {
    pub(crate) id: Vec<u8>,
    pub(crate) data: String,
}
pub struct Registered {
    pub(crate) owner: AccountId,
    pub(crate) credential: Credential,
}
impl Registered {
    pub fn owner(&self) -> AccountId {
        self.owner
    }
}

pub trait Store: Sync {
    fn list_passkeys(
        &self,
        owner: AccountId,
    ) -> impl Future<Output = Result<Vec<Metadata>, Error>> + Send;
    fn credentials(
        &self,
        owner: AccountId,
    ) -> impl Future<Output = Result<Vec<Credential>, Error>> + Send;
    fn add_passkey(
        &self,
        key: Registered,
        label: Label,
        now: i64,
    ) -> impl Future<Output = Result<(), Error>> + Send;
    fn mark_used(
        &self,
        owner: AccountId,
        previous: Credential,
        updated: Credential,
        now: i64,
    ) -> impl Future<Output = Result<(), Error>> + Send;
    fn rename_passkey(
        &self,
        owner: AccountId,
        id: Vec<u8>,
        label: Label,
    ) -> impl Future<Output = Result<(), Error>> + Send;
    fn remove_passkey(
        &self,
        owner: AccountId,
        id: Vec<u8>,
        methods: Methods,
    ) -> impl Future<Output = Result<(), Error>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use fake::{Fake, Faker};
    #[test]
    fn a_remaining_password_only_counts_when_permitted() {
        let results = [Methods::Passwords, Methods::Passkeys, Methods::Both]
            .map(|policy| policy.permits(true, 0));

        assert_eq!(results, [true, false, true]);
    }
    #[test]
    fn a_remaining_passkey_only_counts_when_permitted() {
        let results = [Methods::Passwords, Methods::Passkeys, Methods::Both]
            .map(|policy| policy.permits(false, 1));

        assert_eq!(results, [false, true, true]);
    }
    #[test]
    fn suggest_the_first_unused_label() {
        let keys = ["Passkey 1", "Passkey 3"].map(|text| Metadata {
            id: Faker.fake(),
            label: Label::new(text).unwrap(),
            created: Faker.fake(),
            last_used: Faker.fake(),
        });

        let suggested = Label::suggest(&keys);

        assert_eq!(suggested.as_str(), "Passkey 2");
    }
    #[test]
    fn labels_must_fit_and_be_visible() {
        let results =
            [" ", "a\0b", &"🌅".repeat(80), &"a".repeat(81)].map(|text| Label::new(text).is_ok());

        assert_eq!(results, [false, false, true, false]);
    }
}
