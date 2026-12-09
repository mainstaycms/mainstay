/// Who made an entry: an account, or nobody for an entry that was seeded. An entry nobody made is
/// someone else's to every account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owner(pub Option<i64>);

impl Owner {
    pub fn is_account(self, account_id: i64) -> bool {
        self.0 == Some(account_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_account_that_made_an_entry_owns_it() {
        assert!(Owner(Some(7)).is_account(7));
        assert!(!Owner(Some(7)).is_account(8));
        assert!(!Owner(None).is_account(7));
    }
}
