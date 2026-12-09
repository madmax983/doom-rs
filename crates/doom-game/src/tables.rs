//! Runtime info tables: the live `states[]` and `mobjinfo[]`.
//!
//! Vanilla Doom keeps `states[]` and `mobjinfo[]` in writable globals, and
//! `DeHackEd` patches them in place at startup before any level loads. doom-rs
//! does the same with a write-once table: the app builds an [`InfoTables`]
//! (vanilla defaults, optionally patched by [`crate::dehacked`]), installs it
//! with [`install`] before the first tic, and from then on every reader goes
//! through [`states`] and [`mobjinfo`]. Without an install they return the
//! vanilla [`STATES`] and [`MOBJINFO`] tables unchanged.

use std::sync::OnceLock;

use crate::mobj::MobjStateEntry;
use crate::mobjinfo::{MOBJINFO, MobjInfo};
use crate::states::STATES;

/// A full copy of the info tables that a `DeHackEd` patch can edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InfoTables {
    /// `states[]`, index for index with vanilla (967 entries).
    pub states: Vec<MobjStateEntry>,
    /// `mobjinfo[]`, index for index with vanilla (137 entries).
    pub mobjinfo: Vec<MobjInfo>,
}

impl InfoTables {
    /// The unpatched vanilla tables.
    #[must_use]
    pub fn vanilla() -> Self {
        Self {
            states: STATES.to_vec(),
            mobjinfo: MOBJINFO.to_vec(),
        }
    }

    /// Check that the tables can be installed: both have their vanilla length,
    /// and every state, sprite and action reference stays in range, so readers
    /// can index without bounds surprises.
    ///
    /// # Errors
    ///
    /// Returns the first [`TablesError`] found.
    pub fn validate(&self) -> Result<(), TablesError> {
        if self.states.len() != STATES.len() {
            return Err(TablesError::Length {
                table: "states",
                expected: STATES.len(),
                found: self.states.len(),
            });
        }
        if self.mobjinfo.len() != MOBJINFO.len() {
            return Err(TablesError::Length {
                table: "mobjinfo",
                expected: MOBJINFO.len(),
                found: self.mobjinfo.len(),
            });
        }
        let in_range = |n: u16| usize::from(n) < self.states.len();
        for (i, st) in self.states.iter().enumerate() {
            if !in_range(st.next_state.0) {
                return Err(TablesError::StateRef {
                    what: "state next",
                    index: i,
                    value: usize::from(st.next_state.0),
                });
            }
            let sprite_ok = st.sprite == crate::states::sprite_names::SPR_NONE
                || usize::from(st.sprite) < crate::states::sprite_names::SPRITE_NAMES.len();
            if !sprite_ok {
                return Err(TablesError::StateRef {
                    what: "state sprite",
                    index: i,
                    value: usize::from(st.sprite),
                });
            }
            if crate::actions::Action::from_repr(st.action).is_none() {
                return Err(TablesError::StateRef {
                    what: "state action",
                    index: i,
                    value: usize::from(st.action),
                });
            }
        }
        for (i, mi) in self.mobjinfo.iter().enumerate() {
            for st in [
                mi.spawn_state,
                mi.see_state,
                mi.pain_state,
                mi.melee_state,
                mi.missile_state,
                mi.death_state,
                mi.xdeath_state,
                mi.raise_state,
            ] {
                if !in_range(st.0) {
                    return Err(TablesError::StateRef {
                        what: "mobjinfo state",
                        index: i,
                        value: usize::from(st.0),
                    });
                }
            }
        }
        Ok(())
    }
}

/// Why a set of tables could not be installed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TablesError {
    /// [`install`] was already called (tables are write-once, like vanilla's
    /// patch-at-startup).
    #[error("info tables are already installed")]
    AlreadyInstalled,
    /// A table does not have its vanilla length.
    #[error("{table} has {found} entries, expected {expected}")]
    Length {
        /// Which table.
        table: &'static str,
        /// The vanilla length.
        expected: usize,
        /// The length found.
        found: usize,
    },
    /// A reference inside a table points out of range.
    #[error("{what} out of range at entry {index}: {value}")]
    StateRef {
        /// Which kind of reference.
        what: &'static str,
        /// The entry that holds it.
        index: usize,
        /// The bad value.
        value: usize,
    },
}

static INSTALLED: OnceLock<InfoTables> = OnceLock::new();

/// Install the live info tables. Call once at startup, before the first tic.
///
/// # Errors
///
/// [`TablesError::AlreadyInstalled`] on a second call, or the error from
/// [`InfoTables::validate`].
pub fn install(tables: InfoTables) -> Result<(), TablesError> {
    tables.validate()?;
    INSTALLED
        .set(tables)
        .map_err(|_| TablesError::AlreadyInstalled)
}

/// The live `states[]`: the installed tables, or vanilla [`STATES`].
#[must_use]
#[inline]
pub fn states() -> &'static [MobjStateEntry] {
    INSTALLED.get().map_or(STATES, |t| t.states.as_slice())
}

/// The live `mobjinfo[]`: the installed tables, or vanilla [`MOBJINFO`].
#[must_use]
#[inline]
pub fn mobjinfo() -> &'static [MobjInfo] {
    INSTALLED
        .get()
        .map_or(MOBJINFO.as_slice(), |t| t.mobjinfo.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::StateNum;

    #[test]
    fn vanilla_tables_validate_and_match_the_statics() {
        let t = InfoTables::vanilla();
        assert_eq!(t.validate(), Ok(()));
        assert_eq!(t.states.len(), STATES.len());
        assert_eq!(t.mobjinfo, MOBJINFO.to_vec());
    }

    #[test]
    fn accessors_default_to_vanilla() {
        // Unit tests never install, so the accessors serve the statics.
        assert_eq!(states().len(), STATES.len());
        assert_eq!(mobjinfo(), &MOBJINFO[..]);
    }

    #[test]
    fn validate_rejects_bad_lengths_and_references() {
        let mut t = InfoTables::vanilla();
        t.states.pop();
        assert!(matches!(
            t.validate(),
            Err(TablesError::Length {
                table: "states",
                ..
            })
        ));

        let mut t = InfoTables::vanilla();
        t.mobjinfo.push(MOBJINFO[0]);
        assert!(matches!(
            t.validate(),
            Err(TablesError::Length {
                table: "mobjinfo",
                ..
            })
        ));

        let mut t = InfoTables::vanilla();
        t.states[5].next_state = StateNum(5000);
        assert_eq!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "state next",
                index: 5,
                value: 5000
            })
        );

        let mut t = InfoTables::vanilla();
        t.states[5].sprite = 500;
        assert!(matches!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "state sprite",
                ..
            })
        ));

        let mut t = InfoTables::vanilla();
        t.states[5].action = 255;
        assert!(matches!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "state action",
                ..
            })
        ));

        let mut t = InfoTables::vanilla();
        t.mobjinfo[3].death_state = StateNum(4000);
        assert!(matches!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "mobjinfo state",
                index: 3,
                ..
            })
        ));
    }
}
