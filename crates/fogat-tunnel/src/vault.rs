//! On macOS every secret is a question to the person each time Fogat changes,
//! because without an Apple certificate each version is a different app. So
//! there it keeps all of them in one item, and reads it once.

use crate::TunnelError;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The name of that item.
const ALL: &str = "all-keys";
/// After a "no" nothing asks again for a while: what runs by itself tries often.
const REST: Duration = Duration::from_secs(600);

/// The system's storage, by name.
pub(crate) trait Items: Send + Sync {
    fn get(&self, name: &str) -> Result<Option<String>, TunnelError>;
    fn set(&self, name: &str, value: &str) -> Result<(), TunnelError>;
    fn delete(&self, name: &str) -> Result<(), TunnelError>;
}

type Keys = BTreeMap<String, String>;

enum State {
    Unread,
    Read(Keys),
    Refused(Instant, TunnelError),
}

pub(crate) struct Vault<I> {
    items: I,
    state: Mutex<State>,
}

impl<I: Items> Vault<I> {
    pub(crate) const fn new(items: I) -> Self {
        Self {
            items,
            state: Mutex::new(State::Unread),
        }
    }

    fn read(&self) -> Result<Keys, TunnelError> {
        match self.items.get(ALL)? {
            // Something that cannot be read is not replaced with nothing.
            Some(text) => serde_json::from_str(&text)
                .map_err(|_| crate::fail("The keys saved in this system could not be read.")),
            None => Ok(Keys::new()),
        }
    }

    /// The lock is held while the system asks: whoever comes meanwhile waits
    /// for the same answer instead of asking again.
    pub(crate) fn load(&self, name: &str) -> Result<Option<String>, TunnelError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let State::Refused(when, error) = &*state {
            if when.elapsed() < REST {
                return Err(error.clone());
            }
        }
        let result = self.find(&mut state, name);
        if let Err(error) = &result {
            *state = State::Refused(Instant::now(), error.clone());
        }
        result
    }

    fn find(&self, state: &mut State, name: &str) -> Result<Option<String>, TunnelError> {
        if !matches!(state, State::Read(_)) {
            *state = State::Read(self.read()?);
        }
        let State::Read(keys) = state else {
            return Ok(None);
        };
        if let Some(key) = keys.get(name) {
            return Ok(Some(key.clone()));
        }
        // From when each one had its item. That one stays, for an older Fogat.
        let Some(old) = self.items.get(name)? else {
            return Ok(None);
        };
        *state = State::Read(self.write(|keys| {
            keys.insert(name.to_string(), old.clone());
        })?);
        Ok(Some(old))
    }

    /// Changes what is saved now, which another copy of Fogat may have changed.
    fn write(&self, change: impl FnOnce(&mut Keys)) -> Result<Keys, TunnelError> {
        let mut keys = self.read()?;
        change(&mut keys);
        let text = serde_json::to_string(&keys).map_err(|err| crate::fail(err.to_string()))?;
        self.items.set(ALL, &text)?;
        Ok(keys)
    }

    pub(crate) fn save(&self, name: &str, value: &str) -> Result<(), TunnelError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        *state = State::Read(self.write(|keys| {
            keys.insert(name.to_string(), value.to_string());
        })?);
        Ok(())
    }

    pub(crate) fn clear(&self, name: &str) -> Result<(), TunnelError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        // Before the other one: otherwise it would come back from there.
        self.items.delete(name)?;
        *state = State::Read(self.write(|keys| {
            keys.remove(name);
        })?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        all: Mutex<Keys>,
        reads: Mutex<Vec<String>>,
        refuses: Mutex<bool>,
    }

    impl Items for &Fake {
        fn get(&self, name: &str) -> Result<Option<String>, TunnelError> {
            self.reads.lock().unwrap().push(name.to_string());
            if *self.refuses.lock().unwrap() {
                return Err(crate::fail("no"));
            }
            Ok(self.all.lock().unwrap().get(name).cloned())
        }
        fn set(&self, name: &str, value: &str) -> Result<(), TunnelError> {
            self.all.lock().unwrap().insert(name.into(), value.into());
            Ok(())
        }
        fn delete(&self, name: &str) -> Result<(), TunnelError> {
            self.all.lock().unwrap().remove(name);
            Ok(())
        }
    }

    #[test]
    fn old_keys_move_in_and_one_question_is_enough() {
        let fake = Fake::default();
        (&fake).set("a", "1").unwrap();
        (&fake).set("b", "2").unwrap();
        let first = Vault::new(&fake);
        assert_eq!(first.load("a").unwrap().as_deref(), Some("1"));
        assert_eq!(first.load("b").unwrap().as_deref(), Some("2"));
        // An older Fogat still finds them.
        assert!(fake.all.lock().unwrap().contains_key("a"));

        fake.reads.lock().unwrap().clear();
        let next = Vault::new(&fake);
        for _ in 0..3 {
            assert_eq!(next.load("a").unwrap().as_deref(), Some("1"));
            assert_eq!(next.load("b").unwrap().as_deref(), Some("2"));
        }
        assert_eq!(*fake.reads.lock().unwrap(), [ALL]);
    }

    #[test]
    fn a_no_is_not_asked_again_and_loses_nothing() {
        let fake = Fake::default();
        let vault = Vault::new(&fake);
        vault.save("a", "1").unwrap();
        let vault = Vault::new(&fake);
        *fake.refuses.lock().unwrap() = true;
        fake.reads.lock().unwrap().clear();
        for _ in 0..3 {
            assert!(vault.load("a").is_err());
        }
        assert_eq!(fake.reads.lock().unwrap().len(), 1);
        assert!(vault.save("b", "2").is_err());
        *fake.refuses.lock().unwrap() = false;
        assert_eq!(Vault::new(&fake).load("a").unwrap().as_deref(), Some("1"));
    }

    #[test]
    fn two_copies_keep_what_the_other_saved() {
        let fake = Fake::default();
        let (one, two) = (Vault::new(&fake), Vault::new(&fake));
        assert_eq!(one.load("a").unwrap(), None);
        two.save("b", "2").unwrap();
        one.save("a", "1").unwrap();
        let after = Vault::new(&fake);
        assert_eq!(after.load("b").unwrap().as_deref(), Some("2"));
        after.clear("b").unwrap();
        assert_eq!(after.load("b").unwrap(), None);
        assert_eq!(after.load("a").unwrap().as_deref(), Some("1"));
    }

    #[test]
    fn a_broken_item_is_left_alone() {
        let fake = Fake::default();
        (&fake).set(ALL, "not json").unwrap();
        let vault = Vault::new(&fake);
        assert!(vault.load("a").is_err());
        assert!(vault.save("a", "1").is_err());
        assert_eq!(fake.all.lock().unwrap()[ALL], "not json");
    }
}
